//! Protocolo wire-level Vimicro `0xAA` (JBL Boombox 3, Xtreme 4, Flip 7, Charge 5/6, Pulse 5, etc.).
//! Validado empiricamente ao vivo contra a JBL Boombox 3 (`0x206D`).

use crate::ble_adv::DeviceRole;
use crate::crc16::format_mac;
use serde::{Deserialize, Serialize};

pub const HEADER_AA: u8 = 0xAA;

// IDs de comando (PacketFormat.java)
pub const CMD_DEV_ACK: u8 = 0x00;
pub const CMD_REQ_DEV_INFO: u8 = 0x11;
pub const CMD_RET_DEV_INFO: u8 = 0x12;
pub const CMD_REQ_DEV_INFO_TOKEN: u8 = 0x13;
pub const CMD_ROLE_INFO: u8 = 0x16;
pub const CMD_ROLE_CHECK: u8 = 0x17;
pub const CMD_REQ_VER: u8 = 0x41;
pub const CMD_REP_VER: u8 = 0x42;
pub const CMD_REQ_FEEDBACK_STATUS: u8 = 0x65;
pub const CMD_REP_FEEDBACK_STATUS: u8 = 0x66;
pub const CMD_SET_FEEDBACK_STATUS: u8 = 0x67;
pub const CMD_SET_LINK_MODE: u8 = 0x6A;
pub const CMD_RET_LINK_MODE: u8 = 0x6B;
pub const CMD_REQ_SIMPLE_EQ: u8 = 0x6C;
pub const CMD_RET_SIMPLE_EQ: u8 = 0x6D;
pub const CMD_SET_SIMPLE_EQ: u8 = 0x6E;
pub const CMD_SET_ADVANCE_EQ: u8 = 0x97;
pub const CMD_REQ_ADVANCE_EQ: u8 = 0x98;
pub const CMD_RET_ADVANCE_EQ: u8 = 0x99;
pub const CMD_RET_ANALYTICS_BR_EDR: u8 = 0x94;
pub const CMD_RET_PLAY_ANALYTICS_BR_EDR: u8 = 0x96;
pub const CMD_RET_UNSUPPORTED: u8 = 0xEE;

// Modos de enlace (`SetLinkModeCommand` / `HmDevice`)
pub const LINK_MODE_OFF: u8 = 0x00;
pub const LINK_MODE_PARTYBOOST: u8 = 0x01;
pub const LINK_MODE_AURACAST: u8 = 0x02;

