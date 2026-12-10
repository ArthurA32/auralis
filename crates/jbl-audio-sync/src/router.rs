use crate::devices::{get_device_by_id, AudioDeviceInfo, DeviceFlow};
use crate::output::{make_float_stereo_format, OutputChannelEngine, OutputShared, OutputStatusSnapshot};
use crate::policy::{describe_hresult, ComGuard, ProAudioGuard, TimerResolutionGuard};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Media::Audio::{
    IAudioCaptureClient, IAudioClient, IAudioRenderClient, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct RouterTelemetry {
    pub is_running: bool,
    pub input_has_error: bool,
    pub input_status: String,
    pub input_sample_rate: u32,
    pub input_peak_l: f32,
    pub input_peak_r: f32,
    pub output_a: OutputStatusSnapshot,
    pub output_b: OutputStatusSnapshot,
}

struct CaptureShared {
    stop_requested: AtomicBool,
    input_has_error: AtomicBool,
    input_status: Mutex<String>,
    input_sample_rate: AtomicU32,
    input_peak_l: AtomicU32,
    input_peak_r: AtomicU32,

    output_a_enabled: AtomicBool,
    output_b_enabled: AtomicBool,

    sync_pulse_enabled: AtomicBool,
    mute_music_during_pulse: AtomicBool,
    pulse_sample_counter: AtomicU64,
}

impl CaptureShared {
    fn new() -> Self {
        Self {
            stop_requested: AtomicBool::new(false),
            input_has_error: AtomicBool::new(false),
            input_status: Mutex::new("Parado".to_string()),
            input_sample_rate: AtomicU32::new(0),
            input_peak_l: AtomicU32::new(0.0f32.to_bits()),
            input_peak_r: AtomicU32::new(0.0f32.to_bits()),
            output_a_enabled: AtomicBool::new(false),
            output_b_enabled: AtomicBool::new(false),
            sync_pulse_enabled: AtomicBool::new(false),
            mute_music_during_pulse: AtomicBool::new(true),
            pulse_sample_counter: AtomicU64::new(0),
        }
    }

    fn set_status(&self, text: String, is_error: bool) {
        self.input_has_error.store(is_error, Ordering::Relaxed);
        if let Ok(mut guard) = self.input_status.lock() {
            *guard = text;
        }
    }
}

pub struct SyncAudioRouter {
    pub output_a: OutputChannelEngine,
    pub output_b: OutputChannelEngine,
    capture: Arc<CaptureShared>,
    capture_thread: Option<JoinHandle<()>>,
    timer_guard: Option<TimerResolutionGuard>,
    is_running: bool,
    solo_a: bool,
    solo_b: bool,
}

impl SyncAudioRouter {
    pub fn new() -> Self {
        Self {
            output_a: OutputChannelEngine::new("CaixaA"),
            output_b: OutputChannelEngine::new("CaixaB"),
            capture: Arc::new(CaptureShared::new()),
            capture_thread: None,
            timer_guard: None,
            is_running: false,
            solo_a: false,
            solo_b: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.is_running
    }

    pub fn set_sync_pulse(&self, enabled: bool) {
        self.capture
            .sync_pulse_enabled
            .store(enabled, Ordering::Relaxed);
        if enabled {
            self.capture.pulse_sample_counter.store(0, Ordering::Relaxed);
        }
    }

    pub fn set_mute_music_during_pulse(&self, mute: bool) {
        self.capture
            .mute_music_during_pulse
            .store(mute, Ordering::Relaxed);
    }

    pub fn set_solo(&mut self, solo_a: bool, solo_b: bool) {
        self.solo_a = solo_a;
        self.solo_b = solo_b;
        let any_solo = solo_a || solo_b;
        self.output_a.shared.set_solo_muted(any_solo && !solo_a);
        self.output_b.shared.set_solo_muted(any_solo && !solo_b);
    }

    /// Offset relativo:
    /// > 0 => atrasa Caixa A (Caixa B fica em 0 ms)
    /// < 0 => atrasa Caixa B (Caixa A fica em 0 ms)
    pub fn set_relative_offset_ms(&self, offset_ms: f64) {
        if offset_ms >= 0.0 {
            self.output_a.shared.ring_buffer.set_target_delay_ms(offset_ms);
            self.output_b.shared.ring_buffer.set_target_delay_ms(0.0);
        } else {
            self.output_a.shared.ring_buffer.set_target_delay_ms(0.0);
            self.output_b.shared.ring_buffer.set_target_delay_ms(-offset_ms);
        }
    }

    pub fn start(
        &mut self,
        input: &AudioDeviceInfo,
        out_a: Option<&AudioDeviceInfo>,
        out_b: Option<&AudioDeviceInfo>,
        relative_offset_ms: f64,
    ) -> Result<(), String> {
        self.stop();

        if out_a.is_none() && out_b.is_none() {
            return Err("Selecione pelo menos uma caixa de som de saida.".to_string());
        }
        if let Some(a) = out_a {
            if a.id.eq_ignore_ascii_case(&input.id) {
                return Err(
                    "A Entrada e a Caixa A nao podem ser o mesmo dispositivo (eco infinito)."
                        .to_string(),
                );
            }
        }
        if let Some(b) = out_b {
            if b.id.eq_ignore_ascii_case(&input.id) {
                return Err(
                    "A Entrada e a Caixa B nao podem ser o mesmo dispositivo (eco infinito)."
                        .to_string(),
                );
            }
        }
        if let (Some(a), Some(b)) = (out_a, out_b) {
            if a.id.eq_ignore_ascii_case(&b.id) {
                return Err("A Caixa A e a Caixa B nao podem ser o mesmo dispositivo.".to_string());
            }
        }

        self.set_relative_offset_ms(relative_offset_ms);
        self.set_solo(self.solo_a, self.solo_b);

        // Desabilitado ate ambos os ring buffers completarem reset() — zero race condition
        self.capture.output_a_enabled.store(false, Ordering::Release);
        self.capture.output_b_enabled.store(false, Ordering::Release);
        self.capture.stop_requested.store(false, Ordering::Release);
        self.capture
            .set_status("Iniciando captura...".to_string(), false);

        self.timer_guard = Some(TimerResolutionGuard::new_1ms());

        let (tx, rx) = mpsc::channel::<Result<u32, String>>();
        let cap_shared = Arc::clone(&self.capture);
        let out_a_shared = Arc::clone(&self.output_a.shared);
        let out_b_shared = Arc::clone(&self.output_b.shared);
        let input_clone = input.clone();

        self.capture_thread = Some(
            thread::Builder::new()
                .name("AudioIn_Capture".to_string())
                .spawn(move || {
                    capture_loop(input_clone, cap_shared, out_a_shared, out_b_shared, tx);
                })
                .map_err(|e| format!("Falha ao criar thread de captura: {e}"))?,
        );

        let captured_rate = match rx.recv_timeout(Duration::from_secs(4)) {
            Ok(Ok(rate)) => rate,
            Ok(Err(err)) => {
                self.stop();
                return Err(err);
            }
            Err(_) => {
                self.stop();
                return Err("Tempo esgotado ao inicializar captura de audio.".to_string());
            }
        };

        if let Some(a) = out_a {
            self.output_a.start(a.id.clone(), captured_rate);
        }
        if let Some(b) = out_b {
            self.output_b.start(b.id.clone(), captured_rate);
        }

        // Libera distribuicao simultanea a partir da amostra 0
        self.capture
            .output_a_enabled
            .store(out_a.is_some(), Ordering::Release);
        self.capture
            .output_b_enabled
            .store(out_b.is_some(), Ordering::Release);

        self.is_running = true;
        Ok(())
    }

    pub fn stop(&mut self) {
        self.capture.stop_requested.store(true, Ordering::Release);
        self.capture.output_a_enabled.store(false, Ordering::Release);
        self.capture.output_b_enabled.store(false, Ordering::Release);

        self.output_a.stop();
        self.output_b.stop();

        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }

        self.timer_guard = None;
        self.is_running = false;
        self.capture
            .input_peak_l
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        self.capture
            .input_peak_r
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        if !self.capture.input_has_error.load(Ordering::Relaxed) {
            self.capture.set_status("Parado".to_string(), false);
        }
    }

    pub fn telemetry(&self) -> RouterTelemetry {
        let input_status = self
            .capture
            .input_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "Parado".to_string());
        RouterTelemetry {
            is_running: self.is_running,
            input_has_error: self.capture.input_has_error.load(Ordering::Relaxed),
            input_status,
            input_sample_rate: self.capture.input_sample_rate.load(Ordering::Relaxed),
            input_peak_l: f32::from_bits(self.capture.input_peak_l.load(Ordering::Relaxed)),
            input_peak_r: f32::from_bits(self.capture.input_peak_r.load(Ordering::Relaxed)),
            output_a: self.output_a.shared.snapshot(),
            output_b: self.output_b.shared.snapshot(),
        }
    }
}

