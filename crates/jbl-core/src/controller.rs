//! Controlador de alto nivel de uma caixa JBL sobre BLE GATT real.
//! Enforca isolamento de protocolo (Boombox 3 = PartyBoost-only, Xtreme 4 = Dual, Flip 7 = Auracast-only).

use crate::ble_adv::DeviceRole;
use crate::catalog::{lookup_product, EqEngine};
use crate::protocol::aa::{
    AaFrame, BatteryReading, SpeakerDevInfo, CMD_DEV_ACK, CMD_REP_FEEDBACK_STATUS, CMD_REP_VER,
    CMD_RET_ADVANCE_EQ, CMD_RET_DEV_INFO, CMD_RET_LINK_MODE, CMD_RET_SIMPLE_EQ,
    CMD_RET_UNSUPPORTED, CMD_ROLE_INFO, LINK_MODE_AURACAST, LINK_MODE_OFF, LINK_MODE_PARTYBOOST,
};
use crate::protocol::eq::{
    encode_flip7_eq_payload, encode_xtreme4_preset_payload, load_flip7_presets,
    load_xtreme4_presets, Advanced5BandEqState, Advanced7BandEqState, EqCategory, SimpleEqState,
};
use crate::transport::gatt::{GattError, JblGattConnection};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkMode {
    Off,
    PartyBoost,
    Auracast,
}

impl LinkMode {
    pub fn wire_byte(self) -> u8 {
        match self {
            Self::Off => LINK_MODE_OFF,
            Self::PartyBoost => LINK_MODE_PARTYBOOST,
            Self::Auracast => LINK_MODE_AURACAST,
        }
    }
}

