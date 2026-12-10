use crate::devices::get_device_by_id;
use crate::policy::{describe_hresult, ComGuard, ProAudioGuard};
use crate::ring_buffer::{ConsumerState, DelayRingBuffer};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::core::GUID;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    IAudioClient, IAudioRenderClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct OutputStatusSnapshot {
    pub is_running: bool,
    pub has_error: bool,
    pub status_text: String,
    pub output_sample_rate: u32,
    pub target_delay_ms: f64,
    pub actual_delay_ms: f64,
    pub drift_ppm: f64,
    pub glitch_count: u64,
    pub peak_l: f32,
    pub peak_r: f32,
}

impl Default for OutputStatusSnapshot {
    fn default() -> Self {
        Self {
            is_running: false,
            has_error: false,
            status_text: "Parado".to_string(),
            output_sample_rate: 0,
            target_delay_ms: 0.0,
            actual_delay_ms: 0.0,
            drift_ppm: 0.0,
            glitch_count: 0,
            peak_l: 0.0,
            peak_r: 0.0,
        }
    }
}

pub struct OutputShared {
    pub ring_buffer: DelayRingBuffer,
    stop_requested: AtomicBool,
    is_running: AtomicBool,
    has_error: AtomicBool,
    output_sample_rate: AtomicU32,
    status_text: Mutex<String>,

    // Trim digital fino em escala linear (0.25 .. 2.0, padrao 1.0 = 0 dB) — estilo dual_gain da Samsung
    digital_gain_bits: AtomicU32,
    muted: AtomicBool,
    solo_muted: AtomicBool,
    invert_phase: AtomicBool,

    peak_l_bits: AtomicU32,
    peak_r_bits: AtomicU32,
}

impl OutputShared {
    pub fn new() -> Self {
        Self {
            ring_buffer: DelayRingBuffer::new(),
            stop_requested: AtomicBool::new(false),
            is_running: AtomicBool::new(false),
            has_error: AtomicBool::new(false),
            output_sample_rate: AtomicU32::new(0),
            status_text: Mutex::new("Parado".to_string()),
            digital_gain_bits: AtomicU32::new(1.0f32.to_bits()),
            muted: AtomicBool::new(false),
            solo_muted: AtomicBool::new(false),
            invert_phase: AtomicBool::new(false),
            peak_l_bits: AtomicU32::new(0.0f32.to_bits()),
            peak_r_bits: AtomicU32::new(0.0f32.to_bits()),
        }
    }

    pub fn set_status(&self, text: String, is_error: bool) {
        self.has_error.store(is_error, Ordering::Relaxed);
        if let Ok(mut guard) = self.status_text.lock() {
            *guard = text;
        }
    }

    pub fn set_trim_db(&self, db: f32) {
        let clamped_db = db.clamp(-18.0, 6.0);
        let linear = 10.0f32.powf(clamped_db / 20.0);
        self.digital_gain_bits
            .store(linear.to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, m: bool) {
        self.muted.store(m, Ordering::Relaxed);
    }

    pub fn set_solo_muted(&self, m: bool) {
        self.solo_muted.store(m, Ordering::Relaxed);
    }

    pub fn set_invert_phase(&self, inv: bool) {
        self.invert_phase.store(inv, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> OutputStatusSnapshot {
        let text = self
            .status_text
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "Parado".to_string());
        OutputStatusSnapshot {
            is_running: self.is_running.load(Ordering::Relaxed),
            has_error: self.has_error.load(Ordering::Relaxed),
            status_text: text,
            output_sample_rate: self.output_sample_rate.load(Ordering::Relaxed),
            target_delay_ms: self.ring_buffer.target_delay_ms(),
            actual_delay_ms: self.ring_buffer.actual_delay_ms(),
            drift_ppm: self.ring_buffer.drift_ppm(),
            glitch_count: self.ring_buffer.glitch_count(),
            peak_l: f32::from_bits(self.peak_l_bits.load(Ordering::Relaxed)),
            peak_r: f32::from_bits(self.peak_r_bits.load(Ordering::Relaxed)),
        }
    }
}

pub struct OutputChannelEngine {
    name: &'static str,
    pub shared: Arc<OutputShared>,
    thread: Option<JoinHandle<()>>,
}

impl OutputChannelEngine {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            shared: Arc::new(OutputShared::new()),
            thread: None,
        }
    }

