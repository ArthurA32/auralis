//! Som nativo discreto de alerta (`MessageBeep`) + inicialização automática do Windows
//! (`HKCU\...\Run\Auralis --minimized`). Zero admin/UAC, zero janela de CMD.

use windows::core::PCWSTR;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;

pub const EMBEDDED_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_set_sz(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    unsafe {
        let sub_w = to_wide_nul(subkey);
        let name_w = to_wide_nul(name);
        let val_w = to_wide_nul(value);
        let mut hkey = HKEY::default();
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if rc.is_err() {
            return Err(format!("Falha ao abrir chave de registro {subkey}: {rc:?}"));
        }
        let byte_slice =
            std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
        let rc2 = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(byte_slice));
        let _ = RegCloseKey(hkey);
        if rc2.is_err() {
            return Err(format!("Falha ao gravar valor {name}: {rc2:?}"));
        }
    }
    Ok(())
}

fn reg_delete_value(subkey: &str, name: &str) {
    unsafe {
        let sub_w = to_wide_nul(subkey);
        let name_w = to_wide_nul(name);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }
}

fn reg_value_exists(subkey: &str, name: &str) -> bool {
    unsafe {
        let sub_w = to_wide_nul(subkey);
        let name_w = to_wide_nul(name);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let exists =
            RegQueryValueExW(hkey, PCWSTR(name_w.as_ptr()), None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

/// Toca o som suave de alerta nativo do Windows quando o popup do Auralis aparece.
pub fn play_alert_chime() {
    unsafe {
        let _ = MessageBeep(MB_ICONASTERISK);
    }
}

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "Auralis";

/// Verifica se o Auralis está configurado para iniciar automaticamente com o Windows.
pub fn is_autostart_enabled() -> bool {
    reg_value_exists(RUN_SUBKEY, RUN_VALUE_NAME)
}

/// Ativa ou desativa a inicialização automática minimizada na bandeja (`--minimized`).
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Falha ao localizar executável atual: {e}"))?;
        let cmd = format!("\"{}\" --minimized", exe.to_string_lossy());
        reg_set_sz(RUN_SUBKEY, RUN_VALUE_NAME, &cmd)
    } else {
        reg_delete_value(RUN_SUBKEY, RUN_VALUE_NAME);
        Ok(())
    }
}
