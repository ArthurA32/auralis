//! Protocolo 4 da Harman/JBL (`00 DD` + TLVs em Little-Endian) para a geracao 2025/2026+:
//! JBL Boombox 4, Xtreme 5, Pulse 6, Clip 6, Grip, Go 5, Charge Essential 3 SE, Flip Essential 3 SE.
//!
//! Portado fielmente de:
//! - `com.harman.sdk.protocol4.cmd.AssembleCmd`
//! - `com.harman.sdk.protocol4.cmd.PortableControl`
//! - `com.harman.sdk.protocol4.cmd.imp.DeviceFeature`
//! - `com.harman.sdk.protocol4.cmd.imp.HeaderCommandID`
//! - `com.harman.sdk.message.EQCategoryMapperProtocol4`
//! - `com.harman.sdk.command.CommandProcessor.processP4Command`
//!
//! Totalmente isolado do protocolo Vimicro `0xAA` para garantir zero regressao nas caixas legadas.

use crate::ble_adv::DeviceRole;
use crate::protocol::aa::{BatteryReading, SpeakerDevInfo};
use crate::protocol::eq::{Advanced7BandEqState, EqCategory, FilterParamJson};
use std::collections::BTreeMap;

/// Prefixo de 2 bytes do Protocolo 4 (`56576 = 0xDD00` em Little-Endian -> `[0x00, 0xDD]`).
pub const P4_MAGIC: [u8; 2] = [0x00, 0xDD];
/// Tamanho maximo de payload por pacote P4 segundo `AssembleCmd.java` (490 bytes).
pub const P4_MAX_CHUNK_PAYLOAD: usize = 490;

// HeaderCommandID (`HeaderCommandID.java`)
pub const P4_CMD_GET: u16 = 0x0001;
pub const P4_CMD_SET: u16 = 0x0002;
pub const P4_CMD_NOTIFY_TO_APP: u16 = 0x0003;
pub const P4_CMD_NOTIFY_TO_DEVICE: u16 = 0x0004;

// DeviceFeature IDs (`DeviceFeature.java`)
pub const FEAT_PRODUCT_ID: u16 = 4;
pub const FEAT_COLOR_ID: u16 = 5;
pub const FEAT_DEVICE_NAME: u16 = 6;
pub const FEAT_SERIAL_LEFT: u16 = 8;
pub const FEAT_MAC_ADDRESS: u16 = 10;
pub const FEAT_FIRMWARE: u16 = 12;
pub const FEAT_BATTERY: u16 = 13;
pub const FEAT_FEEDBACK_TONE: u16 = 3136; // 0x0C40
pub const FEAT_EQ_INFO_QUERY: u16 = 3585; // 0x0E01
pub const FEAT_EQ_INFO: u16 = 3586; // 0x0E02
pub const FEAT_CUSTOM_EQ_DATA: u16 = 3710; // 0x0E7E
pub const FEAT_SET_EQ: u16 = 3711; // 0x0E7F
pub const FEAT_AURACAST_MODE: u16 = 8196; // 0x2004
pub const FEAT_PLAYTIME_BOOST: u16 = 8198; // 0x2006
pub const FEAT_PARTY_GROUP_TYPE: u16 = 11265; // 0x2C01
pub const FEAT_PARTY_ROLE: u16 = 11267; // 0x2C03

/// Passos de ganho da banda 0 (125 Hz) na linha Grip / Go 5 / Essential 3 SE (`PortableControl.java:1114`).
pub const GRIP_BAND0_GAINS: [f32; 25] = [
    6.0, 5.5, 5.0, 4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.0, 0.5, 0.0, -0.75, -1.5, -2.25, -3.0,
    -3.75, -4.5, -5.25, -6.0, -6.75, -7.5, -8.25, -9.0,
];

