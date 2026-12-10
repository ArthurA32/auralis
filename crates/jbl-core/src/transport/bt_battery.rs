//! Leitor ultraleve em Rust puro (Win32 CfgMgr32) da bateria de TODOS os periféricos
//! Bluetooth **realmente conectados** no Windows (fones de ouvido, caixas HFP, headsets, mouses/teclados BLE)
//! via propriedades nativas `DEVPKEY_Bluetooth_Battery` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2`)
//! e `DEVPKEY_Device_IsConnected` (`{83DA6326-97A6-4088-9453-A1923F573B29} 15`).
//! Zero PowerShell, < 2 ms de CPU, consumo de memória desprezível.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_DevNode_Status, CM_Get_Device_ID_ListW,
    CM_Get_Device_ID_List_SizeW, CM_Locate_DevNodeW, CM_DEVNODE_STATUS_FLAGS,
    CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CM_PROB, CR_SUCCESS, DN_STARTED,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROPTYPE,
    DEVPROP_TYPE_BOOLEAN, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
};

/// Propriedade oficial do Windows para nível de bateria Bluetooth (HFP Hands-Free + BLE BAS).
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

/// Propriedade oficial do Windows (`DEVPKEY_Device_IsConnected`) que distingue dispositivos
/// Bluetooth realmente conectados agora vs. valores de bateria antigos em cache no registro.
const DEVPKEY_DEVICE_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29),
    pid: 15,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtPeripheralBattery {
    pub id: String,
    pub name: String,
    pub mac: Option<String>,
    pub percent: u8,
    pub transport: String,
}

fn clean_device_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free AG",
        " Hands-Free",
        " Avrcp Transport",
        " Stereo",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_string();
        }
    }
    if s.is_empty() {
        raw.trim().to_string()
    } else {
        s
    }
}

/// Extrai MAC de 12 hex do InstanceId PnP (ex: `...&5C5E0A31E3DC_C00000000` ou `BTHENUM\DEV_20185B7BC9F9\...`).
fn extract_mac_from_instance_id(instance_id: &str) -> Option<String> {
    // Tenta primeiro no ultimo segmento (padrao HFP AG e BLE) e tambem no segmento do meio (`DEV_<MAC>`)
    for part in instance_id.rsplit('\\') {
        for seg in part.split(['&', '_']) {
            if seg.len() == 12 && seg.chars().all(|c| c.is_ascii_hexdigit()) {
                let up = seg.to_ascii_uppercase();
                if up != "000000000000" {
                    return Some(format!(
                        "{}:{}:{}:{}:{}:{}",
                        &up[0..2],
                        &up[2..4],
                        &up[4..6],
                        &up[6..8],
                        &up[8..10],
                        &up[10..12]
                    ));
                }
            }
        }
    }
    None
}

/// Regra estrita anti-cache: só considera conectado quando há evidência positiva de conexão ativa.
/// Se o próprio nó de bateria reporta `IsConnected = false`, sempre descarta (mesmo com bateria em cache).
fn is_peripheral_actively_connected(
    node_connected: Option<bool>,
    parent_mac_connected: Option<bool>,
) -> bool {
    match node_connected {
        Some(false) => false,
        Some(true) => parent_mac_connected != Some(false),
        None => parent_mac_connected == Some(true),
    }
}

unsafe fn read_devnode_string_prop(devinst: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut prop_type = DEVPROPTYPE(0);
    let mut buf_size: u32 = 0;
    let _ = CM_Get_DevNode_PropertyW(devinst, key, &mut prop_type, None, &mut buf_size, 0);
    if buf_size < 2 || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }
    let mut buf = vec![0u8; buf_size as usize];
    let cr = CM_Get_DevNode_PropertyW(
        devinst,
        key,
        &mut prop_type,
        Some(buf.as_mut_ptr()),
        &mut buf_size,
        0,
    );
    if cr != CR_SUCCESS {
        return None;
    }
    let u16s: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&w| w != 0)
        .collect();
    let s = String::from_utf16_lossy(&u16s).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

unsafe fn read_devnode_battery_byte(devinst: u32) -> Option<u8> {
    let mut prop_type = DEVPROPTYPE(0);
    let mut val: u8 = 0;
    let mut buf_size: u32 = 1;
    let cr = CM_Get_DevNode_PropertyW(
        devinst,
        &DEVPKEY_BLUETOOTH_BATTERY,
        &mut prop_type,
        Some(&mut val as *mut u8),
        &mut buf_size,
        0,
    );
    if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_BYTE && val <= 100 {
        Some(val)
    } else {
        None
    }
}

unsafe fn read_devnode_bool_prop(devinst: u32, key: &DEVPROPKEY) -> Option<bool> {
    let mut prop_type = DEVPROPTYPE(0);
    let mut val: u8 = 0;
    let mut buf_size: u32 = 1;
    let cr = CM_Get_DevNode_PropertyW(
        devinst,
        key,
        &mut prop_type,
        Some(&mut val as *mut u8),
        &mut buf_size,
        0,
    );
    if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_BOOLEAN {
        Some(val != 0)
    } else {
        None
    }
}

struct RawBtNode {
    id: String,
    upper: String,
    devinst: u32,
    mac: Option<String>,
    is_connected: Option<bool>,
}

