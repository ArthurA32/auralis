//! Gerenciador de estado e comandos Tauri do motor `jbl-audio-sync` dentro do Auralis.
//! Mantem 100% das funcionalidades do aplicativo original `JblAudioSync`:
//! - Ponte Virtual em 1 clique (`IPolicyConfig::SetEndpointVisibility`) + abrir FxSound
//! - Captura Loopback de baixa latencia + Silence Render Client
//! - Equalizador de Delay (1 ms, faixa ±500 / ±1000 ms, crossfade 15 ms, Hermite, Anti-Drift PI)
//! - Pulso de Sincronia (Metronomo) + silenciar musica durante pulso
//! - Volume Dual AVRCP bidirecional + Volume Mestre Proporcional (Gang Volume) + Igualar Volumes
//! - Trim Digital (-18 a +6 dB) + Mudo HW + Solo A/B + Fase 180°
//! - Presets persistentes em `%AppData%\Auralis\audio_sync.json` (com importacao automatica de `%AppData%\JblAudioSync\settings.json`)

use crate::AppState;
use jbl_audio_sync::{
    contains_ci, enumerate_snapshot, read_hardware_volume, set_endpoint_enabled,
    set_hardware_mute, set_hardware_volume, AudioDeviceInfo, AudioSyncSettings, DeviceFlow,
    DeviceSnapshot, HardwareVolumeState, RouterTelemetry, SyncAudioRouter, SyncPreset,
};
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceDto {
    pub id: String,
    pub friendly_name: String,
    pub display_label: String,
    pub short_label: String,
    pub flow: DeviceFlow,
    pub is_active: bool,
    pub is_disabled: bool,
    pub is_default: bool,
    pub is_fxsound: bool,
    pub is_virtual_bridge: bool,
    pub is_bluetooth_or_jbl: bool,
}