/// Passos de ganho das bandas 1..6 (250 Hz..8 kHz) na linha Grip / Go 5 / Essential 3 SE (`PortableControl.java:1113`).
pub const GRIP_OTHER_GAINS: [f32; 25] = [
    6.0, 5.5, 5.0, 4.5, 4.0, 3.5, 3.0, 2.5, 2.0, 1.5, 1.0, 0.5, 0.0, -0.5, -1.0, -1.5, -2.0,
    -2.5, -3.0, -3.5, -4.0, -4.5, -5.0, -5.5, -6.0,
];

/// Mapeia `EqCategory` legado (0xAA) para o byte de categoria do Protocolo 4 (`EQCategoryMapperProtocol4`).
pub fn eq_category_to_p4(cat: EqCategory) -> u8 {
    match cat {
        EqCategory::Signature => 0x80,
        EqCategory::Relaxing => 0x81,
        EqCategory::Energetic => 0x82,
        EqCategory::Extreme => 0x83,
        EqCategory::Chill => 0x85,
        EqCategory::Vocal => 0x02,
        EqCategory::Custom | EqCategory::CustomC2 => 0xC1,
        _ => 0x80,
    }
}

/// Mapeia o byte de categoria do Protocolo 4 de volta para `EqCategory` (`EQCategoryMapperProtocol4.getOldCategoryId`).
pub fn p4_to_eq_category(p4_byte: u8) -> EqCategory {
    match p4_byte {
        0x80 => EqCategory::Signature,
        0x81 => EqCategory::Relaxing,
        0x82 => EqCategory::Energetic,
        0x83 => EqCategory::Extreme,
        0x85 => EqCategory::Chill,
        0x02 => EqCategory::Vocal,
        0x00 | 0xC1 | 0xC2 => EqCategory::CustomC2,
        _ => EqCategory::Signature,
    }
}

/// Empacota um payload arbitrario no formato de 1 ou mais pacotes P4 (`00 DD`),
/// respeitando o limite de 490 bytes por pacote (`AssembleCmd.java`).
pub fn assemble_p4_packets(cmd_id: u16, payload: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if payload.is_empty() {
        vec![&[]]
    } else {
        payload.chunks(P4_MAX_CHUNK_PAYLOAD).collect()
    };
    let count = chunks.len().min(255) as u8;
    let mut packets = Vec::with_capacity(chunks.len());
    for (idx, chunk) in chunks.into_iter().take(255).enumerate() {
        let mut pkt = Vec::with_capacity(8 + chunk.len());
        pkt.extend_from_slice(&P4_MAGIC);
        pkt.extend_from_slice(&cmd_id.to_le_bytes());
        pkt.push(count);
        pkt.push(idx as u8);
        pkt.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        pkt.extend_from_slice(chunk);
        packets.push(pkt);
    }
    packets
}

/// Monta pacotes P4 `GET_DEVICE_INFO_0001` para uma lista de feature IDs.
pub fn build_get(features: &[u16]) -> Vec<Vec<u8>> {
    let mut payload = Vec::with_capacity(features.len() * 2);
    for &f in features {
        payload.extend_from_slice(&f.to_le_bytes());
    }
    assemble_p4_packets(P4_CMD_GET, &payload)
}

/// Monta pacotes P4 `SET_DEVICE_INFO_0002` para uma lista de pares `(feature_id, value)`.
pub fn build_set(items: &[(u16, &[u8])]) -> Vec<Vec<u8>> {
    let total_len: usize = items.iter().map(|(_, v)| 4 + v.len()).sum();
    let mut payload = Vec::with_capacity(total_len);
    for &(feat, val) in items {
        payload.extend_from_slice(&feat.to_le_bytes());
        payload.extend_from_slice(&(val.len() as u16).to_le_bytes());
        payload.extend_from_slice(val);
    }
    assemble_p4_packets(P4_CMD_SET, &payload)
}

pub fn build_get_core_info() -> Vec<Vec<u8>> {
    build_get(&[
        FEAT_BATTERY,
        FEAT_FIRMWARE,
        FEAT_SERIAL_LEFT,
        FEAT_DEVICE_NAME,
        FEAT_PRODUCT_ID,
    ])
}