/// Comandos que usam cabecalho de 4 bytes (`[0xAA, cmd, len_hi, len_lo, payload...]`).
pub fn is_long_bytes_cmd(cmd: u8) -> bool {
    matches!(
        cmd,
        CMD_SET_ADVANCE_EQ
            | CMD_REQ_ADVANCE_EQ
            | CMD_RET_ADVANCE_EQ
            | CMD_RET_ANALYTICS_BR_EDR
            | CMD_RET_PLAY_ANALYTICS_BR_EDR
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AaFrame {
    pub cmd: u8,
    pub payload: Vec<u8>,
    pub raw: Vec<u8>,
    /// True se o frame foi recebido completo conforme o campo `len`; false se truncado.
    pub complete: bool,
}

impl AaFrame {
    /// Serializa um comando no formato padrao (3 bytes) ou longo (4 bytes BE).
    pub fn encode(cmd: u8, payload: &[u8]) -> Vec<u8> {
        if is_long_bytes_cmd(cmd) {
            let len = payload.len() as u16;
            let mut out = Vec::with_capacity(4 + payload.len());
            out.push(HEADER_AA);
            out.push(cmd);
            out.push(((len >> 8) & 0xFF) as u8);
            out.push((len & 0xFF) as u8);
            out.extend_from_slice(payload);
            out
        } else {
            let mut out = Vec::with_capacity(3 + payload.len());
            out.push(HEADER_AA);
            out.push(cmd);
            out.push(payload.len() as u8);
            out.extend_from_slice(payload);
            out
        }
    }

    pub fn req_dev_info() -> Vec<u8> {
        Self::encode(CMD_REQ_DEV_INFO, &[])
    }

    pub fn req_battery() -> Vec<u8> {
        Self::encode(CMD_REQ_DEV_INFO_TOKEN, &[0x00, 0x44])
    }

    pub fn req_firmware_ver() -> Vec<u8> {
        Self::encode(CMD_REQ_VER, &[])
    }

    pub fn req_feedback_tone() -> Vec<u8> {
        Self::encode(CMD_REQ_FEEDBACK_STATUS, &[])
    }

    pub fn set_feedback_tone(enabled: bool) -> Vec<u8> {
        Self::encode(CMD_SET_FEEDBACK_STATUS, &[if enabled { 1 } else { 0 }])
    }

    pub fn req_role_check() -> Vec<u8> {
        Self::encode(CMD_ROLE_CHECK, &[])
    }

    pub fn set_link_mode(mode: u8) -> Vec<u8> {
        Self::encode(CMD_SET_LINK_MODE, &[mode])
    }

    pub fn req_simple_eq() -> Vec<u8> {
        Self::encode(CMD_REQ_SIMPLE_EQ, &[0x00])
    }

    pub fn set_simple_eq(payload: &[u8]) -> Vec<u8> {
        Self::encode(CMD_SET_SIMPLE_EQ, payload)
    }

    pub fn req_advanced_eq() -> Vec<u8> {
        Self::encode(CMD_REQ_ADVANCE_EQ, &[])
    }

    pub fn set_advanced_eq(payload: &[u8]) -> Vec<u8> {
        Self::encode(CMD_SET_ADVANCE_EQ, payload)
    }

    /// Decodifica uma unica notificacao BLE `0xAA` (lidando com padding final como `AA 42 04 00 08 02 02 00`).
    pub fn decode_packet(data: &[u8]) -> Option<Self> {
        if data.len() < 3 || data[0] != HEADER_AA {
            return None;
        }
        let cmd = data[1];
        let (hdr_len, expected_len) = if is_long_bytes_cmd(cmd) {
            if data.len() < 4 {
                return None;
            }
            (4usize, u16::from_be_bytes([data[2], data[3]]) as usize)
        } else {
            (3usize, data[2] as usize)
        };

        let avail = data.len().saturating_sub(hdr_len);
        let complete = avail >= expected_len;
        let take = avail.min(expected_len);
        let payload = data[hdr_len..hdr_len + take].to_vec();

        Some(Self {
            cmd,
            payload,
            raw: data.to_vec(),
            complete,
        })
    }
}

/// Acumulador de frames fragmentados em multiplas notificacoes BLE GATT.
#[derive(Default)]
pub struct FrameReassembler {
    buf: Vec<u8>,
    expected_total: Option<usize>,
}

impl FrameReassembler {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<AaFrame> {
        let mut out = Vec::new();
        if chunk.is_empty() {
            return out;
        }

        // Se chegou um novo header 0xAA enquanto havia um frame curto incompleto pendente,
        // entrega o pendente como parcial antes de iniciar o novo.
        // NUNCA corta frames longos (ex: 0x99 EQ 7-bandas de 98B com floats que podem conter 0xAA).
        let in_long_frame = self.buf.len() >= 2 && is_long_bytes_cmd(self.buf[1]);
        if !self.buf.is_empty() && !in_long_frame && chunk[0] == HEADER_AA {
            if let Some(prev) = self.flush_partial() {
                out.push(prev);
            }
        }

        self.buf.extend_from_slice(chunk);

        loop {
            if self.buf.len() < 3 {
                break;
            }
            if self.buf[0] != HEADER_AA {
                // Descarta lixo ate o proximo 0xAA
                if let Some(pos) = self.buf.iter().position(|&b| b == HEADER_AA) {
                    self.buf.drain(..pos);
                } else {
                    self.buf.clear();
                    self.expected_total = None;
                    break;
                }
                if self.buf.len() < 3 {
                    break;
                }
            }

            let cmd = self.buf[1];
            let (hdr_len, payload_len) = if is_long_bytes_cmd(cmd) {
                if self.buf.len() < 4 {
                    break;
                }
                (4usize, u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize)
            } else {
                (3usize, self.buf[2] as usize)
            };

            let total = hdr_len + payload_len;
            self.expected_total = Some(total);

            if self.buf.len() >= total {
                let frame_bytes: Vec<u8> = self.buf.drain(..total).collect();
                let payload = frame_bytes[hdr_len..].to_vec();
                out.push(AaFrame {
                    cmd,
                    payload,
                    raw: frame_bytes,
                    complete: true,
                });
                self.expected_total = None;

                // Ignora padding de zeros soltos ao fim da notificacao (ex: AA 42 04 00 08 02 02 [00])
                if !self.buf.is_empty() && self.buf.iter().all(|&b| b == 0) {
                    self.buf.clear();
                }
            } else {
                break;
            }
        }

        out
    }

    pub fn flush_partial(&mut self) -> Option<AaFrame> {
        if self.buf.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut self.buf);
        self.expected_total = None;
        AaFrame::decode_packet(&data)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryReading {
    pub percent: u8,
    pub charging: bool,
    pub raw_byte: u8,
}

impl BatteryReading {
    pub fn from_byte(b: u8) -> Self {
        let charging = (b & 0x80) != 0;
        let percent = (b & 0x7F).min(100);
        Self {
            percent,
            charging,
            raw_byte: b,
        }
    }
}

/// Informacoes consolidadas lidas via `AA 11 00` (multiplos pacotes `0x12`), `AA 41 00`, `AA 65 00`, `AA 17 00`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpeakerDevInfo {
    pub name: Option<String>,
    pub pid: Option<u16>,
    pub mid: Option<u8>,
    pub battery: Option<BatteryReading>,
    pub active_channel: Option<u8>,
    pub audio_source: Option<u8>,
    pub classic_mac: Option<String>,
    pub classic_mac_crc: Option<u16>,
    pub auracast_support_token: Option<u8>,
    pub firmware_version: Option<String>,
    pub feedback_tone: Option<bool>,
    pub role: Option<DeviceRole>,
}

impl SpeakerDevInfo {
    /// Aplica um pacote `RET_DEV_INFO (0x12)` ao estado acumulado.
    pub fn apply_dev_info_frame(&mut self, payload: &[u8]) {
        if payload.len() < 3 {
            return;
        }
        let _dev_idx = payload[0];
        let token = payload[1];
        let val = &payload[2..];

        match token {
            0xC1 => {
                // Nome: [len, utf8...]
                if !val.is_empty() {
                    let nlen = val[0] as usize;
                    let slice = if val.len() >= 1 + nlen {
                        &val[1..1 + nlen]
                    } else {
                        &val[1..]
                    };
                    self.name = Some(String::from_utf8_lossy(slice).trim().to_string());
                }
            }
            0x42 if val.len() >= 2 => {
                self.pid = Some(u16::from_be_bytes([val[0], val[1]]));
            }
            0x43 if !val.is_empty() => {
                self.mid = Some(val[0]);
            }
            0x44 if !val.is_empty() => {
                self.battery = Some(BatteryReading::from_byte(val[0]));
            }
            0x46 if !val.is_empty() => {
                self.active_channel = Some(val[0]);
            }
            0x47 if !val.is_empty() => {
                self.audio_source = Some(val[0]);
            }
            0x48 if val.len() >= 6 => {
                let mut m: u64 = 0;
                for &b in &val[..6] {
                    m = (m << 8) | (b as u64);
                }
                self.classic_mac = Some(format_mac(m));
            }
            0x4A if val.len() >= 2 => {
                self.classic_mac_crc = Some(u16::from_le_bytes([val[0], val[1]]));
            }
            0x4C if !val.is_empty() => {
                self.auracast_support_token = Some(val[0]);
            }
            _ => {}
        }
    }

    /// Formata o payload de `REP_VER (0x42)` conforme `ReqVerCommand.formatVersion` (ex: `[00,08,02,02]` -> `"0.8.2.2"`).
    pub fn apply_firmware_frame(&mut self, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        let ver = payload
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(".");
        self.firmware_version = Some(ver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_boombox3_frames() {
        let mut info = SpeakerDevInfo::default();
        let packets: &[&[u8]] = &[
            &[
                0xaa, 0x12, 0x1b, 0x00, 0xc1, 0x18, b'J', b'B', b'L', b' ', b'B', b'o', b'o',
                b'm', b'b', b'o', b'x', b' ', b'3', b' ', b'd', b'e', b' ', b'A', b'r', b't',
                b'h', b'u', b'r', b'.',
            ],
            &[0xaa, 0x12, 0x04, 0x00, 0x42, 0x20, 0x6d],
            &[0xaa, 0x12, 0x03, 0x00, 0x43, 0x01],
            &[0xaa, 0x12, 0x03, 0x00, 0x44, 0xe4],
            &[0xaa, 0x12, 0x08, 0x00, 0x48, 0xe8, 0x26, 0xcf, 0xd5, 0x38, 0x74],
            &[0xaa, 0x12, 0x04, 0x00, 0x4a, 0x23, 0xe4],
        ];
        for p in packets {
            let f = AaFrame::decode_packet(p).unwrap();
            assert!(f.complete);
            info.apply_dev_info_frame(&f.payload);
        }

        let fw = AaFrame::decode_packet(&[0xaa, 0x42, 0x04, 0x00, 0x08, 0x02, 0x02, 0x00]).unwrap();
        info.apply_firmware_frame(&fw.payload);

        assert_eq!(info.name.as_deref(), Some("JBL Boombox 3 de Arthur."));
        assert_eq!(info.pid, Some(0x206D));
        assert_eq!(info.mid, Some(0x01));
        assert_eq!(
            info.battery,
            Some(BatteryReading {
                percent: 100,
                charging: true,
                raw_byte: 0xE4
            })
        );
        assert_eq!(info.classic_mac.as_deref(), Some("E8:26:CF:D5:38:74"));
        assert_eq!(info.classic_mac_crc, Some(0xE423));
        assert_eq!(info.firmware_version.as_deref(), Some("0.8.2.2"));
    }
}