#[derive(Debug, Error)]
pub enum ControlError {
    #[error("Erro GATT: {0}")]
    Gatt(#[from] GattError),
    #[error("Protocolo nao suportado por {model} (PID 0x{pid:04X}): {reason}")]
    UnsupportedProtocol {
        model: String,
        pid: u16,
        reason: &'static str,
    },
    #[error("Comando rejeitado pela caixa (0xEE unsupported)")]
    RejectedBySpeaker,
    #[error("Preset EQ '{0}' nao encontrado")]
    PresetNotFound(String),
    #[error("Sem resposta esperada da caixa para {0}")]
    NoResponse(&'static str),
}

pub struct JblSpeakerSession {
    conn: JblGattConnection,
    pid: Option<u16>,
}

impl JblSpeakerSession {
    pub async fn connect(
        ble_address: u64,
        is_random: bool,
        known_pid: Option<u16>,
    ) -> Result<Self, ControlError> {
        let conn = JblGattConnection::connect(ble_address, is_random).await?;
        Ok(Self {
            conn,
            pid: known_pid,
        })
    }

    pub fn pid(&self) -> Option<u16> {
        self.pid
    }

    pub fn is_connected(&self) -> bool {
        self.conn.is_connected()
    }

    fn check_link_mode_allowed(&self, mode: LinkMode) -> Result<(), ControlError> {
        let Some(pid) = self.pid else {
            return Ok(());
        };
        let Some(spec) = lookup_product(pid) else {
            return Ok(());
        };
        match mode {
            LinkMode::Off => Ok(()),
            LinkMode::PartyBoost if !spec.supports_partyboost => {
                Err(ControlError::UnsupportedProtocol {
                    model: spec.model_name.to_string(),
                    pid,
                    reason: "Este modelo NAO suporta PartyBoost (somente Auracast)",
                })
            }
            LinkMode::Auracast if !spec.supports_auracast => {
                Err(ControlError::UnsupportedProtocol {
                    model: spec.model_name.to_string(),
                    pid,
                    reason: "Este modelo NAO suporta Auracast (somente PartyBoost)",
                })
            }
            _ => Ok(()),
        }
    }

    /// Leitura completa: GetDevInfo (`AA 11 00`) + Firmware (`AA 41 00`) + FeedbackTone (`AA 65 00`) + Role (`AA 17 00`).
    pub async fn read_full_info(&mut self) -> Result<SpeakerDevInfo, ControlError> {
        let mut info = SpeakerDevInfo::default();

        let frames = self
            .conn
            .exchange(
                &AaFrame::req_dev_info(),
                Duration::from_millis(1800),
                Duration::from_millis(350),
            )
            .await?;
        for f in frames {
            if f.cmd == CMD_RET_DEV_INFO {
                info.apply_dev_info_frame(&f.payload);
            }
        }
        if let Some(p) = info.pid {
            self.pid = Some(p);
        }

        // Firmware version
        if let Ok(fw_frames) = self
            .conn
            .exchange(
                &AaFrame::req_firmware_ver(),
                Duration::from_millis(1200),
                Duration::from_millis(250),
            )
            .await
        {
            for f in fw_frames {
                if f.cmd == CMD_REP_VER {
                    info.apply_firmware_frame(&f.payload);
                }
            }
        }

        // Feedback tone
        if let Ok(tone_frames) = self
            .conn
            .exchange(
                &AaFrame::req_feedback_tone(),
                Duration::from_millis(1200),
                Duration::from_millis(250),
            )
            .await
        {
            for f in tone_frames {
                if f.cmd == CMD_REP_FEEDBACK_STATUS && !f.payload.is_empty() {
                    info.feedback_tone = Some(f.payload[0] != 0);
                }
            }
        }

        // Role check
        if let Ok(role_frames) = self
            .conn
            .exchange(
                &AaFrame::req_role_check(),
                Duration::from_millis(1200),
                Duration::from_millis(250),
            )
            .await
        {
            for f in role_frames {
                if f.cmd == CMD_ROLE_INFO && !f.payload.is_empty() {
                    info.role = Some(DeviceRole::from_byte(f.payload[0]));
                }
            }
        }

        Ok(info)
    }

    /// Leitura rapida de bateria exata (`AA 13 02 00 44`).
    pub async fn read_battery(&mut self) -> Result<BatteryReading, ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_battery(),
                Duration::from_millis(1500),
                Duration::from_millis(250),
            )
            .await?;
        let mut info = SpeakerDevInfo::default();
        for f in frames {
            if f.cmd == CMD_RET_DEV_INFO {
                info.apply_dev_info_frame(&f.payload);
            }
        }
        info.battery.ok_or(ControlError::NoResponse("GetBattery"))
    }