pub fn build_get_extra_info() -> Vec<Vec<u8>> {
    build_get(&[
        FEAT_COLOR_ID,
        FEAT_MAC_ADDRESS,
        FEAT_FEEDBACK_TONE,
        FEAT_PARTY_ROLE,
        FEAT_PARTY_GROUP_TYPE,
    ])
}

pub fn build_get_battery() -> Vec<Vec<u8>> {
    build_get(&[FEAT_BATTERY])
}

pub fn build_get_feedback_tone() -> Vec<Vec<u8>> {
    build_get(&[FEAT_FEEDBACK_TONE])
}

pub fn build_set_feedback_tone(enabled: bool) -> Vec<Vec<u8>> {
    let byte = if enabled { 0x80 } else { 0x00 };
    build_set(&[(FEAT_FEEDBACK_TONE, &[byte])])
}

pub fn build_get_party_role() -> Vec<Vec<u8>> {
    build_get(&[FEAT_PARTY_ROLE, FEAT_PARTY_GROUP_TYPE])
}

/// Ativa ou desativa Auracast no Protocolo 4 (`Protocol4AuraCastCommand`: `00 dd 02 00 01 00 05 00 04 20 01 00 01`).
pub fn build_set_auracast(enabled: bool) -> Vec<Vec<u8>> {
    let byte = if enabled { 0x01 } else { 0x00 };
    build_set(&[(FEAT_AURACAST_MODE, &[byte])])
}

/// Consulta EQ atual no Protocolo 4 (`PortableControl.getEQData`: SET `EQInfoQuery = [0xFF]`).
pub fn build_query_eq() -> Vec<Vec<u8>> {
    build_set(&[(FEAT_EQ_INFO_QUERY, &[0xFF])])
}

/// Monta o payload de `FEAT_EQ_INFO (3586)` para Boombox 4 / Xtreme 5 / Pulse 6 / Clip 6
/// (`PortableControl.getEQPayload`):
/// `[p4_cat, 0x01, 0x07, 0u32 BE, 48000u32 BE, 0u32 BE, 0u32 BE]`
/// seguido de 7 blocos `[type: 1B, freq: f32 BE, gain: f32 BE, q: f32 BE]`.
pub fn encode_p4_standard_eq_value(cat: EqCategory, params: &[FilterParamJson]) -> Vec<u8> {
    let sample_rate = params.first().map(|p| p.sample_rate).unwrap_or(48_000);
    let band_count = params.len().min(7);
    let mut out = Vec::with_capacity(19 + band_count * 13);
    out.push(eq_category_to_p4(cat));
    out.push(0x01);
    out.push(band_count as u8);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&sample_rate.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    for p in params.iter().take(band_count) {
        out.push(p.filter_type_byte());
        out.extend_from_slice(&p.frequency.to_be_bytes());
        out.extend_from_slice(&p.gain.to_be_bytes());
        out.extend_from_slice(&p.q_value.to_be_bytes());
    }
    out
}

pub fn build_set_eq_standard(cat: EqCategory, params: &[FilterParamJson]) -> Vec<Vec<u8>> {
    let val = encode_p4_standard_eq_value(cat, params);
    build_set(&[(FEAT_EQ_INFO, &val)])
}

fn nearest_step_index(table: &[f32; 25], gain: f32) -> u8 {
    let mut best_idx = 12usize; // 0.0 dB
    let mut best_diff = f32::INFINITY;
    for (idx, &v) in table.iter().enumerate() {
        let d = (v - gain).abs();
        if d < best_diff {
            best_diff = d;
            best_idx = idx;
        }
    }
    best_idx as u8
}

