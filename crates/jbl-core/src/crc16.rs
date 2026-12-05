//! CRC-16/IBM (ARC, polinomio refletido 0xA001, init 0x0000) usado pela Harman/JBL
//! para correlacionar o MAC Classic (e nome do host A2DP) nos pacotes BLE 0x0057.

/// Calcula o CRC-16/IBM identico a `com.harman.sdk.utils.CRC16.getCrc(byte[])`.
pub fn crc16_ibm(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x0000;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            if (crc & 0x0001) != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Calcula o CRC-16/IBM de um endereco MAC de 6 bytes (`u64` big-endian nos 48 bits inferiores).
pub fn crc16_mac_u64(mac: u64) -> u16 {
    let bytes = [
        ((mac >> 40) & 0xFF) as u8,
        ((mac >> 32) & 0xFF) as u8,
        ((mac >> 24) & 0xFF) as u8,
        ((mac >> 16) & 0xFF) as u8,
        ((mac >> 8) & 0xFF) as u8,
        (mac & 0xFF) as u8,
    ];
    crc16_ibm(&bytes)
}

/// Calcula o CRC-16/IBM de uma string MAC no formato `"AA:BB:CC:DD:EE:FF"`.
pub fn parse_mac_str(mac: &str) -> Option<u64> {
    let mut val: u64 = 0;
    let parts: Vec<&str> = mac.split(':').collect();
    if parts.len() != 6 {
        return None;
    }
    for part in parts {
        let byte = u8::from_str_radix(part, 16).ok()?;
        val = (val << 8) | (byte as u64);
    }
    Some(val)
}

/// Formata um MAC `u64` como `"AA:BB:CC:DD:EE:FF"`.
pub fn format_mac(mac: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (mac >> 40) & 0xFF,
        (mac >> 32) & 0xFF,
        (mac >> 24) & 0xFF,
        (mac >> 16) & 0xFF,
        (mac >> 8) & 0xFF,
        mac & 0xFF,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_live_hardware_crcs() {
        // Validados empiricamente contra capturas BLE reais das caixas fisicas
        let bb3 = parse_mac_str("E8:26:CF:D5:38:74").unwrap();
        let xt4 = parse_mac_str("20:18:5B:7B:C9:F9").unwrap();
        assert_eq!(crc16_mac_u64(bb3), 0xE423);
        assert_eq!(crc16_mac_u64(xt4), 0x4DD2);
    }
}