impl Drop for SyncAudioRouter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn capture_loop(
    input: AudioDeviceInfo,
    shared: Arc<CaptureShared>,
    out_a: Arc<OutputShared>,
    out_b: Arc<OutputShared>,
    ready_tx: mpsc::Sender<Result<u32, String>>,
) {
    let _com = ComGuard::init_mta();
    let _pro_audio = ProAudioGuard::enter();

    let mut signaled = false;
    let res = capture_loop_inner(&input, &shared, &out_a, &out_b, &ready_tx, &mut signaled);
    if let Err(err) = res {
        shared.set_status(format!("Erro: {err}"), true);
        if !signaled {
            let _ = ready_tx.send(Err(err));
        }
    }
}

fn capture_loop_inner(
    input: &AudioDeviceInfo,
    shared: &Arc<CaptureShared>,
    out_a: &Arc<OutputShared>,
    out_b: &Arc<OutputShared>,
    ready_tx: &mpsc::Sender<Result<u32, String>>,
    signaled: &mut bool,
) -> Result<(), String> {
    let device = get_device_by_id(&input.id)?;

    unsafe {
        let capture_audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Falha ao ativar captura ({})", describe_hresult(e.code())))?;

        let mix_ptr = capture_audio_client
            .GetMixFormat()
            .map_err(|e| format!("Falha ao ler MixFormat da entrada ({})", describe_hresult(e.code())))?;
        let sample_rate = (*mix_ptr).nSamplesPerSec.max(8000);
        CoTaskMemFree(Some(mix_ptr as _));

        shared
            .input_sample_rate
            .store(sample_rate, Ordering::Relaxed);

        let is_loopback = input.flow == DeviceFlow::Render;

        // Silence Render Client mantem o relogio WASAPI Loopback continuo (100 pkt/s exatos) mesmo em pausas!
        let mut silence_pair: Option<(IAudioClient, IAudioRenderClient, u32)> = None;
        if is_loopback {
            if let Ok(sil_client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) {
                if let Ok(sil_mix) = sil_client.GetMixFormat() {
                    let init_ok = sil_client
                        .Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 600_000, 0, sil_mix, None)
                        .is_ok();
                    CoTaskMemFree(Some(sil_mix as _));
                    if init_ok {
                        if let (Ok(sil_frames), Ok(sil_render)) = (
                            sil_client.GetBufferSize(),
                            sil_client.GetService::<IAudioRenderClient>(),
                        ) {
                            if sil_render.GetBuffer(sil_frames).is_ok() {
                                let _ = sil_render
                                    .ReleaseBuffer(sil_frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
                            }
                            if sil_client.Start().is_ok() {
                                silence_pair = Some((sil_client, sil_render, sil_frames));
                            }
                        }
                    }
                }
            }
        }

        let desired_fmt = make_float_stereo_format(sample_rate);
        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if is_loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }

        const CAPTURE_BUFFER_HNS: i64 = 200_000; // 20 ms — captura imediata de blocos de 10 ms
        capture_audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                CAPTURE_BUFFER_HNS,
                0,
                &desired_fmt.Format as *const WAVEFORMATEX,
                None,
            )
            .map_err(|e| format!("Falha ao inicializar captura ({})", describe_hresult(e.code())))?;

        let capture_client: IAudioCaptureClient = capture_audio_client
            .GetService()
            .map_err(|e| format!("GetService(CaptureClient) falhou ({})", describe_hresult(e.code())))?;

        capture_audio_client
            .Start()
            .map_err(|e| format!("capture_audio_client.Start falhou ({})", describe_hresult(e.code())))?;

        shared.set_status(
            format!(
                "{} · {:.1} kHz (Baixa Latencia)",
                if is_loopback {
                    "Loopback"
                } else {
                    "Entrada"
                },
                sample_rate as f64 / 1000.0
            ),
            false,
        );

        let _ = ready_tx.send(Ok(sample_rate));
        *signaled = true;

        let mut work_buf = vec![0.0f32; 16384 * 2];
        let mut last_packet_time = std::time::Instant::now();

        while !shared.stop_requested.load(Ordering::Acquire) {
            // Reabastece Silence Client somente quando baixar da metade (evita overhead COM)
            if let Some((ref sil_client, ref sil_render, sil_cap)) = silence_pair {
                if let Ok(pad) = sil_client.GetCurrentPadding() {
                    if pad < sil_cap / 2 {
                        let fill = sil_cap - pad;
                        if sil_render.GetBuffer(fill).is_ok() {
                            let _ = sil_render
                                .ReleaseBuffer(fill, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
                        }
                    }
                }
            }

            let mut packet_frames = capture_client
                .GetNextPacketSize()
                .map_err(|e| format!("Captura interrompida ({})", describe_hresult(e.code())))?;

            if packet_frames == 0 {
                // NUNCA injeta silencio no intervalo normal de 10..20 ms (era isso que picotava e acumulava delay!).
                // So gera silencio de emergencia se o driver ficar mudo por > 120 ms (ex: sem Silence Client).
                if last_packet_time.elapsed() >= Duration::from_millis(120) {
                    let synth_frames = (sample_rate / 100).max(64) as usize; // 10 ms
                    work_buf[..synth_frames * 2].fill(0.0);
                    process_and_distribute(&mut work_buf, synth_frames, sample_rate, shared, out_a, out_b);
                    last_packet_time = std::time::Instant::now() - Duration::from_millis(110);
                }
                thread::sleep(Duration::from_millis(1));
                continue;
            }

            last_packet_time = std::time::Instant::now();

            while packet_frames > 0 && !shared.stop_requested.load(Ordering::Acquire) {
                let mut data_ptr = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut buf_flags = 0u32;

                capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut buf_flags, None, None)
                    .map_err(|e| format!("Capture GetBuffer falhou ({})", describe_hresult(e.code())))?;

                let frames_usize = num_frames as usize;
                if frames_usize * 2 > work_buf.len() {
                    work_buf.resize(frames_usize * 2, 0.0);
                }

                let is_silent =
                    (buf_flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();
                if is_silent {
                    work_buf[..frames_usize * 2].fill(0.0);
                } else {
                    std::ptr::copy_nonoverlapping(
                        data_ptr as *const f32,
                        work_buf.as_mut_ptr(),
                        frames_usize * 2,
                    );
                }

                let _ = capture_client.ReleaseBuffer(num_frames);

                process_and_distribute(&mut work_buf, frames_usize, sample_rate, shared, out_a, out_b);

                packet_frames = capture_client.GetNextPacketSize().unwrap_or(0);
            }
        }

        let _ = capture_audio_client.Stop();
        if let Some((ref sil_client, _, _)) = silence_pair {
            let _ = sil_client.Stop();
        }
    }

    Ok(())
}