/// Monta o payload de `FEAT_SET_EQ (3711)` para Grip / Go 5 / Charge Essential 3 SE / Flip Essential 3 SE
/// (`PortableControl.getGripEQPayload`).
pub fn encode_p4_grip_eq_value(cat: EqCategory, custom_gains: Option<&[f32; 7]>) -> Vec<u8> {
    let p4_cat = eq_category_to_p4(cat);
    if matches!(cat, EqCategory::Custom | EqCategory::CustomC2) {
        let gains = custom_gains.copied().unwrap_or([0.0; 7]);
        let mut out = Vec::with_capacity(8);
        out.push(p4_cat);
        out.push(nearest_step_index(&GRIP_BAND0_GAINS, gains[0]));
        for &g in &gains[1..7] {
            out.push(nearest_step_index(&GRIP_OTHER_GAINS, g));
        }
        out
    } else {
        vec![p4_cat]
    }
}

pub fn build_set_eq_grip(cat: EqCategory, custom_gains: Option<&[f32; 7]>) -> Vec<Vec<u8>> {
    let val = encode_p4_grip_eq_value(cat, custom_gains);
    build_set(&[(FEAT_SET_EQ, &val)])
}

/// Um TLV decodificado de uma resposta/notificacao Protocolo 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P4Tlv {
    pub feature_id: u16,
    pub value: Vec<u8>,
}

/// Mensagem Protocolo 4 completa (apos remontagem de transporte BLE e multi-pacote).
#[derive(Debug, Clone)]
pub struct P4Message {
    pub cmd_id: u16,
    pub status_code: u16,
    pub payload: Vec<u8>,
    pub tlvs: Vec<P4Tlv>,
}

