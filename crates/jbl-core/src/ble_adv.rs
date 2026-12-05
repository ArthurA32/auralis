//! Parser de anuncios BLE proprietarios da Harman (Company ID `0x0057` e Service Data `0xFDDF`).
//! Portado fielmente de `com.harman.sdk.impl.scan.SpeakerBleBroadCastParser`.

use serde::{Deserialize, Serialize};

pub const HARMAN_COMPANY_ID: u16 = 0x0057;
pub const HARMAN_SERVICE_DATA_P4: u16 = 0xFDDF;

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
    pub role: DeviceRole,
    /// CRC16 do nome Bluetooth do host conectado em A2DP (`0000` se desconectado).
    pub host_name_crc: u16,
    /// CRC16 do endereco MAC Classic da propria caixa.
    pub classic_mac_crc: Option<u16>,
    /// Flags extras do Format 4 (byte 8, presente em Xtreme 4 / Flip 7 / etc.).
    pub adv_auracast_supported: bool,
    pub adv_auracast_active: bool,
    pub allow_party: bool,
    pub streaming: bool,
    pub stereo_group_id: Option<u8>,
    pub raw_hex: String,
}

/// Decodifica o payload de Manufacturer Specific Data da Harman (`0x0057`, Format 2 e Format 4).
pub fn parse_harman_mfg_0057(data: &[u8]) -> Option<HarmanAdvData> {
    if data.len() < 6 {
        return None;
    }

    let pid = u16::from_le_bytes([data[0], data[1]]);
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
        role,
        host_name_crc,
        classic_mac_crc,
        adv_auracast_supported,
        adv_auracast_active,
        allow_party,
        streaming,
        stereo_group_id,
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
}
