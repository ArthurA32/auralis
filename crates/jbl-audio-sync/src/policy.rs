use std::ffi::c_void;
use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

// Linkagem direta com avrt.dll (MMCSS "Pro Audio") e winmm.dll (timer 1ms)
#[link(name = "avrt")]
extern "system" {
    fn AvSetMmThreadCharacteristicsW(task_name: PCWSTR, task_index: *mut u32) -> HANDLE;
    fn AvRevertMmThreadCharacteristics(avrt_handle: HANDLE) -> i32;
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
}

/// RAII Guard para CoInitializeEx(MTA) / CoUninitialize.
pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub fn init_mta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// RAII Guard para MMCSS "Pro Audio" (garante prioridade real-time sem engasgos).
pub struct ProAudioGuard {
    handle: HANDLE,
}

impl ProAudioGuard {
    pub fn enter() -> Self {
        let task: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
        let mut idx: u32 = 0;
        let handle = unsafe { AvSetMmThreadCharacteristicsW(PCWSTR(task.as_ptr()), &mut idx) };
        Self { handle }
    }
}

impl Drop for ProAudioGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() && !self.handle.0.is_null() {
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(self.handle);
            }
        }
    }
}

/// RAII Guard para resolucao de timer de 1 ms no Windows.
pub struct TimerResolutionGuard {
    active: bool,
}

impl TimerResolutionGuard {
    pub fn new_1ms() -> Self {
        let ok = unsafe { timeBeginPeriod(1) } == 0;
        Self { active: ok }
    }
}

impl Drop for TimerResolutionGuard {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                let _ = timeEndPeriod(1);
            }
        }
    }
}

// ============================================================================
// IPolicyConfig (GUID F8679F50-850A-41CF-9C72-430F290290C8)
// Usado pelo proprio Painel de Som do Windows para habilitar/desabilitar endpoints.
// ============================================================================
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

#[repr(C)]
struct IPolicyConfigVtbl {
    // IUnknown (slots 0..2)
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    // IPolicyConfig (slots 3..14)
    get_mix_format: *const c_void,
    get_device_format: *const c_void,
    reset_device_format: *const c_void,
    set_device_format: *const c_void,
    get_processing_period: *const c_void,
    set_processing_period: *const c_void,
    get_share_mode: *const c_void,
    set_share_mode: *const c_void,
    get_property_value: *const c_void,
    set_property_value: *const c_void,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
    set_endpoint_visibility: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

/// Habilita ou desabilita um endpoint de audio do Windows (1 clique para ativar Ponte Virtual do FxSound).
pub fn set_endpoint_enabled(device_id: &str, enabled: bool) -> Result<(), String> {
    let _com = ComGuard::init_mta();
    let wide_id: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let unk: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| format!("Falha ao instanciar PolicyConfigClient: {e}"))?;

        let mut policy_ptr: *mut c_void = std::ptr::null_mut();
        let hr = unk.query(&IID_IPOLICY_CONFIG, &mut policy_ptr);
        if hr.is_err() || policy_ptr.is_null() {
            return Err(format!("IPolicyConfig indisponivel (0x{:08X})", hr.0 as u32));
        }

        let vtbl = *(policy_ptr as *const *const IPolicyConfigVtbl);
        let vis_hr = ((*vtbl).set_endpoint_visibility)(
            policy_ptr,
            PCWSTR(wide_id.as_ptr()),
            if enabled { 1 } else { 0 },
        );
        ((*vtbl).release)(policy_ptr);

        if vis_hr.is_ok() {
            Ok(())
        } else {
            Err(format!(
                "SetEndpointVisibility falhou ({})",
                describe_hresult(vis_hr)
            ))
        }
    }
}

pub fn describe_hresult(hr: HRESULT) -> String {
    match hr.0 as u32 {
        0x00000000 => "OK".to_string(),
        0x88890004 => "Dispositivo desconectado/invalidado (AUDCLNT_E_DEVICE_INVALIDATED)".to_string(),
        0x88890008 => "Formato de audio nao suportado (AUDCLNT_E_UNSUPPORTED_FORMAT)".to_string(),
        0x8889000A => "Dispositivo em uso exclusivo por outro app (AUDCLNT_E_DEVICE_IN_USE)".to_string(),
        0x88890017 => "CPU/Buffer excedido no endpoint (AUDCLNT_E_CPUUSAGE_EXCEEDED)".to_string(),
        0x8889001F => "Servico de audio do Windows parado (AUDCLNT_E_SERVICE_NOT_RUNNING)".to_string(),
        0x80070005 => "Acesso negado (E_ACCESSDENIED — tente executar como Administrador)".to_string(),
        code => format!("Erro COM/WASAPI 0x{code:08X}"),
    }
}
