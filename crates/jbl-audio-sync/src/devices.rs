use crate::policy::{describe_hresult, ComGuard};
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceFlow {
    Render,
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub friendly_name: String,
    pub flow: DeviceFlow,
    pub is_active: bool,
    pub is_disabled: bool,
    pub is_default: bool,
}

impl AudioDeviceInfo {
    pub fn none_placeholder() -> Self {
        Self {
            id: "__NONE__".to_string(),
            friendly_name: "(Nenhuma - Canal Desativado)".to_string(),
            flow: DeviceFlow::Render,
            is_active: true,
            is_disabled: false,
            is_default: false,
        }
    }

    pub fn is_none(&self) -> bool {
        self.id == "__NONE__"
    }

    pub fn is_fxsound(&self) -> bool {
        contains_ci(&self.friendly_name, "fxsound")
    }

    pub fn is_virtual_bridge(&self) -> bool {
        let n = &self.friendly_name;
        contains_ci(n, "steam streaming")
            || contains_ci(n, "virtual audio cable")
            || contains_ci(n, "vb-audio")
            || contains_ci(n, "cable input")
            || contains_ci(n, "cable output")
            || contains_ci(n, "voicemeeter")
            || contains_ci(n, "virtual")
    }

    pub fn is_bluetooth_or_jbl(&self) -> bool {
        let n = &self.friendly_name;
        contains_ci(n, "jbl")
            || contains_ci(n, "boombox")
            || contains_ci(n, "xtreme")
            || contains_ci(n, "flip")
            || contains_ci(n, "charge")
            || contains_ci(n, "pulse")
            || contains_ci(n, "clip")
            || contains_ci(n, "go 4")
            || contains_ci(n, "go 5")
            || contains_ci(n, "grip")
            || contains_ci(n, "tuner")
            || contains_ci(n, "bluetooth")
            || contains_ci(n, "buds")
    }

    pub fn display_label(&self) -> String {
        if self.is_none() {
            return self.friendly_name.clone();
        }
        let tag = if self.flow == DeviceFlow::Capture {
            "[Entrada Line/Mic] "
        } else if self.is_virtual_bridge() {
            "[Ponte Virtual] "
        } else if self.is_fxsound() {
            "[FxSound] "
        } else if self.is_bluetooth_or_jbl() {
            "[BT/JBL] "
        } else {
            ""
        };
        let suffix = if self.is_disabled {
            " (Desativado)"
        } else if self.is_default {
            " (Padrao)"
        } else {
            ""
        };
        format!("{tag}{}{suffix}", self.friendly_name)
    }

    pub fn short_label(&self) -> String {
        let n = self.friendly_name.trim();
        // Extrai nome dentro de parenteses quando Windows usa "Speakers (JBL ...)" ou "Alto-falantes (JBL ...)"
        let clean = if let (Some(l), Some(r)) = (n.find('('), n.rfind(')')) {
            if r > l + 1 {
                n[l + 1..r].trim().trim_start_matches("2- ").trim_start_matches("3- ")
            } else {
                n
            }
        } else {
            n
        };
        if clean.chars().count() > 24 {
            let s: String = clean.chars().take(22).collect();
            format!("{s}..")
        } else {
            clean.to_string()
        }
    }
}

pub fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
    pub bridges: Vec<AudioDeviceInfo>,
}

/// Enumera endpoints de audio do Windows via WASAPI MMDeviceEnumerator.
pub fn enumerate_snapshot() -> DeviceSnapshot {
    let _com = ComGuard::init_mta();
    let active_renders = enumerate_devices(DeviceFlow::Render, false);
    let all_renders = enumerate_devices(DeviceFlow::Render, true);
    let active_captures = enumerate_devices(DeviceFlow::Capture, false);

    // Entradas: Render ativos (Loopback) + Captures virtuais ativos
    let mut inputs: Vec<AudioDeviceInfo> = active_renders
        .iter()
        .cloned()
        .chain(active_captures.into_iter().filter(|d| d.is_virtual_bridge()))
        .collect();

    inputs.sort_by(|a, b| {
        let rank = |d: &AudioDeviceInfo| -> u8 {
            if d.flow == DeviceFlow::Render && contains_ci(&d.friendly_name, "steam streaming speakers") {
                0
            } else if d.flow == DeviceFlow::Render && d.is_virtual_bridge() {
                1
            } else if d.is_virtual_bridge() {
                2
            } else if d.is_fxsound() {
                4
            } else {
                3
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
    });

    // Saidas: Render ativos exceto FxSound (previne loop)
    let mut outputs: Vec<AudioDeviceInfo> = active_renders
        .into_iter()
        .filter(|d| !d.is_fxsound())
        .collect();

    outputs.sort_by(|a, b| {
        let rank = |d: &AudioDeviceInfo| -> u8 {
            if d.is_bluetooth_or_jbl() {
                0
            } else if !d.is_virtual_bridge() {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
    });

    // Pontes virtuais (incluindo desativadas para ativar com 1 clique)
    let mut bridges: Vec<AudioDeviceInfo> = all_renders
        .into_iter()
        .filter(|d| {
            d.is_virtual_bridge()
                && !d.is_fxsound()
                && !contains_ci(&d.friendly_name, "microphone")
        })
        .collect();

    bridges.sort_by(|a, b| {
        let rank = |d: &AudioDeviceInfo| -> u8 {
            if contains_ci(&d.friendly_name, "steam streaming speakers") {
                0
            } else if d.is_active {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
    });

    DeviceSnapshot {
        inputs,
        outputs,
        bridges,
    }
}

pub fn enumerate_devices(flow: DeviceFlow, include_disabled: bool) -> Vec<AudioDeviceInfo> {
    let mut list = Vec::new();
    let native_flow = match flow {
        DeviceFlow::Render => eRender,
        DeviceFlow::Capture => eCapture,
    };
    let mask = if include_disabled {
        DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0)
    } else {
        DEVICE_STATE_ACTIVE
    };

    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return list;
        };

        let default_id = enumerator
            .GetDefaultAudioEndpoint(native_flow, eMultimedia)
            .ok()
            .and_then(|d| get_device_id(&d))
            .unwrap_or_default();

        let Ok(collection) = enumerator.EnumAudioEndpoints(native_flow, mask) else {
            return list;
        };

        let count = collection.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(dev) = collection.Item(i) else { continue };
            let Some(id) = get_device_id(&dev) else { continue };
            let state = dev.GetState().unwrap_or(DEVICE_STATE(0));
            let name = get_device_friendly_name(&dev).unwrap_or_else(|| "(Sem Nome)".to_string());

            list.push(AudioDeviceInfo {
                is_default: id.eq_ignore_ascii_case(&default_id),
                id,
                friendly_name: name,
                flow,
                is_active: state == DEVICE_STATE_ACTIVE,
                is_disabled: state == DEVICE_STATE_DISABLED,
            });
        }
    }

    list
}

pub fn get_device_by_id(device_id: &str) -> Result<IMMDevice, String> {
    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator falhou: {e}"))?;
        enumerator
            .GetDevice(PCWSTR(wide.as_ptr()))
            .map_err(|e| format!("Dispositivo indisponivel ({})", describe_hresult(e.code())))
    }
}

unsafe fn get_device_id(dev: &IMMDevice) -> Option<String> {
    let pwstr = dev.GetId().ok()?;
    let s = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0 as _));
    s
}