fn process_and_distribute(
    buf: &mut [f32],
    frame_count: usize,
    sample_rate: u32,
    shared: &CaptureShared,
    out_a: &OutputShared,
    out_b: &OutputShared,
) {
    // 1. Injeta Pulso de Sincronia (Metronomo) se ativo
    if shared.sync_pulse_enabled.load(Ordering::Relaxed) {
        let period = ((sample_rate as f64) * 0.75) as u64;
        let pulse_len = ((sample_rate as f64) * 0.012) as u64;
        let mute_music = shared.mute_music_during_pulse.load(Ordering::Relaxed);
        let mut counter = shared.pulse_sample_counter.load(Ordering::Relaxed);

        for i in 0..frame_count {
            let phase = counter % period;
            let click = if phase < pulse_len {
                let t = phase as f32 / sample_rate as f32;
                let env = (-t * 420.0).exp();
                0.65 * env
                    * (0.75 * (2.0 * PI * 1400.0 * t).sin() + 0.25 * (2.0 * PI * 2800.0 * t).sin())
            } else {
                0.0
            };

            if mute_music {
                buf[i * 2] = click;
                buf[i * 2 + 1] = click;
            } else {
                buf[i * 2] = (buf[i * 2] * 0.5 + click).clamp(-1.0, 1.0);
                buf[i * 2 + 1] = (buf[i * 2 + 1] * 0.5 + click).clamp(-1.0, 1.0);
            }
            counter += 1;
        }
        shared
            .pulse_sample_counter
            .store(counter, Ordering::Relaxed);
    }

    // 2. Mede VU da entrada
    let (mut p_l, mut p_r) = (0.0f32, 0.0f32);
    for i in 0..frame_count {
        let al = buf[i * 2].abs();
        let ar = buf[i * 2 + 1].abs();
        if al > p_l {
            p_l = al;
        }
        if ar > p_r {
            p_r = ar;
        }
    }
    let prev_l = f32::from_bits(shared.input_peak_l.load(Ordering::Relaxed));
    let prev_r = f32::from_bits(shared.input_peak_r.load(Ordering::Relaxed));
    shared.input_peak_l.store(
        if p_l > prev_l { p_l } else { prev_l * 0.85 }.to_bits(),
        Ordering::Relaxed,
    );
    shared.input_peak_r.store(
        if p_r > prev_r { p_r } else { prev_r * 0.85 }.to_bits(),
        Ordering::Relaxed,
    );

    // 3. Entrega simultanea Lock-Free para Caixa A e Caixa B
    if shared.output_a_enabled.load(Ordering::Acquire) {
        out_a.ring_buffer.write_interleaved(buf, frame_count);
    }
    if shared.output_b_enabled.load(Ordering::Acquire) {
        out_b.ring_buffer.write_interleaved(buf, frame_count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{contains_ci, enumerate_snapshot};

    /// Teste real de bancada (rodar explicitamente com `cargo test live_dual_jbl_stability -- --ignored --nocapture`)
    #[test]
    #[ignore]
    fn live_dual_jbl_stability() {
        let snap = enumerate_snapshot();
        let input = snap
            .inputs
            .iter()
            .find(|d| contains_ci(&d.friendly_name, "steam streaming"))
            .expect("Steam Streaming Speakers nao esta ativo");
        let out_a = snap
            .outputs
            .iter()
            .find(|d| contains_ci(&d.friendly_name, "boombox"));
        let out_b = snap
            .outputs
            .iter()
            .find(|d| contains_ci(&d.friendly_name, "xtreme"));

        println!("IN : {}", input.friendly_name);
        println!("OUT A: {:?}", out_a.map(|d| &d.friendly_name));
        println!("OUT B: {:?}", out_b.map(|d| &d.friendly_name));

        let mut router = SyncAudioRouter::new();
        router.output_a.shared.set_muted(true); // silencioso para nao assustar no teste
        router.output_b.shared.set_muted(true);
        router
            .start(input, out_a, out_b, 80.0)
            .expect("router.start falhou");

        for sec in 1..=5 {
            thread::sleep(Duration::from_secs(1));
            let t = router.telemetry();
            println!(
                "t={sec}s | IN={} | A=[{} delay={:.1}ms drift={:+.0}ppm glitches={}] | B=[{} delay={:.1}ms drift={:+.0}ppm glitches={}]",
                t.input_status,
                t.output_a.status_text,
                t.output_a.actual_delay_ms,
                t.output_a.drift_ppm,
                t.output_a.glitch_count,
                t.output_b.status_text,
                t.output_b.actual_delay_ms,
                t.output_b.drift_ppm,
                t.output_b.glitch_count,
            );
        }

        let final_t = router.telemetry();
        router.stop();
        assert!(!final_t.input_has_error, "Erro na captura: {}", final_t.input_status);
        if out_a.is_some() {
            assert!(!final_t.output_a.has_error, "Erro Caixa A: {}", final_t.output_a.status_text);
            assert!(final_t.output_a.glitch_count <= 1, "Glitches excessivos Caixa A: {}", final_t.output_a.glitch_count);
            assert!((final_t.output_a.actual_delay_ms - 80.0).abs() < 12.0, "Delay Caixa A fora do alvo: {:.1}ms", final_t.output_a.actual_delay_ms);
        }
        if out_b.is_some() {
            assert!(!final_t.output_b.has_error, "Erro Caixa B: {}", final_t.output_b.status_text);
            assert!(final_t.output_b.glitch_count <= 1, "Glitches excessivos Caixa B: {}", final_t.output_b.glitch_count);
            assert!(final_t.output_b.actual_delay_ms < 12.0, "Delay Caixa B fora do alvo: {:.1}ms", final_t.output_b.actual_delay_ms);
        }
    }
}