    pub fn start(&mut self, device_id: String, input_sample_rate: u32) {
        self.stop();
        self.shared.ring_buffer.reset(input_sample_rate);
        self.shared.stop_requested.store(false, Ordering::Release);
        self.shared.set_status("Conectando...".to_string(), false);

        let shared = Arc::clone(&self.shared);
        let name = self.name;
        self.thread = thread::Builder::new()
            .name(format!("AudioOut_{name}"))
            .spawn(move || render_loop(&device_id, shared))
            .ok();
    }

    pub fn stop(&mut self) {
        self.shared.stop_requested.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.shared.is_running.store(false, Ordering::Relaxed);
        self.shared
            .peak_l_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        self.shared
            .peak_r_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        if !self.shared.has_error.load(Ordering::Relaxed) {
            self.shared.set_status("Parado".to_string(), false);
        }
    }
}

impl Drop for OutputChannelEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn make_float_stereo_format(sample_rate: u32) -> WAVEFORMATEXTENSIBLE {
    let channels: u16 = 2;
    let bits: u16 = 32;
    let block_align = channels * (bits / 8);
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE_TAG,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * block_align as u32,
            nBlockAlign: block_align,
            wBitsPerSample: bits,
            cbSize: 22,
        },
        Samples: windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: bits,
        },
        dwChannelMask: 0x3, // FRONT_LEFT | FRONT_RIGHT
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}

struct EventHandleGuard(HANDLE);
impl Drop for EventHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn render_loop(device_id: &str, shared: Arc<OutputShared>) {
    let _com = ComGuard::init_mta();
    let _pro_audio = ProAudioGuard::enter();

    let result = render_loop_inner(device_id, &shared);
    if let Err(err) = result {
        shared.set_status(format!("Erro: {err}"), true);
    }
    shared.is_running.store(false, Ordering::Relaxed);
    shared
        .peak_l_bits
        .store(0.0f32.to_bits(), Ordering::Relaxed);
    shared
        .peak_r_bits
        .store(0.0f32.to_bits(), Ordering::Relaxed);
}

