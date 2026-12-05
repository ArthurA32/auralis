//! Leitor ultraleve em Rust puro (Win32 CfgMgr32) da bateria de TODOS os periféricos
//! Bluetooth conectados no Windows (fones de ouvido, caixas HFP, headsets, mouses/teclados BLE)
//! via propriedade nativa `DEVPKEY_Bluetooth_Battery` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2`).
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
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
};

/// Propriedade oficial do Windows para nível de bateria Bluetooth (HFP Hands-Free + BLE BAS).
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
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

/// Extrai MAC de 12 hex do InstanceId PnP (ex: `...&5C5E0A31E3DC_C00000000` -> `5C:5E:0A:31:E3:DC`).
fn extract_mac_from_instance_id(instance_id: &str) -> Option<String> {
    let tail = instance_id.rsplit('\\').next()?;
    for seg in tail.split(['&', '_']) {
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
    None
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

/// Lista todos os periféricos Bluetooth atualmente ativos no Windows que reportam bateria real.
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

        // Multi-SZ UTF-16: strings terminadas por 0, lista encerrada por 0 duplo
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

            let Some(percent) = read_devnode_battery_byte(devinst) else {
                continue;
            };

            let raw_name = read_devnode_string_prop(devinst, &DEVPKEY_Device_FriendlyName)
                .or_else(|| read_devnode_string_prop(devinst, &DEVPKEY_Device_DeviceDesc))
                .unwrap_or_else(|| "Dispositivo Bluetooth".to_string());
            let name = clean_device_name(&raw_name);
            let mac = extract_mac_from_instance_id(&id);
            let transport = if upper.starts_with("BTHLE") {
                "Bluetooth LE".to_string()
            } else {
                "Bluetooth".to_string()
            };

            let dedup_key = mac
                .clone()
                .unwrap_or_else(|| name.to_ascii_lowercase());

            out_map.entry(dedup_key).or_insert(BtPeripheralBattery {
                id,
                name,
                mac,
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
    }
}