/// Lista todos os periféricos Bluetooth **atualmente conectados** no Windows que reportam bateria real.
/// Ignora dispositivos desconectados cujo valor de bateria antigo permanece em cache no Windows.
pub fn list_windows_bt_batteries() -> Vec<BtPeripheralBattery> {
    let mut out_map: HashMap<String, BtPeripheralBattery> = HashMap::new();

    unsafe {
        let mut list_len: u32 = 0;
        if CM_Get_Device_ID_List_SizeW(&mut list_len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT)
            != CR_SUCCESS
            || list_len == 0
        {
            return Vec::new();
        }

        let mut wide_buf = vec![0u16; list_len as usize];
        if CM_Get_Device_ID_ListW(
            PCWSTR::null(),
            &mut wide_buf,
            CM_GETIDLIST_FILTER_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }

        let mut nodes: Vec<RawBtNode> = Vec::new();
        let mut root_mac_connected: HashMap<String, bool> = HashMap::new();

        // Passada 1: coleta todos os nós Bluetooth ativos e mapeia estado conectado dos nós raiz (`DEV_<MAC>`)
        let mut start = 0usize;
        while start < wide_buf.len() {
            let end = match wide_buf[start..].iter().position(|&w| w == 0) {
                Some(0) | None => break,
                Some(rel) => start + rel,
            };
            let slice = &wide_buf[start..end];
            start = end + 1;

            let id = String::from_utf16_lossy(slice);
            let upper = id.to_ascii_uppercase();
            if !(upper.starts_with("BTHENUM\\") || upper.starts_with("BTHLE")) {
                continue;
            }

            let mut id_nul: Vec<u16> = slice.to_vec();
            id_nul.push(0);

            let mut devinst: u32 = 0;
            if CM_Locate_DevNodeW(
                &mut devinst,
                PCWSTR::from_raw(id_nul.as_ptr()),
                CM_LOCATE_DEVNODE_NORMAL,
            ) != CR_SUCCESS
            {
                continue;
            }

            let mut status = CM_DEVNODE_STATUS_FLAGS(0);
            let mut problem = CM_PROB(0);
            if CM_Get_DevNode_Status(&mut status, &mut problem, devinst, 0) != CR_SUCCESS {
                continue;
            }
            if (status & DN_STARTED) == CM_DEVNODE_STATUS_FLAGS(0) || problem.0 != 0 {
                continue;
            }

            let mac = extract_mac_from_instance_id(&id);
            let is_connected = read_devnode_bool_prop(devinst, &DEVPKEY_DEVICE_IS_CONNECTED);

            // Nós raiz (`BTHENUM\DEV_<MAC>` ou `BTHLE\DEV_<MAC>`) representam o link físico real
            if upper.starts_with("BTHENUM\\DEV_") || upper.starts_with("BTHLE\\DEV_") {
                if let (Some(ref m), Some(conn)) = (&mac, is_connected) {
                    root_mac_connected
                        .entry(m.clone())
                        .and_modify(|prev| *prev = *prev || conn)
                        .or_insert(conn);
                }
            }

            nodes.push(RawBtNode {
                id,
                upper,
                devinst,
                mac,
                is_connected,
            });
        }

        // Passada 2: lê bateria somente de nós comprovadamente conectados agora
        for n in nodes {
            let Some(percent) = read_devnode_battery_byte(n.devinst) else {
                continue;
            };

            let parent_conn = n
                .mac
                .as_ref()
                .and_then(|m| root_mac_connected.get(m).copied());

            if !is_peripheral_actively_connected(n.is_connected, parent_conn) {
                continue;
            }

            let raw_name = read_devnode_string_prop(n.devinst, &DEVPKEY_Device_FriendlyName)
                .or_else(|| read_devnode_string_prop(n.devinst, &DEVPKEY_Device_DeviceDesc))
                .unwrap_or_else(|| "Dispositivo Bluetooth".to_string());
            let name = clean_device_name(&raw_name);
            let transport = if n.upper.starts_with("BTHLE") {
                "Bluetooth LE".to_string()
            } else {
                "Bluetooth".to_string()
            };

            let dedup_key = n
                .mac
                .clone()
                .unwrap_or_else(|| name.to_ascii_lowercase());

            out_map.entry(dedup_key).or_insert(BtPeripheralBattery {
                id: n.id,
                name,
                mac: n.mac,
                percent,
                transport,
            });
        }
    }

    let mut list: Vec<BtPeripheralBattery> = out_map.into_values().collect();
    list.sort_by(|a, b| a.percent.cmp(&b.percent).then(a.name.cmp(&b.name)));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_hfp_suffix_and_extracts_mac() {
        assert_eq!(
            clean_device_name("Buds Core de Arthur Hands-Free AG"),
            "Buds Core de Arthur"
        );
        assert_eq!(
            extract_mac_from_instance_id(
                r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&00010075_PID&A013\9&3513A005&0&5C5E0A31E3DC_C00000000"
            ).as_deref(),
            Some("5C:5E:0A:31:E3:DC")
        );
        assert_eq!(
            extract_mac_from_instance_id(
                r"BTHENUM\DEV_20185B7BC9F9\9&3513A005&0&BLUETOOTHDEVICE_20185B7BC9F9"
            ).as_deref(),
            Some("20:18:5B:7B:C9:F9")
        );
    }

    #[test]
    fn rejects_disconnected_cached_battery_peripherals() {
        // Caso real do Buds Core desconectado com 20% em cache no Windows
        assert!(!is_peripheral_actively_connected(Some(false), Some(true)));
        assert!(!is_peripheral_actively_connected(Some(false), None));
        assert!(!is_peripheral_actively_connected(None, Some(false)));
        assert!(!is_peripheral_actively_connected(None, None));
        assert!(!is_peripheral_actively_connected(Some(true), Some(false)));
        // Casos realmente conectados
        assert!(is_peripheral_actively_connected(Some(true), Some(true)));
        assert!(is_peripheral_actively_connected(Some(true), None));
        assert!(is_peripheral_actively_connected(None, Some(true)));
    }
}