/// Analisa TLVs `[feature_id: u16 LE][len: u16 LE][value: len bytes]` do payload remontado.
pub fn parse_p4_tlvs(data: &[u8]) -> Vec<P4Tlv> {
    let mut tlvs = Vec::new();
    let mut pos = 0usize;
    while pos + 4 <= data.len() {
        let feature_id = u16::from_le_bytes([data[pos], data[pos + 1]]);
        let len = u16::from_le_bytes([data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        if pos + len > data.len() {
            break;
        }
        tlvs.push(P4Tlv {
            feature_id,
            value: data[pos..pos + len].to_vec(),
        });
        pos += len;
    }
    tlvs
}

/// Remontador robusto de pacotes Protocolo 4 (`00 DD`):
/// 1) Remonta fragmentacao de MTU BLE (quando uma notificacao GATT e menor que `8 + payload_len`).
/// 2) Remonta multi-pacotes logicos (`packet_count > 1`) e extrai o `status_code` (2 bytes LE)
///    no pacote `packet_index == 0` conforme `CommandProcessor.processP4Command`.
#[derive(Default)]
pub struct P4Reassembler {
    rx_buf: Vec<u8>,
    in_flight_cmd: Option<u16>,
    expected_count: u8,
    status_code: u16,
    parts: BTreeMap<u8, Vec<u8>>,
}

impl P4Reassembler {
    pub fn clear(&mut self) {
        self.rx_buf.clear();
        self.in_flight_cmd = None;
        self.expected_count = 0;
        self.status_code = 0;
        self.parts.clear();
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<P4Message> {
        self.rx_buf.extend_from_slice(chunk);
        let mut out = Vec::new();

        loop {
            // Alinha no header 00 DD
            let Some(start) = self.rx_buf.windows(2).position(|w| w == P4_MAGIC) else {
                if self.rx_buf.last() == Some(&0x00) {
                    let keep = vec![0x00];
                    self.rx_buf = keep;
                } else {
                    self.rx_buf.clear();
                }
                break;
            };
            if start > 0 {
                self.rx_buf.drain(0..start);
            }
            if self.rx_buf.len() < 8 {
                break;
            }

            let cmd_id = u16::from_le_bytes([self.rx_buf[2], self.rx_buf[3]]);
            let pkt_count = self.rx_buf[4];
            let pkt_idx = self.rx_buf[5];
            let payload_len = u16::from_le_bytes([self.rx_buf[6], self.rx_buf[7]]) as usize;
            let total_pkt_len = 8 + payload_len;

            if self.rx_buf.len() < total_pkt_len {
                // Aguarda proxima notificacao GATT do mesmo pacote
                break;
            }

            let pkt: Vec<u8> = self.rx_buf.drain(0..total_pkt_len).collect();

            // SET_DEVICE_INFO_0002 retorna apenas status code de ACK (2B), sem TLVs
            if cmd_id == P4_CMD_SET {
                let st = if pkt.len() >= 10 {
                    u16::from_le_bytes([pkt[8], pkt[9]])
                } else {
                    0
                };
                out.push(P4Message {
                    cmd_id,
                    status_code: st,
                    payload: Vec::new(),
                    tlvs: Vec::new(),
                });
                continue;
            }

            if cmd_id != P4_CMD_GET && cmd_id != P4_CMD_NOTIFY_TO_APP {
                continue;
            }

            if pkt_count == 0 {
                continue;
            }

            if pkt_count == 1 || self.in_flight_cmd != Some(cmd_id) || pkt_idx == 0 {
                self.parts.clear();
                self.in_flight_cmd = Some(cmd_id);
                self.expected_count = pkt_count;
                self.status_code = 0;
            }

            // No pacote 0 de 00 DD, os bytes 8..10 sao statusCode (u16 LE)!
            let body_start = if pkt_idx == 0 {
                if pkt.len() < 10 {
                    self.parts.clear();
                    self.in_flight_cmd = None;
                    continue;
                }
                let st = u16::from_le_bytes([pkt[8], pkt[9]]);
                self.status_code = st;
                if st != 0 {
                    out.push(P4Message {
                        cmd_id,
                        status_code: st,
                        payload: Vec::new(),
                        tlvs: Vec::new(),
                    });
                    self.parts.clear();
                    self.in_flight_cmd = None;
                    continue;
                }
                10usize
            } else {
                8usize
            };

            self.parts.insert(pkt_idx, pkt[body_start..].to_vec());

            if self.parts.len() == self.expected_count as usize {
                let mut combined = Vec::new();
                for part in self.parts.values() {
                    combined.extend_from_slice(part);
                }
                let tlvs = parse_p4_tlvs(&combined);
                out.push(P4Message {
                    cmd_id,
                    status_code: self.status_code,
                    payload: combined,
                    tlvs,
                });
                self.parts.clear();
                self.in_flight_cmd = None;
            }
        }

        out
    }
}

/// Decodifica `FEAT_EQ_INFO (3586)` no formato Protocolo 4 (`CommandProcessor.processC2EQResponse(..., true)`):
/// `[0]=p4Cat, [2]=bandCount, [3..7] ou [7..11]=sampleRate, [19..]=bandas de 13 bytes (type, freq, gain, q)`.
pub fn parse_p4_standard_eq(value: &[u8]) -> Option<Advanced7BandEqState> {
    if value.len() < 32 {
        return None;
    }
    let cat = p4_to_eq_category(value[0]);
    let band_count = value[2] as usize;
    if band_count == 0 || band_count > 16 {
        return None;
    }
    // No RX P4, sampleRate pode vir em [3..7] ou [7..11] (como no TX getEQPayload)
    let sr_a = u32::from_be_bytes([value[3], value[4], value[5], value[6]]);
    let sr_b = if value.len() >= 11 {
        u32::from_be_bytes([value[7], value[8], value[9], value[10]])
    } else {
        0
    };
    let sample_rate = if (8_000..=192_000).contains(&sr_a) {
        sr_a
    } else if (8_000..=192_000).contains(&sr_b) {
        sr_b
    } else {
        48_000
    };

    let mut gains = Vec::with_capacity(band_count);
    let mut freqs = Vec::with_capacity(band_count);
    let mut pos = 18usize; // CommandProcessor.java:1476 -> r10 = 18 quando isProtocol4 == true
    for _ in 0..band_count {
        if pos + 13 >= value.len() {
            break;
        }
        // addC2Param com isProtocol4 = true: freq em [+2..+6], gain em [+6..+10]
        let freq = f32::from_be_bytes([
            value[pos + 2],
            value[pos + 3],
            value[pos + 4],
            value[pos + 5],
        ]);
        let gain = f32::from_be_bytes([
            value[pos + 6],
            value[pos + 7],
            value[pos + 8],
            value[pos + 9],
        ]);
        let clean_gain = if gain.is_finite() {
            ((gain.clamp(-6.0, 6.0) * 2.0).round()) / 2.0
        } else {
            0.0
        };
        gains.push(clean_gain);
        freqs.push(if freq.is_finite() { freq } else { 0.0 });
        pos += 13;
    }

    if gains.is_empty() {
        return None;
    }

    Some(Advanced7BandEqState {
        active_category: cat as u8,
        active_name: format!("{:?}", cat),
        sample_rate,
        custom_gains: gains,
        frequencies: freqs,
    })
}

/// Decodifica `FEAT_CUSTOM_EQ_DATA (3710)` da linha Grip / Go 5 / Essential 3 SE
/// (`CommandProcessor.processC2EQResponseGrip`).
pub fn parse_p4_grip_eq(value: &[u8]) -> Option<Advanced7BandEqState> {
    if value.len() < 8 {
        return None;
    }
    let cat = p4_to_eq_category(value[0]);
    let freqs = vec![125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
    let mut gains = Vec::with_capacity(7);
    for i in 0..7 {
        let idx = value[1 + i] as usize;
        let g = if i == 0 {
            GRIP_BAND0_GAINS.get(idx).copied().unwrap_or(0.0)
        } else {
            GRIP_OTHER_GAINS.get(idx).copied().unwrap_or(0.0)
        };
        gains.push(g.clamp(-6.0, 6.0));
    }
    Some(Advanced7BandEqState {
        active_category: cat as u8,
        active_name: format!("{:?}", cat),
        sample_rate: 48_000,
        custom_gains: gains,
        frequencies: freqs,
    })
}

/// Aplica os TLVs decodificados de respostas Protocolo 4 em `SpeakerDevInfo` e EQ opcional.
pub fn apply_p4_tlvs(
    tlvs: &[P4Tlv],
    pid_hint: Option<u16>,
    info: &mut SpeakerDevInfo,
    eq_out: &mut Option<Advanced7BandEqState>,
) {
    let eff_pid = info.pid.or(pid_hint);
    for tlv in tlvs {
        match tlv.feature_id {
            FEAT_PRODUCT_ID if tlv.value.len() >= 2 => {
                info.pid = Some(u16::from_le_bytes([tlv.value[0], tlv.value[1]]));
            }
            FEAT_COLOR_ID if !tlv.value.is_empty() => {
                info.mid = Some(tlv.value[0]);
            }
            FEAT_DEVICE_NAME if !tlv.value.is_empty() => {
                let s = String::from_utf8_lossy(&tlv.value)
                    .trim_matches(char::from(0))
                    .trim()
                    .to_string();
                if !s.is_empty() {
                    info.name = Some(s);
                }
            }
            FEAT_MAC_ADDRESS if tlv.value.len() == 6 => {
                info.classic_mac = Some(format!(
                    "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                    tlv.value[0],
                    tlv.value[1],
                    tlv.value[2],
                    tlv.value[3],
                    tlv.value[4],
                    tlv.value[5]
                ));
            }
            FEAT_FIRMWARE if !tlv.value.is_empty() => {
                let ver = tlv
                    .value
                    .iter()
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(".");
                if !ver.is_empty() {
                    info.firmware_version = Some(ver);
                }
            }
            FEAT_BATTERY if !tlv.value.is_empty() => {
                let raw = tlv.value[0];
                let (pct, charging) = if raw >= 128 {
                    ((raw - 128).min(100), true)
                } else if eff_pid == Some(0x2169) && raw == 127 {
                    (0, true)
                } else {
                    (raw.min(100), false)
                };
                info.battery = Some(BatteryReading {
                    percent: pct,
                    charging,
                    raw_byte: raw,
                });
            }
            FEAT_FEEDBACK_TONE if !tlv.value.is_empty() => {
                info.feedback_tone = Some((tlv.value[0] >> 7) != 0);
            }
            FEAT_PARTY_ROLE if !tlv.value.is_empty() => {
                info.role = Some(DeviceRole::from_p4_party_role(tlv.value[0]));
            }
            FEAT_PARTY_GROUP_TYPE if !tlv.value.is_empty() => {
                if tlv.value[0] == 0 {
                    info.role = Some(DeviceRole::Normal);
                }
            }
            FEAT_EQ_INFO => {
                if let Some(parsed) = parse_p4_standard_eq(&tlv.value) {
                    *eq_out = Some(parsed);
                }
            }
            FEAT_CUSTOM_EQ_DATA => {
                if let Some(parsed) = parse_p4_grip_eq(&tlv.value) {
                    *eq_out = Some(parsed);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::eq::load_flip7_presets;

    #[test]
    fn golden_vector_protocol4_auracast_matches_apk_exact_bytes() {
        // Vetor oficial verificado em Protocol4AuraCastCommand.java:
        // "00 dd 02 00 01 00 05 00 04 20 01 00 01"
        let pkts_on = build_set_auracast(true);
        assert_eq!(pkts_on.len(), 1);
        assert_eq!(
            pkts_on[0],
            vec![0x00, 0xdd, 0x02, 0x00, 0x01, 0x00, 0x05, 0x00, 0x04, 0x20, 0x01, 0x00, 0x01]
        );

        let pkts_off = build_set_auracast(false);
        assert_eq!(
            pkts_off[0],
            vec![0x00, 0xdd, 0x02, 0x00, 0x01, 0x00, 0x05, 0x00, 0x04, 0x20, 0x01, 0x00, 0x00]
        );
    }

    #[test]
    fn golden_vector_feedback_tone_and_eq_query() {
        // FeedbackToneStatus = 3136 (0x0C40 -> LE 40 0C), ON = 0x80, OFF = 0x00
        assert_eq!(
            build_set_feedback_tone(true)[0],
            vec![0x00, 0xdd, 0x02, 0x00, 0x01, 0x00, 0x05, 0x00, 0x40, 0x0c, 0x01, 0x00, 0x80]
        );
        assert_eq!(
            build_set_feedback_tone(false)[0],
            vec![0x00, 0xdd, 0x02, 0x00, 0x01, 0x00, 0x05, 0x00, 0x40, 0x0c, 0x01, 0x00, 0x00]
        );
        // EQInfoQuery = 3585 (0x0E01 -> LE 01 0E), val = [0xFF]
        assert_eq!(
            build_query_eq()[0],
            vec![0x00, 0xdd, 0x02, 0x00, 0x01, 0x00, 0x05, 0x00, 0x01, 0x0e, 0x01, 0x00, 0xff]
        );
    }

    #[test]
    fn reassembles_multipacket_rx_with_status_code_and_decodes_dev_info() {
        // Monta resposta GET_DEVICE_INFO_0001 dividida em 2 pacotes P4 e fragmentada em chunks BLE de 11 bytes
        let mut tlv_blob = Vec::new();
        // Battery: 78% carregando (0x80 | 78 = 0xCE)
        tlv_blob.extend_from_slice(&FEAT_BATTERY.to_le_bytes());
        tlv_blob.extend_from_slice(&1u16.to_le_bytes());
        tlv_blob.push(0x80 | 78);
        // Firmware: 0.4.2.1
        tlv_blob.extend_from_slice(&FEAT_FIRMWARE.to_le_bytes());
        tlv_blob.extend_from_slice(&4u16.to_le_bytes());
        tlv_blob.extend_from_slice(&[0, 4, 2, 1]);
        // Name: "JBL Boombox 4"
        let name = b"JBL Boombox 4";
        tlv_blob.extend_from_slice(&FEAT_DEVICE_NAME.to_le_bytes());
        tlv_blob.extend_from_slice(&(name.len() as u16).to_le_bytes());
        tlv_blob.extend_from_slice(name);
        // FeedbackTone: ON (0x80)
        tlv_blob.extend_from_slice(&FEAT_FEEDBACK_TONE.to_le_bytes());
        tlv_blob.extend_from_slice(&1u16.to_le_bytes());
        tlv_blob.push(0x80);
        // PartyRole: 2 => Master no Protocolo 4!
        tlv_blob.extend_from_slice(&FEAT_PARTY_ROLE.to_le_bytes());
        tlv_blob.extend_from_slice(&1u16.to_le_bytes());
        tlv_blob.push(0x02);

        let split = tlv_blob.len() / 2;
        let mut pkt0 = vec![0x00, 0xdd, 0x01, 0x00, 0x02, 0x00];
        pkt0.extend_from_slice(&((2 + split) as u16).to_le_bytes());
        pkt0.extend_from_slice(&0u16.to_le_bytes()); // statusCode = 0
        pkt0.extend_from_slice(&tlv_blob[..split]);

        let mut pkt1 = vec![0x00, 0xdd, 0x01, 0x00, 0x02, 0x01];
        pkt1.extend_from_slice(&((tlv_blob.len() - split) as u16).to_le_bytes());
        pkt1.extend_from_slice(&tlv_blob[split..]);

        let mut wire = Vec::new();
        wire.extend_from_slice(&pkt0);
        wire.extend_from_slice(&pkt1);

        let mut reasm = P4Reassembler::default();
        let mut msgs = Vec::new();
        for chunk in wire.chunks(11) {
            msgs.extend(reasm.push(chunk));
        }

        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].status_code, 0);

        let mut info = SpeakerDevInfo::default();
        let mut eq = None;
        apply_p4_tlvs(&msgs[0].tlvs, Some(0x214E), &mut info, &mut eq);

        assert_eq!(info.name.as_deref(), Some("JBL Boombox 4"));
        assert_eq!(info.firmware_version.as_deref(), Some("0.4.2.1"));
        let bat = info.battery.unwrap();
        assert_eq!(bat.percent, 78);
        assert!(bat.charging);
        assert_eq!(info.feedback_tone, Some(true));
        assert_eq!(info.role, Some(DeviceRole::Master));
    }

    #[test]
    fn p4_standard_eq_and_grip_eq_roundtrip() {
        // 1. Standard P4 EQ (Boombox 4 / Xtreme 5): freq ANTES de gain
        let mut base = load_flip7_presets()
            .into_iter()
            .find(|p| p.category_id == "SIGNATURE")
            .unwrap();
        let gains = [2.5_f32, 1.0, -0.5, 0.0, 1.5, -2.0, 3.0];
        for (p, &g) in base.params.iter_mut().zip(gains.iter()) {
            p.gain = g;
        }
        let encoded = encode_p4_standard_eq_value(EqCategory::CustomC2, &base.params);
        assert_eq!(encoded.len(), 19 + 7 * 13);
        assert_eq!(encoded[0], 0xC1); // CUSTOM_C2 -> 0xC1 no P4

        let parsed = parse_p4_standard_eq(&encoded).expect("P4 standard EQ valido");
        assert_eq!(parsed.active_category, EqCategory::CustomC2 as u8);
        assert_eq!(parsed.sample_rate, 48_000);
        assert_eq!(parsed.custom_gains, gains);
        assert_eq!(
            parsed.frequencies,
            vec![125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0]
        );

        // 2. Grip / Go 5 EQ (SetEQ / CustomEQData com indices 0..24)
        let grip_gains = [3.0_f32, 1.5, -1.0, 0.0, 2.0, -2.5, 4.0];
        let g_enc = encode_p4_grip_eq_value(EqCategory::CustomC2, Some(&grip_gains));
        assert_eq!(g_enc.len(), 8);
        assert_eq!(g_enc[0], 0xC1);
        let g_parsed = parse_p4_grip_eq(&g_enc).expect("P4 grip EQ valido");
        assert_eq!(g_parsed.active_category, EqCategory::CustomC2 as u8);
        assert_eq!(g_parsed.custom_gains, grip_gains);
    }
}