unsafe fn get_device_friendly_name(dev: &IMMDevice) -> Option<String> {
    let store = dev.OpenPropertyStore(STGM_READ).ok()?;
    let pv = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
    let pwstr = PropVariantToStringAlloc(&pv).ok()?;
    let s = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0 as _));
    s
}

// ============================================================================
// CONTROLE DE VOLUME DE HARDWARE / AVRCP POR DISPOSITIVO (ESTILO SAMSUNG DUAL AUDIO!)
// Usa IAudioEndpointVolume do Windows Core Audio:
// - Em caixas Bluetooth (JBL Boombox 3 / Xtreme 4), o Windows traduz diretamente para
//   AVRCP Absolute Volume (0..127) no amplificador fisico da caixa!
// - Tambem e bidirecional: apertar + / - na JBL fisica atualiza o valor lido aqui!
// ============================================================================
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct HardwareVolumeState {
    pub supported: bool,
    pub scalar: f32, // 0.0 ..= 1.0
    pub muted: bool,
}

pub fn read_hardware_volume(device_id: &str) -> HardwareVolumeState {
    if device_id.is_empty() || device_id == "__NONE__" {
        return HardwareVolumeState::default();
    }
    let _com = ComGuard::init_mta();
    let Ok(dev) = get_device_by_id(device_id) else {
        return HardwareVolumeState::default();
    };
    unsafe {
        let Ok(ep_vol): Result<IAudioEndpointVolume, _> = dev.Activate(CLSCTX_ALL, None) else {
            return HardwareVolumeState::default();
        };
        let scalar = ep_vol.GetMasterVolumeLevelScalar().unwrap_or(1.0).clamp(0.0, 1.0);
        let muted = ep_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        HardwareVolumeState {
            supported: true,
            scalar,
            muted,
        }
    }
}

pub fn set_hardware_volume(device_id: &str, scalar: f32) -> Result<(), String> {
    if device_id.is_empty() || device_id == "__NONE__" {
        return Ok(());
    }
    let _com = ComGuard::init_mta();
    let dev = get_device_by_id(device_id)?;
    let clamped = scalar.clamp(0.0, 1.0);
    unsafe {
        let ep_vol: IAudioEndpointVolume = dev
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("IAudioEndpointVolume falhou: {e}"))?;
        ep_vol
            .SetMasterVolumeLevelScalar(clamped, std::ptr::null())
            .map_err(|e| format!("SetMasterVolumeLevelScalar falhou: {e}"))
    }
}

pub fn set_hardware_mute(device_id: &str, muted: bool) -> Result<(), String> {
    if device_id.is_empty() || device_id == "__NONE__" {
        return Ok(());
    }
    let _com = ComGuard::init_mta();
    let dev = get_device_by_id(device_id)?;
    unsafe {
        let ep_vol: IAudioEndpointVolume = dev
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("IAudioEndpointVolume falhou: {e}"))?;
        ep_vol
            .SetMute(muted, std::ptr::null())
            .map_err(|e| format!("SetMute falhou: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasapi_enumerate_and_read_hardware_volume() {
        let snap = enumerate_snapshot();
        assert!(!snap.inputs.is_empty(), "Nenhuma entrada WASAPI encontrada");
        if let Some(first_out) = snap.outputs.first() {
            let vol = read_hardware_volume(&first_out.id);
            assert!(vol.supported, "IAudioEndpointVolume deveria ser suportado em {}", first_out.friendly_name);
            assert!((0.0..=1.0).contains(&vol.scalar));
        }
    }
}
