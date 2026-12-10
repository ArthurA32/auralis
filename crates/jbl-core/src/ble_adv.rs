//! Parser de anuncios BLE proprietarios da Harman:
//! - Manufacturer Specific Data `0x0057` (Format 2 e Format 4 — Vimicro `0xAA`)
//! - Service Data `0xFDDF` (Format 6 — Protocolo 4 geracao 2025/2026+)
//! Portado fielmente de `com.harman.sdk.impl.scan.SpeakerBleBroadCastParser`.

use crate::catalog::{lookup_product, WireProtocol};
use serde::{Deserialize, Serialize};

pub const HARMAN_COMPANY_ID: u16 = 0x0057;
pub const HARMAN_SERVICE_DATA_P4: u16 = 0xFDDF;
/// AD Type 0x16 = Service Data - 16-bit UUID (Bluetooth Core Spec CSS).
pub const BLE_AD_TYPE_SERVICE_DATA_16: u8 = 0x16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceRole {
    /// Fora de PartyBoost / Auracast (`00`)
    Normal,
    /// Transmissor principal de PartyBoost ou Auracast (`01`)
    Master,
    /// Receptor / escrava de PartyBoost ou Auracast (`10`)
    Slave,
    /// Desconhecido / standby (`11`)
    Unknown,
}

impl DeviceRole {
    pub fn from_2bits(bits: u8) -> Self {
        match bits & 0x03 {
            0 => Self::Normal,
            1 => Self::Master,
            2 => Self::Slave,
            _ => Self::Unknown,
        }
    }

    pub fn from_byte(val: u8) -> Self {
        match val {
            0 => Self::Normal,
            1 => Self::Master,
            2 => Self::Slave,
            _ => Self::Unknown,
        }
    }