    /// Le o estado dos sons de aviso (`AA 65 00`).
    pub async fn read_feedback_tone(&mut self) -> Result<bool, ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_feedback_tone(),
                Duration::from_millis(1500),
                Duration::from_millis(250),
            )
            .await?;
        for f in frames {
            if f.cmd == CMD_REP_FEEDBACK_STATUS && !f.payload.is_empty() {
                return Ok(f.payload[0] != 0);
            }
        }
        Err(ControlError::NoResponse("GetFeedbackTone"))
    }

    /// Liga ou desliga os sons de aviso (`AA 67 01 <00|01>`).
    pub async fn set_feedback_tone(&mut self, enabled: bool) -> Result<Vec<AaFrame>, ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::set_feedback_tone(enabled),
                Duration::from_millis(1500),
                Duration::from_millis(300),
            )
            .await?;
        for f in &frames {
            if f.cmd == CMD_RET_UNSUPPORTED {
                return Err(ControlError::RejectedBySpeaker);
            }
        }
        Ok(frames)
    }

    /// Consulta o papel atual (`Normal` / `Master` / `Slave`) via `AA 17 00`.
    pub async fn read_role(&mut self) -> Result<DeviceRole, ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_role_check(),
                Duration::from_millis(1500),
                Duration::from_millis(250),
            )
            .await?;
        for f in frames {
            if f.cmd == CMD_ROLE_INFO && !f.payload.is_empty() {
                return Ok(DeviceRole::from_byte(f.payload[0]));
            }
        }
        Err(ControlError::NoResponse("RoleCheck"))
    }

    /// Altera o modo de enlace real (`Off` / `PartyBoost` / `Auracast`) via `AA 6A 01 <mode>`
    /// seguido de `AA 17 00` (`RoleCheckCommand`), com escrita confiavel + retry automatico
    /// caso a caixa (ex.: Xtreme 4) ignore o primeiro pacote sem responder ACK.
    pub async fn set_link_mode(&mut self, mode: LinkMode) -> Result<Vec<AaFrame>, ControlError> {
        // Garante que conhecemos o PID antes de autorizar PartyBoost/Auracast
        if self.pid.is_none() && mode != LinkMode::Off {
            let _ = self.read_full_info().await;
        }
        self.check_link_mode_allowed(mode)?;

        let pkt = AaFrame::set_link_mode(mode.wire_byte());
        let mut frames: Vec<AaFrame> = Vec::new();
        let mut confirmed = false;
        let mut any_write_succeeded = false;

        for attempt in 1..=3u8 {
            info!(attempt, ?mode, pid = ?self.pid, "Enviando SetLinkMode (0x6A)");
            match self
                .conn
                .exchange_reliable(&pkt, Duration::from_millis(1800), Duration::from_millis(420))
                .await
            {
                Ok(batch) => {
                    any_write_succeeded = true;
                    for f in &batch {
                        if f.cmd == CMD_RET_UNSUPPORTED {
                            return Err(ControlError::RejectedBySpeaker);
                        }
                        if matches!(f.cmd, CMD_RET_LINK_MODE | CMD_DEV_ACK | CMD_ROLE_INFO) {
                            info!(
                                attempt,
                                cmd = format!("0x{:02X}", f.cmd),
                                payload = ?f.payload,
                                "Resposta SetLinkMode confirmada"
                            );
                            confirmed = true;
                        }
                    }
                    frames.extend(batch);
                    if confirmed {
                        break;
                    }
                    // Se o pacote nao retornou 0x6B/0x00, verifica via RoleCheck se o firmware ja trocou de estado
                    if let Ok(role) = self.read_role().await {
                        let role_matches = match mode {
                            LinkMode::Off => role == DeviceRole::Normal,
                            LinkMode::PartyBoost | LinkMode::Auracast => {
                                matches!(role, DeviceRole::Master | DeviceRole::Slave)
                            }
                        };
                        if role_matches {
                            info!(attempt, ?role, "SetLinkMode confirmado via RoleCheck");
                            frames.push(AaFrame {
                                cmd: CMD_ROLE_INFO,
                                payload: vec![match role {
                                    DeviceRole::Normal => 0,
                                    DeviceRole::Master => 1,
                                    DeviceRole::Slave => 2,
                                    DeviceRole::Unknown => 3,
                                }],
                                raw: Vec::new(),
                                complete: true,
                            });
                            confirmed = true;
                            break;
                        }
                    }
                    if attempt < 3 {
                        warn!(attempt, ?mode, "Caixa nao confirmou SetLinkMode — reenviando comando");
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                }
                Err(e) => {
                    if any_write_succeeded && mode != LinkMode::Off {
                        // A caixa ja recebeu o primeiro comando e fechou o BLE ao entrar no grupo
                        warn!(
                            attempt,
                            error = %e,
                            "BLE fechou apos envio do comando de grupo (comportamento esperado ao entrar em PartyBoost/Auracast)"
                        );
                        confirmed = true;
                        break;
                    }
                    if attempt == 3 {
                        return Err(ControlError::Gatt(e));
                    }
                    tokio::time::sleep(Duration::from_millis(350)).await;
                }
            }
        }

        if !confirmed && !any_write_succeeded {
            return Err(ControlError::NoResponse("SetLinkMode"));
        }

        // Assim como PartyBoostViewModel.java:676, dispara RoleCheck apos ligar enlace
        if mode != LinkMode::Off {
            tokio::time::sleep(Duration::from_millis(300)).await;
            match self
                .conn
                .exchange(
                    &AaFrame::req_role_check(),
                    Duration::from_millis(1200),
                    Duration::from_millis(300),
                )
                .await
            {
                Ok(role_frames) => frames.extend(role_frames),
                Err(e) => warn!("RoleCheck pos-SetLinkMode falhou (caixa pode ter fechado BLE ao entrar em PartyBoost): {e}"),
            }
        }

        Ok(frames)
    }

    /// Ciclo limpo de resincronizacao (`Off` -> pausa 900ms -> `mode`), usado quando duas caixas
    /// (ex.: Boombox 3 + Xtreme 4) estao ambas em PartyBoost mas nao se enxergaram.
    pub async fn resync_link_mode(&mut self, mode: LinkMode) -> Result<Vec<AaFrame>, ControlError> {
        info!(?mode, pid = ?self.pid, "Resincronizando grupo (OFF -> pausa 900ms -> ON)");
        let mut all_frames = Vec::new();
        if let Ok(off_frames) = self.set_link_mode(LinkMode::Off).await {
            all_frames.extend(off_frames);
        }
        tokio::time::sleep(Duration::from_millis(900)).await;
        let on_frames = self.set_link_mode(mode).await?;
        all_frames.extend(on_frames);
        Ok(all_frames)
    }

    /// Le EQ simples de 3 bandas (Boombox 3).
    pub async fn read_simple_eq(&mut self) -> Result<(Option<SimpleEqState>, Vec<AaFrame>), ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_simple_eq(),
                Duration::from_millis(1800),
                Duration::from_millis(400),
            )
            .await?;
        let parsed = frames
            .iter()
            .find(|f| f.cmd == CMD_RET_SIMPLE_EQ)
            .and_then(|f| SimpleEqState::parse_ret_payload(&f.payload));
        Ok((parsed, frames))
    }

    /// Aplica EQ simples de 3 bandas (Boombox 3: bass/mid/treble em `-2..=+2`).
    pub async fn set_simple_eq(
        &mut self,
        bass: i8,
        mid: i8,
        treble: i8,
    ) -> Result<Vec<AaFrame>, ControlError> {
        let payload = SimpleEqState::encode_set_custom(bass, mid, treble);
        let frames = self
            .conn
            .exchange(
                &AaFrame::set_simple_eq(&payload),
                Duration::from_millis(1500),
                Duration::from_millis(300),
            )
            .await?;
        Ok(frames)
    }

    /// Le EQ avancado de 5 bandas (`AA 98 00 00` -> `0x99`, Xtreme 4).
    pub async fn read_advanced_eq(&mut self) -> Result<(Option<Advanced5BandEqState>, Vec<AaFrame>), ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_advanced_eq(),
                Duration::from_millis(2000),
                Duration::from_millis(450),
            )
            .await?;
        let parsed = frames
            .iter()
            .find(|f| f.cmd == CMD_RET_ADVANCE_EQ)
            .and_then(|f| Advanced5BandEqState::parse_ret_payload(&f.payload));
        Ok((parsed, frames))
    }

    /// Le EQ avancado de 7 bandas parametricas (`AA 98 00 00` -> `0x99`, Flip 7 / Charge 6).
    pub async fn read_flip7_eq(&mut self) -> Result<(Option<Advanced7BandEqState>, Vec<AaFrame>), ControlError> {
        let frames = self
            .conn
            .exchange(
                &AaFrame::req_advanced_eq(),
                Duration::from_millis(2200),
                Duration::from_millis(500),
            )
            .await?;
        let parsed = frames
            .iter()
            .find(|f| f.cmd == CMD_RET_ADVANCE_EQ)
            .and_then(|f| Advanced7BandEqState::parse_ret_payload(&f.payload));
        Ok((parsed, frames))
    }

    /// Aplica EQ custom de 5 bandas na Xtreme 4 (`-6..=+6`).
    pub async fn set_xtreme4_custom_eq(&mut self, bands: [i8; 5]) -> Result<Vec<AaFrame>, ControlError> {
        let payload = Advanced5BandEqState::encode_set_custom(&bands);
        let frames = self
            .conn
            .exchange(
                &AaFrame::set_advanced_eq(&payload),
                Duration::from_millis(2000),
                Duration::from_millis(400),
            )
            .await?;
        Ok(frames)
    }

    /// Aplica EQ custom de 7 bandas parametricas na Flip 7 (`125, 250, 500, 1k, 2k, 4k, 8k Hz`, `-6..=+6 dB`).
    pub async fn set_flip7_custom_eq(&mut self, gains: [f32; 7]) -> Result<Vec<AaFrame>, ControlError> {
        let mut base = load_flip7_presets()
            .into_iter()
            .find(|p| p.category_id == "SIGNATURE")
            .ok_or_else(|| ControlError::PresetNotFound("SIGNATURE".to_string()))?;
        for (i, p) in base.params.iter_mut().enumerate() {
            if let Some(&g) = gains.get(i) {
                p.gain = g.clamp(-6.0, 6.0);
            }
        }
        let payload = encode_flip7_eq_payload(EqCategory::CustomC2, &base.params);
        let frames = self
            .conn
            .exchange(
                &AaFrame::set_advanced_eq(&payload),
                Duration::from_millis(2000),
                Duration::from_millis(450),
            )
            .await?;
        Ok(frames)
    }

    /// Aplica preset oficial (JBL SIGNATURE, CHILL, ENERGETIC, VOCAL) na Xtreme 4 ou Flip 7.
    pub async fn set_preset_eq(&mut self, preset_name: &str) -> Result<Vec<AaFrame>, ControlError> {
        let engine = self
            .pid
            .and_then(lookup_product)
            .map(|s| s.eq_engine)
            .unwrap_or(EqEngine::Advanced5BandBiquad);

        let query = preset_name.trim().to_uppercase();
        let payload = match engine {
            EqEngine::Advanced5BandBiquad => {
                let presets = load_xtreme4_presets();
                let entry = presets
                    .iter()
                    .find(|p| {
                        p.display_name.to_uppercase().contains(&query)
                            || p.category_id.to_uppercase() == query
                    })
                    .ok_or_else(|| ControlError::PresetNotFound(preset_name.to_string()))?;
                encode_xtreme4_preset_payload(entry)
                    .ok_or_else(|| ControlError::PresetNotFound(preset_name.to_string()))?
            }
            EqEngine::Advanced7BandFloat => {
                let presets = load_flip7_presets();
                let entry = presets
                    .iter()
                    .find(|p| {
                        p.display_name.to_uppercase().contains(&query)
                            || p.category_id.to_uppercase() == query
                    })
                    .ok_or_else(|| ControlError::PresetNotFound(preset_name.to_string()))?;
                let cat = EqCategory::from_json_id(&entry.category_id)
                    .unwrap_or(EqCategory::Signature);
                encode_flip7_eq_payload(cat, &entry.params)
            }
            EqEngine::Simple3Band => {
                // Na Boombox 3, "FLAT" / "SIGNATURE" zera as 3 bandas
                if query.contains("FLAT") || query.contains("SIGNATURE") {
                    return self.set_simple_eq(0, 0, 0).await;
                }
                return Err(ControlError::PresetNotFound(preset_name.to_string()));
            }
            EqEngine::None => return Err(ControlError::PresetNotFound(preset_name.to_string())),
        };

        let frames = self
            .conn
            .exchange(
                &AaFrame::set_advanced_eq(&payload),
                Duration::from_millis(2000),
                Duration::from_millis(450),
            )
            .await?;
        Ok(frames)
    }

    /// Envia bytes crus no canal GATT TX e retorna todos os frames recebidos.
    pub async fn send_raw(&mut self, raw: &[u8]) -> Result<Vec<AaFrame>, ControlError> {
        let frames = self
            .conn
            .exchange(raw, Duration::from_millis(2000), Duration::from_millis(450))
            .await?;
        Ok(frames)
    }

    /// Fecha a conexao GATT de forma limpa e explicita.
    pub fn close(mut self) {
        self.conn.close_sync();
    }
}