impl From<&AudioDeviceInfo> for AudioDeviceDto {
    fn from(d: &AudioDeviceInfo) -> Self {
        Self {
            id: d.id.clone(),
            friendly_name: d.friendly_name.clone(),
            display_label: d.display_label(),
            short_label: d.short_label(),
            flow: d.flow,
            is_active: d.is_active,
            is_disabled: d.is_disabled,
            is_default: d.is_default,
            is_fxsound: d.is_fxsound(),
            is_virtual_bridge: d.is_virtual_bridge(),
            is_bluetooth_or_jbl: d.is_bluetooth_or_jbl(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPresetDto {
    pub index: usize,
    pub display_label: String,
    pub preset: SyncPreset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSyncFullStateDto {
    pub inputs: Vec<AudioDeviceDto>,
    pub outputs: Vec<AudioDeviceDto>,
    pub bridges: Vec<AudioDeviceDto>,
    pub selected_input_id: String,
    pub selected_out_a_id: String,
    pub selected_out_b_id: String,
    pub selected_bridge_id: String,
    pub relative_offset_ms: f64,
    pub wide_range: bool,
    pub sync_pulse: bool,
    pub mute_music_pulse: bool,
    pub hw_vol_a: HardwareVolumeState,
    pub hw_vol_b: HardwareVolumeState,
    pub master_scalar: f32,
    pub trim_db_a: f32,
    pub trim_db_b: f32,
    pub solo_a: bool,
    pub solo_b: bool,
    pub phase_a: bool,
    pub phase_b: bool,
    pub presets: Vec<SyncPresetDto>,
    pub telemetry: RouterTelemetry,
    pub warning_hint: Option<String>,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSyncTelemetryDto {
    pub telemetry: RouterTelemetry,
    pub hw_vol_a: HardwareVolumeState,
    pub hw_vol_b: HardwareVolumeState,
    pub master_scalar: f32,
    pub devices_changed: bool,
}

pub struct AudioSyncManager {
    router: SyncAudioRouter,
    settings: AudioSyncSettings,
    snapshot: DeviceSnapshot,
    initialized: bool,

    selected_input_id: String,
    selected_out_a_id: String,
    selected_out_b_id: String,
    selected_bridge_id: String,

    relative_offset_ms: f64,
    wide_range: bool,
    sync_pulse: bool,
    mute_music_pulse: bool,

    hw_vol_a: HardwareVolumeState,
    hw_vol_b: HardwareVolumeState,
    master_ratio_a: f32,
    master_ratio_b: f32,
    master_dragging: bool,

    trim_db_a: f32,
    trim_db_b: f32,
    solo_a: bool,
    solo_b: bool,
    phase_a: bool,
    phase_b: bool,

    status_message: String,
    last_hw_poll: Instant,
    last_device_poll: Instant,
}

impl AudioSyncManager {
    pub fn new() -> Self {
        let settings = AudioSyncSettings::load();
        let router = SyncAudioRouter::new();
        router.set_relative_offset_ms(settings.relative_offset_ms);
        router.output_a.shared.set_trim_db(settings.trim_db_a);
        router.output_b.shared.set_trim_db(settings.trim_db_b);
        router
            .output_a
            .shared
            .set_invert_phase(settings.invert_phase_a);
        router
            .output_b
            .shared
            .set_invert_phase(settings.invert_phase_b);
        router.set_mute_music_during_pulse(settings.mute_music_during_pulse);

        Self {
            router,
            relative_offset_ms: settings.relative_offset_ms,
            wide_range: settings.wide_range_1000ms,
            sync_pulse: false,
            mute_music_pulse: settings.mute_music_during_pulse,
            hw_vol_a: HardwareVolumeState::default(),
            hw_vol_b: HardwareVolumeState::default(),
            master_ratio_a: 1.0,
            master_ratio_b: 1.0,
            master_dragging: false,
            trim_db_a: settings.trim_db_a,
            trim_db_b: settings.trim_db_b,
            solo_a: false,
            solo_b: false,
            phase_a: settings.invert_phase_a,
            phase_b: settings.invert_phase_b,
            status_message:
                "Pronto. Conecte suas caixas no Bluetooth do Windows e clique em Iniciar Roteamento."
                    .to_string(),
            last_hw_poll: Instant::now() - Duration::from_secs(5),
            last_device_poll: Instant::now() - Duration::from_secs(5),
            snapshot: DeviceSnapshot::default(),
            initialized: false,
            selected_input_id: String::new(),
            selected_out_a_id: "__NONE__".to_string(),
            selected_out_b_id: "__NONE__".to_string(),
            selected_bridge_id: String::new(),
            settings,
        }
    }

    pub fn ensure_initialized(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.refresh_devices(false);
            self.poll_hardware_volumes();
            self.recompute_master_ratios();
        }
    }

    pub fn stop_on_exit(&mut self) {
        if self.initialized {
            self.save_settings();
        }
        self.router.stop();
    }

    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.router.is_running()
    }

    fn find_input(&self, id: &str) -> Option<&AudioDeviceInfo> {
        self.snapshot.inputs.iter().find(|d| d.id == id)
    }

    fn find_output(&self, id: &str) -> Option<&AudioDeviceInfo> {
        if id == "__NONE__" {
            return None;
        }
        self.snapshot.outputs.iter().find(|d| d.id == id)
    }

    fn refresh_devices(&mut self, preserve_selection: bool) {
        let prev_in_id = if preserve_selection {
            Some(self.selected_input_id.clone())
        } else {
            self.settings.input_device_id.clone()
        };
        let prev_in_name = if preserve_selection {
            self.find_input(&self.selected_input_id)
                .map(|d| d.friendly_name.clone())
        } else {
            self.settings.input_device_name.clone()
        };

        let prev_a_id = if preserve_selection {
            Some(self.selected_out_a_id.clone())
        } else {
            self.settings.output_a_device_id.clone()
        };
        let prev_a_name = if preserve_selection {
            self.find_output(&self.selected_out_a_id)
                .map(|d| d.friendly_name.clone())
        } else {
            self.settings.output_a_device_name.clone()
        };

        let prev_b_id = if preserve_selection {
            Some(self.selected_out_b_id.clone())
        } else {
            self.settings.output_b_device_id.clone()
        };
        let prev_b_name = if preserve_selection {
            self.find_output(&self.selected_out_b_id)
                .map(|d| d.friendly_name.clone())
        } else {
            self.settings.output_b_device_name.clone()
        };

        self.snapshot = enumerate_snapshot();
        self.last_device_poll = Instant::now();

        if let Some(b) = self
            .snapshot
            .bridges
            .iter()
            .find(|b| b.id == self.selected_bridge_id)
            .or_else(|| self.snapshot.bridges.iter().find(|b| b.is_active))
            .or_else(|| self.snapshot.bridges.first())
        {
            self.selected_bridge_id = b.id.clone();
        } else {
            self.selected_bridge_id.clear();
        }

        let picked_in = match_device(
            &self.snapshot.inputs,
            prev_in_id.as_deref(),
            prev_in_name.as_deref(),
        )
        .or_else(|| {
            self.snapshot
                .inputs
                .iter()
                .find(|d| d.is_virtual_bridge() && d.flow == DeviceFlow::Render)
        })
        .or_else(|| self.snapshot.inputs.first());
        self.selected_input_id = picked_in.map(|d| d.id.clone()).unwrap_or_default();

        let picked_a = if prev_a_id.as_deref() == Some("__NONE__") && preserve_selection {
            None
        } else {
            match_device(
                &self.snapshot.outputs,
                prev_a_id.as_deref(),
                prev_a_name.as_deref(),
            )
            .or_else(|| {
                self.snapshot
                    .outputs
                    .iter()
                    .find(|d| contains_ci(&d.friendly_name, "boombox"))
            })
            .or_else(|| self.snapshot.outputs.iter().find(|d| d.is_bluetooth_or_jbl()))
            .or_else(|| {
                self.snapshot
                    .outputs
                    .iter()
                    .find(|d| !d.is_virtual_bridge() && d.id != self.selected_input_id)
            })
        };
        self.selected_out_a_id = picked_a
            .map(|d| d.id.clone())
            .unwrap_or_else(|| "__NONE__".to_string());

        let picked_b = if prev_b_id.as_deref() == Some("__NONE__") && preserve_selection {
            None
        } else {
            match_device(
                &self.snapshot.outputs,
                prev_b_id.as_deref(),
                prev_b_name.as_deref(),
            )
            .filter(|d| d.id != self.selected_out_a_id)
            .or_else(|| {
                self.snapshot
                    .outputs
                    .iter()
                    .find(|d| d.id != self.selected_out_a_id && contains_ci(&d.friendly_name, "xtreme"))
            })
            .or_else(|| {
                self.snapshot
                    .outputs
                    .iter()
                    .find(|d| d.id != self.selected_out_a_id && contains_ci(&d.friendly_name, "flip"))
            })
            .or_else(|| {
                self.snapshot
                    .outputs
                    .iter()
                    .find(|d| d.id != self.selected_out_a_id && d.is_bluetooth_or_jbl())
            })
            .or_else(|| {
                self.snapshot.outputs.iter().find(|d| {
                    d.id != self.selected_out_a_id
                        && !d.is_virtual_bridge()
                        && d.id != self.selected_input_id
                })
            })
        };
        self.selected_out_b_id = picked_b
            .map(|d| d.id.clone())
            .unwrap_or_else(|| "__NONE__".to_string());

        self.poll_hardware_volumes();
        self.recompute_master_ratios();
    }

    fn poll_hardware_volumes(&mut self) {
        self.hw_vol_a = read_hardware_volume(&self.selected_out_a_id);
        self.hw_vol_b = read_hardware_volume(&self.selected_out_b_id);
        self.last_hw_poll = Instant::now();
    }

    fn recompute_master_ratios(&mut self) {
        let va = if self.hw_vol_a.supported {
            self.hw_vol_a.scalar
        } else {
            0.0
        };
        let vb = if self.hw_vol_b.supported {
            self.hw_vol_b.scalar
        } else {
            0.0
        };
        let peak = va.max(vb);
        if peak > 0.005 {
            self.master_ratio_a = (va / peak).clamp(0.0, 1.0);
            self.master_ratio_b = (vb / peak).clamp(0.0, 1.0);
        } else {
            self.master_ratio_a = 1.0;
            self.master_ratio_b = 1.0;
        }
    }

    fn current_master_scalar(&self) -> f32 {
        let va = if self.hw_vol_a.supported {
            self.hw_vol_a.scalar
        } else {
            0.0
        };
        let vb = if self.hw_vol_b.supported {
            self.hw_vol_b.scalar
        } else {
            0.0
        };
        va.max(vb)
    }

    fn apply_master_scalar(&mut self, new_master: f32) {
        let m = new_master.clamp(0.0, 1.0);
        if self.hw_vol_a.supported {
            let target_a = (m * self.master_ratio_a).clamp(0.0, 1.0);
            self.hw_vol_a.scalar = target_a;
            let _ = set_hardware_volume(&self.selected_out_a_id, target_a);
        }
        if self.hw_vol_b.supported {
            let target_b = (m * self.master_ratio_b).clamp(0.0, 1.0);
            self.hw_vol_b.scalar = target_b;
            let _ = set_hardware_volume(&self.selected_out_b_id, target_b);
        }
    }

    fn set_offset_ms(&mut self, ms: f64, wide_range: Option<bool>, persist: bool) {
        if let Some(wr) = wide_range {
            self.wide_range = wr;
        } else if ms.abs() > 500.0 {
            self.wide_range = true;
        }
        let max_range = if self.wide_range { 1000.0 } else { 500.0 };
        self.relative_offset_ms = ms.clamp(-max_range, max_range).round();
        self.router.set_relative_offset_ms(self.relative_offset_ms);
        if persist {
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        let in_pair = self
            .find_input(&self.selected_input_id)
            .map(|d| (d.id.clone(), d.friendly_name.clone()));
        let a_pair = self
            .find_output(&self.selected_out_a_id)
            .map(|d| (d.id.clone(), d.friendly_name.clone()));
        let b_pair = self
            .find_output(&self.selected_out_b_id)
            .map(|d| (d.id.clone(), d.friendly_name.clone()));

        if let Some((id, name)) = in_pair {
            self.settings.input_device_id = Some(id);
            self.settings.input_device_name = Some(name);
        }
        if let Some((id, name)) = a_pair {
            self.settings.output_a_device_id = Some(id);
            self.settings.output_a_device_name = Some(name);
        } else {
            self.settings.output_a_device_id = None;
            self.settings.output_a_device_name = None;
        }
        if let Some((id, name)) = b_pair {
            self.settings.output_b_device_id = Some(id);
            self.settings.output_b_device_name = Some(name);
        } else {
            self.settings.output_b_device_id = None;
            self.settings.output_b_device_name = None;
        }

        self.settings.relative_offset_ms = self.relative_offset_ms;
        self.settings.wide_range_1000ms = self.wide_range;
        self.settings.trim_db_a = self.trim_db_a;
        self.settings.trim_db_b = self.trim_db_b;
        self.settings.invert_phase_a = self.phase_a;
        self.settings.invert_phase_b = self.phase_b;
        self.settings.mute_music_during_pulse = self.mute_music_pulse;
        self.settings.save();
    }

    fn warning_hint(&self) -> Option<String> {
        let in_dev = self.find_input(&self.selected_input_id)?;
        if in_dev.is_fxsound() {
            Some(
                "Aviso: Capturar direto de \"FxSound Audio Enhancer\" pega o áudio ANTES dos efeitos do FxSound. Para receber o som JÁ EQUALIZADO, ative a Ponte Virtual acima e selecione-a aqui E na saída do FxSound."
                    .to_string(),
            )
        } else if contains_ci(&in_dev.friendly_name, "virtual audio cable") {
            Some(
                "Dica: Se ouvir a voz \"trial\" no Virtual Audio Cable, prefira \"Steam Streaming Speakers\" acima (100% limpo)."
                    .to_string(),
            )
        } else {
            None
        }
    }

    fn to_full_dto(&self) -> AudioSyncFullStateDto {
        AudioSyncFullStateDto {
            inputs: self.snapshot.inputs.iter().map(AudioDeviceDto::from).collect(),
            outputs: self.snapshot.outputs.iter().map(AudioDeviceDto::from).collect(),
            bridges: self.snapshot.bridges.iter().map(AudioDeviceDto::from).collect(),
            selected_input_id: self.selected_input_id.clone(),
            selected_out_a_id: self.selected_out_a_id.clone(),
            selected_out_b_id: self.selected_out_b_id.clone(),
            selected_bridge_id: self.selected_bridge_id.clone(),
            relative_offset_ms: self.relative_offset_ms,
            wide_range: self.wide_range,
            sync_pulse: self.sync_pulse,
            mute_music_pulse: self.mute_music_pulse,
            hw_vol_a: self.hw_vol_a,
            hw_vol_b: self.hw_vol_b,
            master_scalar: self.current_master_scalar(),
            trim_db_a: self.trim_db_a,
            trim_db_b: self.trim_db_b,
            solo_a: self.solo_a,
            solo_b: self.solo_b,
            phase_a: self.phase_a,
            phase_b: self.phase_b,
            presets: self
                .settings
                .presets
                .iter()
                .enumerate()
                .map(|(index, p)| SyncPresetDto {
                    index,
                    display_label: p.display_label(),
                    preset: p.clone(),
                })
                .collect(),
            telemetry: self.router.telemetry(),
            warning_hint: self.warning_hint(),
            status_message: self.status_message.clone(),
        }
    }
}

fn match_device<'a>(
    list: &'a [AudioDeviceInfo],
    id: Option<&str>,
    name: Option<&str>,
) -> Option<&'a AudioDeviceInfo> {
    if let Some(id) = id {
        if !id.is_empty() && id != "__NONE__" {
            if let Some(d) = list.iter().find(|d| d.id.eq_ignore_ascii_case(id)) {
                return Some(d);
            }
        }
    }
    if let Some(name) = name {
        if !name.is_empty() {
            if let Some(d) = list
                .iter()
                .find(|d| d.friendly_name.eq_ignore_ascii_case(name))
            {
                return Some(d);
            }
        }
    }
    None
}

// =============================================================================
// COMANDOS TAURI (EXECUTADOS EM WORKER BLOCKING PARA GARANTIR COM MTA LIMPO)
// =============================================================================

async fn with_mgr<T, F>(mgr: Arc<Mutex<AudioSyncManager>>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&mut AudioSyncManager) -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let mut guard = mgr
            .lock()
            .map_err(|_| "Falha interna de lock do Audio Sync".to_string())?;
        guard.ensure_initialized();
        f(&mut guard)
    })
    .await
    .map_err(|e| format!("Falha interna na thread de áudio: {e}"))?
}