fn render_loop_inner(device_id: &str, shared: &Arc<OutputShared>) -> Result<(), String> {
    let device = get_device_by_id(device_id)?;

    unsafe {
        let audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Falha ao ativar IAudioClient ({})", describe_hresult(e.code())))?;

        let mix_fmt_ptr = audio_client
            .GetMixFormat()
            .map_err(|e| format!("Falha ao ler MixFormat ({})", describe_hresult(e.code())))?;
        let sample_rate = (*mix_fmt_ptr).nSamplesPerSec.max(8000);
        CoTaskMemFree(Some(mix_fmt_ptr as _));

        shared
            .output_sample_rate
            .store(sample_rate, Ordering::Relaxed);

        let desired_fmt = make_float_stereo_format(sample_rate);
        let fmt_ptr = &desired_fmt.Format as *const WAVEFORMATEX;

        // Buffer de 22 ms (2 periodos WASAPI de 10 ms) — latencia minima sem picotes em Bluetooth A2DP
        const BUFFER_HNS: i64 = 220_000;
        let event_flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

        let mut use_event_mode = true;
        if audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                event_flags,
                BUFFER_HNS,
                0,
                fmt_ptr,
                None,
            )
            .is_err()
        {
            use_event_mode = false;
            let poll_flags =
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    poll_flags,
                    BUFFER_HNS,
                    0,
                    fmt_ptr,
                    None,
                )
                .map_err(|e| {
                    format!(
                        "Driver Bluetooth/WASAPI recusou abrir stream ({})",
                        describe_hresult(e.code())
                    )
                })?;
        }

        let event_guard = if use_event_mode {
            let h = CreateEventW(None, false, false, None)
                .map_err(|e| format!("CreateEventW falhou: {e}"))?;
            audio_client
                .SetEventHandle(h)
                .map_err(|e| format!("SetEventHandle falhou ({})", describe_hresult(e.code())))?;
            Some(EventHandleGuard(h))
        } else {
            None
        };

        let buffer_frames = audio_client
            .GetBufferSize()
            .map_err(|e| format!("GetBufferSize falhou ({})", describe_hresult(e.code())))?;

        let render_client: IAudioRenderClient = audio_client
            .GetService()
            .map_err(|e| format!("GetService(RenderClient) falhou ({})", describe_hresult(e.code())))?;

        // Pre-preenche apenas metade do buffer (~11 ms) com silencio para manter latencia baixa desde o inicio
        let prefill_frames = (buffer_frames / 2).max(1);
        if let Ok(_ptr) = render_client.GetBuffer(prefill_frames) {
            let _ = render_client.ReleaseBuffer(prefill_frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
        }

        // Buffer scratch pre-alocado (zero alocacao no loop real-time)
        let mut scratch = vec![0.0f32; (buffer_frames as usize) * 2];
        let mut consumer_state = ConsumerState::new(shared.ring_buffer.delay_version());

        audio_client
            .Start()
            .map_err(|e| format!("audio_client.Start falhou ({})", describe_hresult(e.code())))?;

        shared.is_running.store(true, Ordering::Relaxed);
        shared.set_status(
            format!(
                "Ativo · {:.1} kHz ({})",
                sample_rate as f64 / 1000.0,
                if use_event_mode { "Event" } else { "Poll" }
            ),
            false,
        );

        while !shared.stop_requested.load(Ordering::Acquire) {
            if let Some(ref ev) = event_guard {
                WaitForSingleObject(ev.0, 25);
            } else {
                thread::sleep(Duration::from_millis(5));
            }

            if shared.stop_requested.load(Ordering::Acquire) {
                break;
            }

            let padding = audio_client
                .GetCurrentPadding()
                .map_err(|e| format!("Stream interrompido ({})", describe_hresult(e.code())))?;
            if padding >= buffer_frames {
                continue;
            }
            let frames_avail = buffer_frames - padding;
            if frames_avail == 0 {
                continue;
            }

            let data_ptr = render_client
                .GetBuffer(frames_avail)
                .map_err(|e| format!("GetBuffer falhou ({})", describe_hresult(e.code())))?;

            let frames_usize = frames_avail as usize;
            let gain = f32::from_bits(shared.digital_gain_bits.load(Ordering::Relaxed));
            let eff_muted =
                shared.muted.load(Ordering::Relaxed) || shared.solo_muted.load(Ordering::Relaxed);
            let invert = shared.invert_phase.load(Ordering::Relaxed);

            let (peak_l, peak_r) = shared.ring_buffer.read_resampled(
                &mut consumer_state,
                &mut scratch,
                frames_usize,
                sample_rate,
                gain,
                eff_muted,
                invert,
            );

            std::ptr::copy_nonoverlapping(
                scratch.as_ptr(),
                data_ptr as *mut f32,
                frames_usize * 2,
            );

            render_client
                .ReleaseBuffer(frames_avail, 0)
                .map_err(|e| format!("ReleaseBuffer falhou ({})", describe_hresult(e.code())))?;

            // Decay suave para o VU meter
            let prev_l = f32::from_bits(shared.peak_l_bits.load(Ordering::Relaxed));
            let prev_r = f32::from_bits(shared.peak_r_bits.load(Ordering::Relaxed));
            shared.peak_l_bits.store(
                if peak_l > prev_l { peak_l } else { prev_l * 0.85 }.to_bits(),
                Ordering::Relaxed,
            );
            shared.peak_r_bits.store(
                if peak_r > prev_r { peak_r } else { prev_r * 0.85 }.to_bits(),
                Ordering::Relaxed,
            );
        }

        let _ = audio_client.Stop();
    }

    Ok(())
}