    /// Converte o `PartyRole` do Protocolo 4 (`CommandProcessor.java:962-978`),
    /// onde 1 = Slave e 2 = Master (invertido em relacao ao `0xAA`!).
    pub fn from_p4_party_role(val: u8) -> Self {
        match val {
            1 => Self::Slave,
            2 => Self::Master,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioChannel {
    Party,
    StereoLeft,
    StereoRight,
    Unknown,
}

impl AudioChannel {
    pub fn from_2bits(bits: u8) -> Self {
        match bits & 0x03 {
            1 => Self::Party,
            2 => Self::StereoLeft,
            3 => Self::StereoRight,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarmanAdvData {
    pub pid: u16,
    pub mid: u8,
    /// Bit 7 == 0 significa conectavel segundo a especificacao Harman (`BleDiscoveryImpl`).
    pub harman_connectable: bool,
    pub channel: AudioChannel,
    /// Nivel aproximado de bateria em 3 bits (0..7) do anuncio BLE.
    pub battery_coarse_3bit: u8,
    /// Percentual exato de bateria (0..100%) quando anunciado diretamente no Format 6 (`0xFDDF` bit 10).
    #[serde(default)]
    pub exact_battery_percent: Option<u8>,
    /// Estado de carregamento quando anunciado diretamente no Format 6 (`0xFDDF` bit 10, bit 7 do byte).
    #[serde(default)]
    pub exact_charging: Option<bool>,
    pub role: DeviceRole,
    /// CRC16 do nome Bluetooth do host conectado em A2DP (`0000` se desconectado).
    pub host_name_crc: u16,
    /// CRC16 do endereco MAC Classic da propria caixa.
    pub classic_mac_crc: Option<u16>,
    /// Flags extras do Format 4 / Format 6 (Auracast / Party).
    pub adv_auracast_supported: bool,
    pub adv_auracast_active: bool,
    pub allow_party: bool,
    pub streaming: bool,
    pub stereo_group_id: Option<u8>,
    /// `true` quando decodificado via Service Data `0xFDDF` (Format 6 / Protocolo 4).
    #[serde(default)]
    pub is_format6_fddf: bool,
    pub raw_hex: String,
}

/// Decodifica o payload de Manufacturer Specific Data da Harman (`0x0057`, Format 2 e Format 4).
pub fn parse_harman_mfg_0057(data: &[u8]) -> Option<HarmanAdvData> {
    if data.len() < 6 {
        return None;
    }

    let pid = u16::from_le_bytes([data[0], data[1]]);
    // Rejeita beacons auxiliares nao-produto (ex.: extended adv de Auracast da Xtreme 4 com PID 0x0000)
    // e dispositivos 0x0057 fora do catalogo oficial JBL Portable (igual DeviceUtils.isSupportedPid no APK).
    if pid == 0 || lookup_product(pid).is_none() {
        return None;
    }
    let mid = data[2];
    let flags = data[3];

    let harman_connectable = ((flags >> 7) & 0x01) == 0;
    let channel = AudioChannel::from_2bits((flags >> 5) & 0x03);
    let battery_coarse_3bit = (flags >> 2) & 0x07;
    let role = DeviceRole::from_2bits(flags & 0x03);

    let host_name_crc = u16::from_le_bytes([data[4], data[5]]);
    let classic_mac_crc = if data.len() >= 8 {
        Some(u16::from_le_bytes([data[6], data[7]]))
    } else {
        None
    };

    let (adv_auracast_supported, adv_auracast_active, allow_party, streaming) = if data.len() >= 9 {
        let f2 = data[8];
        // SpeakerBleBroadCastParser.parseAdvPacketFormat4:
        // substring(7,8) = bit 0 -> KEY_SUPPORT_AURACAST
        // substring(6,7) = bit 1 -> KEY_AURACAST_STATUS
        // substring(3,4) = bit 4 -> KEY_ALLOW_PARTY_STATUS (1 => disallow, 0 => allow)
        // substring(1,2) = bit 6 -> KEY_STREAMING_STATUS
        let ac_sup = (f2 & 0x01) != 0;
        let ac_act = ((f2 >> 1) & 0x01) != 0;
        let allow_p = ((f2 >> 4) & 0x01) == 0;
        let stream = ((f2 >> 6) & 0x01) != 0;
        (ac_sup, ac_act, allow_p, stream)
    } else {
        (false, false, true, false)
    };

    let stereo_group_id = if data.len() >= 10 {
        Some(data[9])
    } else {
        None
    };

    let raw_hex = data.iter().map(|b| format!("{:02x}", b)).collect::<String>();

    Some(HarmanAdvData {
        pid,
        mid,
        harman_connectable,
        channel,
        battery_coarse_3bit,
        exact_battery_percent: None,
        exact_charging: None,
        role,
        host_name_crc,
        classic_mac_crc,
        adv_auracast_supported,
        adv_auracast_active,
        allow_party,
        streaming,
        stereo_group_id,
        is_format6_fddf: false,
        raw_hex,
    })
}

/// Decodifica o payload de Service Data `0xFDDF` (Format 6 — Protocolo 4 geracao 2025/2026+)
/// sem os 2 bytes iniciais do UUID `DF FD`.
/// Portado exatamente de `SpeakerBleBroadCastParser.parseAdvPacketFormat6`.
pub fn parse_harman_service_data_fddf(data: &[u8]) -> Option<HarmanAdvData> {
    if data.len() < 4 {
        return None;
    }

    let pid = u16::from_le_bytes([data[0], data[1]]);
    // Restrito a modelos Protocolo 4 conhecidos no catalogo (evita falso positivo em pacotes 0xFDDF legados/Pro)
    let is_p4 = lookup_product(pid)
        .map(|s| s.wire_protocol == WireProtocol::Protocol4)
        .unwrap_or(false);
    if !is_p4 {
        return None;
    }

    let bitmask = u16::from_le_bytes([data[2], data[3]]);
    let mut pos = 4usize;

    let mut mid: u8 = 0;
    let mut host_name_crc: u16 = 0;
    let mut classic_mac_crc: Option<u16> = None;
    let mut exact_battery_percent: Option<u8> = None;
    let mut exact_charging: Option<bool> = None;
    let mut battery_coarse_3bit: u8 = 0;
    let mut harman_connectable = true;
    let mut adv_auracast_supported = true;
    let mut adv_auracast_active = false;
    let mut allow_party = true;
    let mut role = DeviceRole::Normal;
    let mut channel = AudioChannel::Party;
    let mut stereo_group_id: Option<u8> = None;

    // Bit 15: MID (1 byte)
    if ((bitmask >> 15) & 1) == 1 {
        if pos >= data.len() {
            return None;
        }
        mid = data[pos];
        pos += 1;
    }

    // Bit 14: Host Name CRC16 (2 bytes LE)
    if ((bitmask >> 14) & 1) == 1 {
        if pos + 2 > data.len() {
            return None;
        }
        host_name_crc = u16::from_le_bytes([data[pos], data[pos + 1]]);
        pos += 2;
    }

    // Bit 13: reservado (2 bytes)
    if ((bitmask >> 13) & 1) == 1 {
        if pos + 2 > data.len() {
            return None;
        }
        pos += 2;
    }

    // Bit 12: Classic MAC CRC16 (2 bytes LE)
    if ((bitmask >> 12) & 1) == 1 {
        if pos + 2 > data.len() {
            return None;
        }
        classic_mac_crc = Some(u16::from_le_bytes([data[pos], data[pos + 1]]));
        pos += 2;
    }

    // Bit 11: Classic MAC / reservado (6 bytes)
    if ((bitmask >> 11) & 1) == 1 {
        if pos + 6 > data.len() {
            return None;
        }
        pos += 6;
    }

    // Bit 10: Bateria exata (1 byte: bit 7 = charging, bits 0..6 = 0..100%)
    if ((bitmask >> 10) & 1) == 1 {
        if pos >= data.len() {
            return None;
        }
        let raw_bat = data[pos];
        let (pct, chg) = if raw_bat >= 128 {
            ((raw_bat - 128).min(100), true)
        } else if pid == 0x2169 && raw_bat == 127 {
            // Regra especifica da JBL Xtreme 5 em CommandProcessor.java:1049-1058
            (0, true)
        } else {
            (raw_bat.min(100), false)
        };
        exact_battery_percent = Some(pct);
        exact_charging = Some(chg);
        battery_coarse_3bit = ((pct as u16 * 7 + 50) / 100).min(7) as u8;
        pos += 1;
    }

    // Bit 9: Connectable flags (2 bytes LE)
    if ((bitmask >> 9) & 1) == 1 {
        if pos + 2 > data.len() {
            return None;
        }
        let flags = u16::from_le_bytes([data[pos], data[pos + 1]]);
        let bit15 = ((flags >> 15) & 1) == 1;
        let bit14 = ((flags >> 14) & 1) == 1;
        // SpeakerBleBroadCastParser.java:530-546:
        // Go 5 (`0x2168`): bit15=1 => connectable ("0"), bit15=0 => not connectable ("1").
        // Outros P4: default connectable ("0"). Em todos, bit14=1 forca not connectable ("1").
        harman_connectable = if pid == 0x2168 { bit15 } else { true };
        if bit14 {
            harman_connectable = false;
        }
        pos += 2;
    }

    // Bit 8: Suporte Auracast / LLS (1 byte, bit 7)
    if ((bitmask >> 8) & 1) == 1 {
        if pos >= data.len() {
            return None;
        }
        adv_auracast_supported = ((data[pos] >> 7) & 1) == 1;
        pos += 1;
    }

    // Bit 7: Status word de Auracast / Role / Canal (2 bytes LE)
    if ((bitmask >> 7) & 1) == 1 {
        if pos + 2 > data.len() {
            return None;
        }
        let st = u16::from_le_bytes([data[pos], data[pos + 1]]);
        let ac_bit = ((st >> 15) & 1) == 1; // substring(0,1)
        let mode_bits = ((st >> 13) & 0x03) as u8; // substring(1,3)
        let role_bits = ((st >> 9) & 0x03) as u8; // substring(5,7)
        let chan_bits = ((st >> 7) & 0x03) as u8; // substring(7,9)
        let allow_bit = ((st >> 6) & 1) == 1; // substring(9,10)

        // allow_bit == 1 => KEY_ALLOW_PARTY_STATUS="0" (allow=true)
        allow_party = allow_bit;

        // Canal: se mode_bits == 0 ou 1 => Party; senao chan_bits 2=>StereoRight, 1=>StereoLeft, outro=>Party
        channel = if mode_bits == 0 || mode_bits == 1 {
            AudioChannel::Party
        } else {
            match chan_bits {
                2 => AudioChannel::StereoRight,
                1 => AudioChannel::StereoLeft,
                _ => AudioChannel::Party,
            }
        };

        // Role e Auracast active:
        // Se mode_bits == 2 ("10") => Normal + auracast_active=false;
        // Senao: role_bits 2 ("10") => Master, 1 ("01") => Slave, outro => Normal; auracast_active = ac_bit
        if mode_bits == 2 {
            role = DeviceRole::Normal;
            adv_auracast_active = false;
        } else {
            role = match role_bits {
                2 => DeviceRole::Master,
                1 => DeviceRole::Slave,
                _ => DeviceRole::Normal,
            };
            adv_auracast_active = ac_bit;
        }
    }

    // Bit 6: Stereo group ID (ultimo byte)
    if ((bitmask >> 6) & 1) == 1 {
        stereo_group_id = data.last().copied();
    }

    let raw_hex = data.iter().map(|b| format!("{:02x}", b)).collect::<String>();

    Some(HarmanAdvData {
        pid,
        mid,
        harman_connectable,
        channel,
        battery_coarse_3bit,
        exact_battery_percent,
        exact_charging,
        role,
        host_name_crc,
        classic_mac_crc,
        adv_auracast_supported,
        adv_auracast_active,
        allow_party,
        streaming: false,
        stereo_group_id,
        is_format6_fddf: true,
        raw_hex,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_boombox3_idle_and_master() {
        // Captura real da Boombox 3 em PartyBoost MASTER
        let raw = [0x6d, 0x20, 0x01, 0x3d, 0x92, 0xbc, 0x23, 0xe4];
        let p = parse_harman_mfg_0057(&raw).unwrap();
        assert_eq!(p.pid, 0x206D);
        assert_eq!(p.mid, 0x01);
        assert!(p.harman_connectable);
        assert_eq!(p.role, DeviceRole::Master);
        assert_eq!(p.host_name_crc, 0xBC92);
        assert_eq!(p.classic_mac_crc, Some(0xE423));
        assert!(!p.is_format6_fddf);
        assert_eq!(p.exact_battery_percent, None);

        // Captura real da Boombox 3 fora de PartyBoost (NORMAL)
        let raw_idle = [0x6d, 0x20, 0x01, 0x3c, 0x92, 0xbc, 0x23, 0xe4];
        let p2 = parse_harman_mfg_0057(&raw_idle).unwrap();
        assert_eq!(p2.role, DeviceRole::Normal);
    }

    #[test]
    fn parses_live_xtreme4_slave() {
        // Captura real da Xtreme 4 em PartyBoost SLAVE
        let raw = [0xdc, 0x20, 0x01, 0xb6, 0x00, 0x00, 0xd2, 0x4d, 0x09, 0x00];
        let p = parse_harman_mfg_0057(&raw).unwrap();
        assert_eq!(p.pid, 0x20DC);
        assert_eq!(p.mid, 0x01);
        assert!(!p.harman_connectable);
        assert_eq!(p.role, DeviceRole::Slave);
        assert_eq!(p.battery_coarse_3bit, 5);
        assert_eq!(p.classic_mac_crc, Some(0x4DD2));
        assert!(p.adv_auracast_supported);
        assert!(!p.adv_auracast_active);
    }

    #[test]
    fn parses_protocol4_format6_fddf_boombox4_full_packet() {
        // Boombox 4 (0x214E) com bits 15(MID), 14(hostCRC), 12(macCRC), 10(bat), 9(conn), 8(acSup), 7(status), 6(groupId)
        let bitmask: u16 =
            (1 << 15) | (1 << 14) | (1 << 12) | (1 << 10) | (1 << 9) | (1 << 8) | (1 << 7) | (1 << 6);
        let mut pkt = Vec::new();
        pkt.extend_from_slice(&0x214Eu16.to_le_bytes());
        pkt.extend_from_slice(&bitmask.to_le_bytes());
        pkt.push(0x03); // MID Blue
        pkt.extend_from_slice(&0x1234u16.to_le_bytes()); // host_name_crc
        pkt.extend_from_slice(&0xABCDu16.to_le_bytes()); // classic_mac_crc
        pkt.push(0x80 | 82); // 82% carregando
        pkt.extend_from_slice(&0x0000u16.to_le_bytes()); // bit14=0 => connectable
        pkt.push(0x80); // bit7=1 => auracast supported
        // Status word: bit15=1 (AC active), mode_bits=0, role_bits=2 (Master), chan_bits=0, allow_bit=1
        let st: u16 = (1 << 15) | (2 << 9) | (1 << 6);
        pkt.extend_from_slice(&st.to_le_bytes());
        pkt.push(0x05); // stereo_group_id

        let p = parse_harman_service_data_fddf(&pkt).expect("Format 6 valido");
        assert_eq!(p.pid, 0x214E);
        assert_eq!(p.mid, 0x03);
        assert_eq!(p.host_name_crc, 0x1234);
        assert_eq!(p.classic_mac_crc, Some(0xABCD));
        assert_eq!(p.exact_battery_percent, Some(82));
        assert_eq!(p.exact_charging, Some(true));
        assert!(p.harman_connectable);
        assert!(p.adv_auracast_supported);
        assert!(p.adv_auracast_active);
        assert_eq!(p.role, DeviceRole::Master);
        assert!(p.allow_party);
        assert_eq!(p.stereo_group_id, Some(0x05));
        assert!(p.is_format6_fddf);
    }

    #[test]
    fn parses_protocol4_format6_go5_connectable_and_xtreme5_battery_edge() {
        // Go 5 (0x2168): bit 9 com bit15=0 => not connectable; bit15=1 & bit14=0 => connectable
        let bm: u16 = (1 << 15) | (1 << 9);
        let mut pkt = Vec::new();
        pkt.extend_from_slice(&0x2168u16.to_le_bytes());
        pkt.extend_from_slice(&bm.to_le_bytes());
        pkt.push(0x00);
        pkt.extend_from_slice(&0x0000u16.to_le_bytes());
        let p = parse_harman_service_data_fddf(&pkt).unwrap();
        assert!(!p.harman_connectable);

        let mut pkt2 = Vec::new();
        pkt2.extend_from_slice(&0x2168u16.to_le_bytes());
        pkt2.extend_from_slice(&bm.to_le_bytes());
        pkt2.push(0x00);
        pkt2.extend_from_slice(&0x8000u16.to_le_bytes());
        let p2 = parse_harman_service_data_fddf(&pkt2).unwrap();
        assert!(p2.harman_connectable);

        // Xtreme 5 (0x2169): raw_bat == 127 => 0% charging
        let bm_bat: u16 = 1 << 10;
        let mut pkt3 = Vec::new();
        pkt3.extend_from_slice(&0x2169u16.to_le_bytes());
        pkt3.extend_from_slice(&bm_bat.to_le_bytes());
        pkt3.push(127);
        let p3 = parse_harman_service_data_fddf(&pkt3).unwrap();
        assert_eq!(p3.exact_battery_percent, Some(0));
        assert_eq!(p3.exact_charging, Some(true));

        // Nao-P4 (Boombox 3 0x206D) deve ser rejeitado em parse_harman_service_data_fddf
        let mut pkt_bb3 = Vec::new();
        pkt_bb3.extend_from_slice(&0x206Du16.to_le_bytes());
        pkt_bb3.extend_from_slice(&0x0000u16.to_le_bytes());
        assert!(parse_harman_service_data_fddf(&pkt_bb3).is_none());
    }

    #[test]
    fn rejects_auxiliary_pid_0000_and_unknown_0057_beacons() {
        // Beacon auxiliar real da Xtreme 4 em Auracast (PID 0x0000, MAC Classic 20:18:5B:7B:C9:F9)
        let aux_zero = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert!(parse_harman_mfg_0057(&aux_zero).is_none());

        // Qualquer outro dispositivo 0x0057 fora do catalogo JBL Portable (ex.: soundbar/TV/fone)
        let unknown_pid = [0x99, 0x99, 0x01, 0x3c, 0x00, 0x00, 0x11, 0x22];
        assert!(parse_harman_mfg_0057(&unknown_pid).is_none());
    }
}