#[tauri::command]
pub async fn audio_sync_get_state(
    state: State<'_, AppState>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, |m| {
        if !m.master_dragging && m.last_hw_poll.elapsed() >= Duration::from_millis(250) {
            m.poll_hardware_volumes();
            m.recompute_master_ratios();
        }
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_refresh_devices(
    state: State<'_, AppState>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, |m| {
        m.refresh_devices(true);
        m.status_message = "Lista de dispositivos Bluetooth/WASAPI atualizada.".to_string();
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_get_telemetry(
    state: State<'_, AppState>,
) -> Result<AudioSyncTelemetryDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, |m| {
        if !m.master_dragging && m.last_hw_poll.elapsed() >= Duration::from_millis(250) {
            m.poll_hardware_volumes();
            m.recompute_master_ratios();
        }
        let mut devices_changed = false;
        if !m.router.is_running() && m.last_device_poll.elapsed() >= Duration::from_millis(2500) {
            m.last_device_poll = Instant::now();
            let fresh = enumerate_snapshot();
            if fresh.outputs.len() != m.snapshot.outputs.len()
                || fresh.inputs.len() != m.snapshot.inputs.len()
                || fresh.bridges.len() != m.snapshot.bridges.len()
            {
                m.refresh_devices(true);
                m.status_message = "Novo dispositivo de áudio/Bluetooth detectado!".to_string();
                devices_changed = true;
            }
        }
        Ok(AudioSyncTelemetryDto {
            telemetry: m.router.telemetry(),
            hw_vol_a: m.hw_vol_a,
            hw_vol_b: m.hw_vol_b,
            master_scalar: m.current_master_scalar(),
            devices_changed,
        })
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_select_devices(
    state: State<'_, AppState>,
    input_id: Option<String>,
    out_a_id: Option<String>,
    out_b_id: Option<String>,
    bridge_id: Option<String>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        if m.router.is_running() && (input_id.is_some() || out_a_id.is_some() || out_b_id.is_some())
        {
            return Err("Pare o roteamento antes de trocar Entrada ou Caixas de saída.".to_string());
        }
        if let Some(id) = input_id {
            m.selected_input_id = id;
        }
        if let Some(id) = out_a_id {
            m.selected_out_a_id = id;
        }
        if let Some(id) = out_b_id {
            m.selected_out_b_id = id;
        }
        if let Some(id) = bridge_id {
            m.selected_bridge_id = id;
        }
        m.poll_hardware_volumes();
        m.recompute_master_ratios();
        m.save_settings();
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_toggle_routing(
    state: State<'_, AppState>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    let res = with_mgr(mgr, |m| {
        if m.router.is_running() {
            m.router.stop();
            m.status_message = "Roteamento parado.".to_string();
            return Ok(m.to_full_dto());
        }

        let Some(input) = m.find_input(&m.selected_input_id).cloned() else {
            return Err("Selecione um dispositivo de Entrada primeiro.".to_string());
        };
        let out_a = m.find_output(&m.selected_out_a_id).cloned();
        let out_b = m.find_output(&m.selected_out_b_id).cloned();

        m.save_settings();
        m.router
            .start(&input, out_a.as_ref(), out_b.as_ref(), m.relative_offset_ms)?;
        m.status_message =
            "Roteamento ativo! Ajuste o delay (← / →) e os volumes individuais.".to_string();
        Ok(m.to_full_dto())
    })
    .await;

    match &res {
        Ok(dto) => {
            state.push_log(
                "INFO",
                "AUDIO-SYNC",
                if dto.telemetry.is_running {
                    format!(
                        "Roteamento iniciado ({}, offset {:.0} ms)",
                        dto.telemetry.input_status, dto.relative_offset_ms
                    )
                } else {
                    "Roteamento parado".to_string()
                },
            );
        }
        Err(e) => {
            state.push_log("ERR", "AUDIO-SYNC", format!("Falha ao iniciar roteamento: {e}"));
        }
    }
    res
}

#[tauri::command]
pub async fn audio_sync_enable_bridge(
    state: State<'_, AppState>,
    bridge_id: String,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        set_endpoint_enabled(&bridge_id, true)?;
        let name = m
            .snapshot
            .bridges
            .iter()
            .find(|b| b.id == bridge_id)
            .map(|b| b.friendly_name.clone())
            .unwrap_or_else(|| "Ponte Virtual".to_string());
        m.refresh_devices(true);
        m.selected_bridge_id = bridge_id.clone();
        if !m.router.is_running() {
            m.selected_input_id = bridge_id;
        }
        m.save_settings();
        m.status_message =
            format!("\"{name}\" ativada e selecionada! Agora escolha-a como saída no FxSound.");
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_open_fxsound() -> Result<String, String> {
    let candidates = [
        r"C:\Program Files\FxSound LLC\FxSound\FxSound.exe",
        r"C:\Program Files (x86)\FxSound LLC\FxSound\FxSound.exe",
    ];
    for path in candidates {
        if std::path::Path::new(path).exists() && Command::new(path).spawn().is_ok() {
            return Ok("FxSound aberto! Selecione a Ponte Virtual na saída do FxSound.".to_string());
        }
    }
    Err("Não foi possível localizar o FxSound.exe no caminho padrão.".to_string())
}

#[tauri::command]
pub async fn audio_sync_set_offset(
    state: State<'_, AppState>,
    offset_ms: f64,
    wide_range: Option<bool>,
    persist: Option<bool>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        m.set_offset_ms(offset_ms, wide_range, persist.unwrap_or(true));
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_set_pulse(
    state: State<'_, AppState>,
    enabled: Option<bool>,
    mute_music: Option<bool>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        if let Some(en) = enabled {
            m.sync_pulse = en;
            m.router.set_sync_pulse(en);
            if en && !m.router.is_running() {
                m.status_message =
                    "Pulso armado! Clique em INICIAR ROTEAMENTO para ouvir nas caixas.".to_string();
            }
        }
        if let Some(mm) = mute_music {
            m.mute_music_pulse = mm;
            m.router.set_mute_music_during_pulse(mm);
            m.save_settings();
        }
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_set_hw_volume(
    state: State<'_, AppState>,
    channel: String,
    scalar: f32,
) -> Result<AudioSyncTelemetryDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        let clamped = scalar.clamp(0.0, 1.0);
        if channel.eq_ignore_ascii_case("a") {
            m.hw_vol_a.scalar = clamped;
            let _ = set_hardware_volume(&m.selected_out_a_id, clamped);
        } else {
            m.hw_vol_b.scalar = clamped;
            let _ = set_hardware_volume(&m.selected_out_b_id, clamped);
        }
        m.recompute_master_ratios();
        Ok(AudioSyncTelemetryDto {
            telemetry: m.router.telemetry(),
            hw_vol_a: m.hw_vol_a,
            hw_vol_b: m.hw_vol_b,
            master_scalar: m.current_master_scalar(),
            devices_changed: false,
        })
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_set_master_volume(
    state: State<'_, AppState>,
    scalar: f32,
    dragging: bool,
) -> Result<AudioSyncTelemetryDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        if dragging && !m.master_dragging {
            m.recompute_master_ratios();
        }
        m.master_dragging = dragging;
        m.apply_master_scalar(scalar);
        Ok(AudioSyncTelemetryDto {
            telemetry: m.router.telemetry(),
            hw_vol_a: m.hw_vol_a,
            hw_vol_b: m.hw_vol_b,
            master_scalar: m.current_master_scalar(),
            devices_changed: false,
        })
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_equalize_volumes(
    state: State<'_, AppState>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, |m| {
        m.poll_hardware_volumes();
        let avg = if m.hw_vol_a.supported && m.hw_vol_b.supported {
            (m.hw_vol_a.scalar + m.hw_vol_b.scalar) * 0.5
        } else {
            m.current_master_scalar()
        };
        if m.hw_vol_a.supported {
            m.hw_vol_a.scalar = avg;
            let _ = set_hardware_volume(&m.selected_out_a_id, avg);
        }
        if m.hw_vol_b.supported {
            m.hw_vol_b.scalar = avg;
            let _ = set_hardware_volume(&m.selected_out_b_id, avg);
        }
        m.recompute_master_ratios();
        m.status_message = format!("Ambas as caixas igualadas em {:.0}% (AVRCP).", avg * 100.0);
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_set_channel_dsp(
    state: State<'_, AppState>,
    channel: String,
    trim_db: Option<f32>,
    muted: Option<bool>,
    solo: Option<bool>,
    phase: Option<bool>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        let is_a = channel.eq_ignore_ascii_case("a");
        let mut need_save = false;

        if let Some(db) = trim_db {
            let clamped = db.clamp(-18.0, 6.0);
            if is_a {
                m.trim_db_a = clamped;
                m.router.output_a.shared.set_trim_db(clamped);
            } else {
                m.trim_db_b = clamped;
                m.router.output_b.shared.set_trim_db(clamped);
            }
            need_save = true;
        }

        if let Some(mu) = muted {
            if is_a {
                m.hw_vol_a.muted = mu;
                let _ = set_hardware_mute(&m.selected_out_a_id, mu);
                m.router.output_a.shared.set_muted(mu);
            } else {
                m.hw_vol_b.muted = mu;
                let _ = set_hardware_mute(&m.selected_out_b_id, mu);
                m.router.output_b.shared.set_muted(mu);
            }
        }

        if let Some(so) = solo {
            if is_a {
                m.solo_a = so;
            } else {
                m.solo_b = so;
            }
            m.router.set_solo(m.solo_a, m.solo_b);
        }

        if let Some(ph) = phase {
            if is_a {
                m.phase_a = ph;
                m.router.output_a.shared.set_invert_phase(ph);
            } else {
                m.phase_b = ph;
                m.router.output_b.shared.set_invert_phase(ph);
            }
            need_save = true;
        }

        if need_save {
            m.save_settings();
        }
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_save_preset(
    state: State<'_, AppState>,
    custom_name: Option<String>,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        let name_a = m
            .find_output(&m.selected_out_a_id)
            .map(|d| d.short_label())
            .unwrap_or_else(|| "Caixa A".to_string());
        let name_b = m
            .find_output(&m.selected_out_b_id)
            .map(|d| d.short_label())
            .unwrap_or_else(|| "Caixa B".to_string());
        let preset_name = custom_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Festa ({name_a} + {name_b})"));

        m.settings
            .presets
            .retain(|p| !p.name.eq_ignore_ascii_case(&preset_name));

        let preset = SyncPreset {
            name: preset_name.clone(),
            input_name: m
                .find_input(&m.selected_input_id)
                .map(|d| d.friendly_name.clone()),
            output_a_name: m
                .find_output(&m.selected_out_a_id)
                .map(|d| d.friendly_name.clone()),
            output_b_name: m
                .find_output(&m.selected_out_b_id)
                .map(|d| d.friendly_name.clone()),
            relative_offset_ms: m.relative_offset_ms,
            hw_vol_a: m.hw_vol_a.scalar,
            hw_vol_b: m.hw_vol_b.scalar,
            trim_db_a: m.trim_db_a,
            trim_db_b: m.trim_db_b,
            invert_phase_a: m.phase_a,
            invert_phase_b: m.phase_b,
        };
        m.settings.presets.insert(0, preset);
        m.settings.save();
        m.status_message = format!("Preset \"{preset_name}\" salvo!");
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_load_preset(
    state: State<'_, AppState>,
    index: usize,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        let Some(p) = m.settings.presets.get(index).cloned() else {
            return Err("Preset não encontrado.".to_string());
        };

        if p.relative_offset_ms.abs() > 500.0 {
            m.wide_range = true;
        }
        m.set_offset_ms(p.relative_offset_ms, None, true);

        m.trim_db_a = p.trim_db_a;
        m.trim_db_b = p.trim_db_b;
        m.router.output_a.shared.set_trim_db(m.trim_db_a);
        m.router.output_b.shared.set_trim_db(m.trim_db_b);

        m.phase_a = p.invert_phase_a;
        m.phase_b = p.invert_phase_b;
        m.router.output_a.shared.set_invert_phase(m.phase_a);
        m.router.output_b.shared.set_invert_phase(m.phase_b);

        if !m.router.is_running() {
            if let Some(ref na) = p.output_a_name {
                if let Some(d) = m
                    .snapshot
                    .outputs
                    .iter()
                    .find(|d| d.friendly_name.eq_ignore_ascii_case(na))
                {
                    m.selected_out_a_id = d.id.clone();
                }
            }
            if let Some(ref nb) = p.output_b_name {
                if let Some(d) = m
                    .snapshot
                    .outputs
                    .iter()
                    .find(|d| d.friendly_name.eq_ignore_ascii_case(nb))
                {
                    m.selected_out_b_id = d.id.clone();
                }
            }
        }

        let _ = set_hardware_volume(&m.selected_out_a_id, p.hw_vol_a);
        let _ = set_hardware_volume(&m.selected_out_b_id, p.hw_vol_b);
        m.poll_hardware_volumes();
        m.recompute_master_ratios();
        m.status_message = format!("Preset \"{}\" carregado (delay + volumes AVRCP).", p.name);
        Ok(m.to_full_dto())
    })
    .await
}

#[tauri::command]
pub async fn audio_sync_delete_preset(
    state: State<'_, AppState>,
    index: usize,
) -> Result<AudioSyncFullStateDto, String> {
    let mgr = Arc::clone(&state.audio_sync);
    with_mgr(mgr, move |m| {
        if index >= m.settings.presets.len() {
            return Err("Preset inválido.".to_string());
        }
        let removed = m.settings.presets.remove(index);
        m.settings.save();
        m.status_message = format!("Preset \"{}\" excluído.", removed.name);
        Ok(m.to_full_dto())
    })
    .await
}
