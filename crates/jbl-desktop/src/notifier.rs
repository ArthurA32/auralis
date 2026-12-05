//! Notificações nativas do Windows 10/11 (Toast no canto inferior direito com som)
//! + gerenciamento de inicialização automática com o Windows (`HKCU\...\Run\Auralis`).
//! 100% WinRT/Win32 nativo em Rust — zero admin/UAC, zero janela de CMD.

use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

pub const AUMID: &str = "ArthurA32.Auralis";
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

/// Extrai o ícone do Auralis para `%APPDATA%\Auralis\auralis_toast_icon.png` e registra
/// o AppUserModelID em `HKCU\Software\Classes\AppUserModelId\ArthurA32.Auralis` (sem UAC).
pub fn ensure_toast_registration(app_data_dir: &Path) -> PathBuf {
    let icon_path = app_data_dir.join("auralis_toast_icon.png");
    if !icon_path.exists() {
        let _ = std::fs::write(&icon_path, EMBEDDED_ICON_PNG);
    }
    let key = format!(r"Software\Classes\AppUserModelId\{AUMID}");
    let _ = reg_set_sz(&key, "DisplayName", "Auralis");
    let _ = reg_set_sz(&key, "IconUri", &icon_path.to_string_lossy());
    let _ = reg_set_sz(&key, "IconBackgroundColor", "FF141518");
    icon_path
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Dispara notificação nativa Toast do Windows no canto inferior direito com som.
pub fn show_battery_toast(
    icon_path: &Path,
    device_name: &str,
    percent: u8,
    is_test: bool,
) -> Result<(), String> {
    let title = if is_test {
        format!("Alerta de bateria (teste) — {device_name}")
    } else {
        format!("Bateria baixa — {device_name}")
    };
    let body = format!(
        "Está em {percent}% — recomendo colocar para carregar."
    );

    let icon_uri = format!(
        "file:///{}",
        icon_path.to_string_lossy().replace('\\', "/")
    );

    let xml_str = format!(
        r#"<toast scenario="default">
  <visual>
    <binding template="ToastGeneric">
      <text>{title}</text>
      <text>{body}</text>
      <image placement="appLogoOverride" hint-crop="circle" src="{icon}"/>
    </binding>
  </visual>
  <audio src="ms-winsoundevent:Notification.Default"/>
</toast>"#,
        title = xml_escape(&title),
        body = xml_escape(&body),
        icon = xml_escape(&icon_uri),
    );

    let doc = XmlDocument::new().map_err(|e| format!("XmlDocument: {e}"))?;
    doc.LoadXml(&HSTRING::from(xml_str))
        .map_err(|e| format!("LoadXml: {e}"))?;
    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|e| format!("CreateToastNotification: {e}"))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))
        .map_err(|e| format!("CreateToastNotifierWithId: {e}"))?;
    notifier.Show(&toast).map_err(|e| format!("Show Toast: {e}"))?;
    Ok(())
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
