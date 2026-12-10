use std::cell::UnsafeCell;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

const CAPACITY: usize = 1 << 18; // 262.144 frames (~5.46 s @ 48 kHz)
const MASK: usize = CAPACITY - 1;
const BASE_JITTER_MS: f64 = 15.0; // latencia minima segura sobre blocos de 10 ms WASAPI

/// Estado exclusivo da thread consumidora (OutputChannelEngine).
pub struct ConsumerState {
    read_pos: f64,
    initialized: bool,
    seen_delay_version: u64,
    integral_error: f64,
    filtered_error_frames: f64,
    fade_old_read_pos: f64,
    fade_from_silence: bool,
    fade_remaining: usize,
    fade_total: usize,
}

impl ConsumerState {
    pub fn new(initial_version: u64) -> Self {
        Self {
            read_pos: 0.0,
            initialized: false,
            seen_delay_version: initial_version,
            integral_error: 0.0,
            filtered_error_frames: 0.0,
            fade_old_read_pos: 0.0,
            fade_from_silence: false,
            fade_remaining: 0,
            fade_total: 0,
        }
    }
}

/// Ring Buffer SPSC Lock-Free Float32 Estereo em Rust puro:
/// - Zero alocacao nos loops de audio
/// - Atraso preciso em milissegundos (0..2000 ms)
/// - Interpolacao Cubica Hermite 4 pontos (48 kHz <-> 44.1 kHz cristalino)
/// - Controlador PI Anti-Drift (ASRC)
/// - Crossfade Cosseno Dual-Tap de 15 ms (zero estalos ao ajustar o slider!)
pub struct DelayRingBuffer {
    left: UnsafeCell<Box<[f32]>>,
    right: UnsafeCell<Box<[f32]>>,
    write_pos: AtomicU64,
    input_sample_rate: AtomicU32,

    target_delay_bits: AtomicU64,
    delay_version: AtomicU64,

    // Telemetria lock-free para a UI
    actual_delay_bits: AtomicU64,
    drift_ppm_bits: AtomicU64,
    glitch_count: AtomicU64,
}

// Seguro para SPSC: somente a thread produtora escreve nos slots antes de avancar write_pos (Release),
// e somente a thread consumidora le slots atras de write_pos (Acquire) com margem minima de 64 frames.
unsafe impl Sync for DelayRingBuffer {}
unsafe impl Send for DelayRingBuffer {}

impl DelayRingBuffer {
    pub fn new() -> Self {
        Self {
            left: UnsafeCell::new(vec![0.0f32; CAPACITY].into_boxed_slice()),
            right: UnsafeCell::new(vec![0.0f32; CAPACITY].into_boxed_slice()),
            write_pos: AtomicU64::new(0),
            input_sample_rate: AtomicU32::new(48000),
            target_delay_bits: AtomicU64::new(0.0f64.to_bits()),
            delay_version: AtomicU64::new(0),
            actual_delay_bits: AtomicU64::new(0.0f64.to_bits()),
            drift_ppm_bits: AtomicU64::new(0.0f64.to_bits()),
            glitch_count: AtomicU64::new(0),
        }
    }

    pub fn target_delay_ms(&self) -> f64 {
        f64::from_bits(self.target_delay_bits.load(Ordering::Relaxed))
    }

    pub fn set_target_delay_ms(&self, ms: f64) {
        let clamped = ms.clamp(0.0, 2000.0);
        let prev = self.target_delay_ms();
        if (clamped - prev).abs() > 0.001 {
            self.target_delay_bits
                .store(clamped.to_bits(), Ordering::Relaxed);
            self.delay_version.fetch_add(1, Ordering::Release);
        }
    }

    pub fn actual_delay_ms(&self) -> f64 {
        f64::from_bits(self.actual_delay_bits.load(Ordering::Relaxed))
    }

    pub fn drift_ppm(&self) -> f64 {
        f64::from_bits(self.drift_ppm_bits.load(Ordering::Relaxed))
    }

    pub fn glitch_count(&self) -> u64 {
        self.glitch_count.load(Ordering::Relaxed)
    }

    pub fn delay_version(&self) -> u64 {
        self.delay_version.load(Ordering::Acquire)
    }

    /// Deve ser chamado antes de iniciar produtor e consumidor concorrentes.
    pub fn reset(&self, input_sample_rate: u32) {
        self.input_sample_rate
            .store(input_sample_rate.max(8000), Ordering::Relaxed);
        unsafe {
            (*self.left.get()).fill(0.0);
            (*self.right.get()).fill(0.0);
        }
        self.write_pos.store(0, Ordering::Release);
        self.actual_delay_bits
            .store(0.0f64.to_bits(), Ordering::Relaxed);
        self.drift_ppm_bits
            .store(0.0f64.to_bits(), Ordering::Relaxed);
        self.glitch_count.store(0, Ordering::Relaxed);
    }

    /// Chamado exclusivamente pela thread produtora (Capture). Zero alocacoes.
    pub fn write_interleaved(&self, interleaved_stereo: &[f32], frame_count: usize) {
        let mut pos = self.write_pos.load(Ordering::Relaxed);
        unsafe {
            let left = &mut *self.left.get();
            let right = &mut *self.right.get();
            for i in 0..frame_count {
                let idx = (pos as usize) & MASK;
                left[idx] = interleaved_stereo[i * 2];
                right[idx] = interleaved_stereo[i * 2 + 1];
                pos += 1;
            }
        }
        self.write_pos.store(pos, Ordering::Release);
    }

    /// Chamado exclusivamente pela thread consumidora (Output). Zero alocacoes.
    #[allow(clippy::too_many_arguments)]
    pub fn read_resampled(
        &self,
        state: &mut ConsumerState,
        out_interleaved: &mut [f32],
        frame_count: usize,
        output_sample_rate: u32,
        gain: f32,
        muted: bool,
        invert_phase: bool,
    ) -> (f32, f32) {
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;

        let w_pos = self.write_pos.load(Ordering::Acquire) as f64;
        let in_rate = self.input_sample_rate.load(Ordering::Relaxed) as f64;
        let out_rate = output_sample_rate.max(8000) as f64;

        let user_delay_ms = self.target_delay_ms();
        let target_lag_frames = (BASE_JITTER_MS + user_delay_ms) * in_rate / 1000.0;
        let base_step = in_rate / out_rate;

        if !state.initialized {
            if w_pos < target_lag_frames + (in_rate * 0.010) {
                out_interleaved[..frame_count * 2].fill(0.0);
                self.actual_delay_bits
                    .store((w_pos * 1000.0 / in_rate).to_bits(), Ordering::Relaxed);
                return (0.0, 0.0);
            }
            state.read_pos = w_pos - target_lag_frames;
            state.initialized = true;
            state.seen_delay_version = self.delay_version.load(Ordering::Acquire);
            state.integral_error = 0.0;
            state.filtered_error_frames = 0.0;
            state.fade_old_read_pos = state.read_pos;
            state.fade_from_silence = true;
            state.fade_total = ((out_rate * 0.015) as usize).max(64);
            state.fade_remaining = state.fade_total;
        }

        let mut current_lag = w_pos - state.read_pos;
        let max_safe_lag = (CAPACITY - 4096) as f64;
        let min_safe_lag = (frame_count as f64 * base_step + 16.0).max(64.0);

        // 1. Mudanca manual do slider de delay -> crossfade instantaneo sem cliques
        let current_version = self.delay_version.load(Ordering::Acquire);
        if current_version != state.seen_delay_version && state.fade_remaining == 0 {
            state.seen_delay_version = current_version;
            let desired_pos = w_pos - target_lag_frames;
            let clamped_pos = desired_pos.clamp(w_pos - max_safe_lag, w_pos - min_safe_lag);
            if (clamped_pos - state.read_pos).abs() > 1.0 {
                state.fade_old_read_pos = state.read_pos;
                state.fade_from_silence = false;
                state.read_pos = clamped_pos;
                state.fade_total = ((out_rate * 0.015) as usize).max(64);
                state.fade_remaining = state.fade_total;
                state.integral_error = 0.0;
                state.filtered_error_frames = 0.0;
                current_lag = w_pos - state.read_pos;
            }
        }

        // 2. Protecao contra underrun / overrun ou acumulo anormal de atraso (> 60 ms fora do alvo)
        let max_drift_before_snap = in_rate * 0.060; // 60 ms
        let severe_drift = (current_lag - target_lag_frames).abs() > max_drift_before_snap && state.fade_remaining == 0;
        if current_lag < min_safe_lag || current_lag > max_safe_lag || severe_drift {
            self.glitch_count.fetch_add(1, Ordering::Relaxed);
            if w_pos < target_lag_frames + min_safe_lag {
                out_interleaved[..frame_count * 2].fill(0.0);
                state.initialized = false;
                self.actual_delay_bits.store(
                    (current_lag.max(0.0) * 1000.0 / in_rate).to_bits(),
                    Ordering::Relaxed,
                );
                return (0.0, 0.0);
            }
            let recover_pos = (w_pos - target_lag_frames).clamp(w_pos - max_safe_lag, w_pos - min_safe_lag);
            state.fade_old_read_pos = state.read_pos.clamp(w_pos - max_safe_lag, w_pos - 8.0);
            state.fade_from_silence = false;
            state.read_pos = recover_pos;
            state.fade_total = ((out_rate * 0.012) as usize).max(64);
            state.fade_remaining = state.fade_total;
            state.integral_error = 0.0;
            state.filtered_error_frames = 0.0;
            current_lag = w_pos - state.read_pos;
        }

        // 3. Controlador PI Anti-Drift (ASRC)
        let raw_error = current_lag - target_lag_frames;
        state.filtered_error_frames = (state.filtered_error_frames * 0.92) + (raw_error * 0.08);

        let dt_sec = frame_count as f64 / out_rate;
        let error_sec = state.filtered_error_frames / in_rate;
        let eff_error_sec = if error_sec.abs() < 0.0003 { 0.0 } else { error_sec };

        state.integral_error = (state.integral_error + eff_error_sec * dt_sec).clamp(-0.05, 0.05);
        let raw_corr = (eff_error_sec * 0.025) + (state.integral_error * 0.006);
        let max_corr = if error_sec.abs() > 0.025 { 0.005 } else { 0.0015 };
        let correction = raw_corr.clamp(-max_corr, max_corr);

        let step = base_step * (1.0 + correction);

        self.drift_ppm_bits
            .store((correction * 1_000_000.0).to_bits(), Ordering::Relaxed);
        let actual_user_delay_ms =
            ((current_lag - (BASE_JITTER_MS * in_rate / 1000.0)).max(0.0)) * 1000.0 / in_rate;
        self.actual_delay_bits
            .store(actual_user_delay_ms.to_bits(), Ordering::Relaxed);

        let effective_gain = if muted {
            0.0
        } else if invert_phase {
            -gain
        } else {
            gain
        };

        // 4. Leitura com interpolacao Hermite 4 pontos + crossfade cosseno
        unsafe {
            let left = &*self.left.get();
            let right = &*self.right.get();

            for i in 0..frame_count {
                let (mut l, mut r) = sample_hermite(left, right, state.read_pos);

                if state.fade_remaining > 0 {
                    let alpha = 1.0 - (state.fade_remaining as f32 / state.fade_total as f32);
                    let fade_in = 0.5 - 0.5 * (PI * alpha).cos();
                    let fade_out = 1.0 - fade_in;

                    if state.fade_from_silence {
                        l *= fade_in;
                        r *= fade_in;
                    } else {
                        let (ol, or) = sample_hermite(left, right, state.fade_old_read_pos);
                        l = ol * fade_out + l * fade_in;
                        r = or * fade_out + r * fade_in;
                        state.fade_old_read_pos += step;
                    }
                    state.fade_remaining -= 1;
                }

                state.read_pos += step;

                l = soft_limit(l * effective_gain);
                r = soft_limit(r * effective_gain);

                out_interleaved[i * 2] = l;
                out_interleaved[i * 2 + 1] = r;

                let al = l.abs();
                let ar = r.abs();
                if al > peak_l {
                    peak_l = al;
                }
                if ar > peak_r {
                    peak_r = ar;
                }
            }
        }

        (peak_l, peak_r)
    }
}

#[inline(always)]
fn sample_hermite(left: &[f32], right: &[f32], pos: f64) -> (f32, f32) {
    let i1 = pos.floor() as isize;
    let t = (pos - i1 as f64) as f32;

    let idx0 = ((i1 - 1) as usize) & MASK;
    let idx1 = (i1 as usize) & MASK;
    let idx2 = ((i1 + 1) as usize) & MASK;
    let idx3 = ((i1 + 2) as usize) & MASK;

    (
        hermite(left[idx0], left[idx1], left[idx2], left[idx3], t),
        hermite(right[idx0], right[idx1], right[idx2], right[idx3], t),
    )
}

#[inline(always)]
fn hermite(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c0 = y1;
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + c0
}

#[inline(always)]
fn soft_limit(x: f32) -> f32 {
    if x > 0.95 {
        0.95 + 0.05 * ((x - 0.95) * 20.0).tanh()
    } else if x < -0.95 {
        -0.95 + 0.05 * ((x + 0.95) * 20.0).tanh()
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_accuracy_across_48k_and_44k1() {
        let in_rate = 48000u32;
        let out_rate_a = 48000u32;
        let out_rate_b = 44100u32;

        let buf_a = DelayRingBuffer::new();
        let buf_b = DelayRingBuffer::new();
        buf_a.reset(in_rate);
        buf_b.reset(in_rate);
        buf_a.set_target_delay_ms(125.0);
        buf_b.set_target_delay_ms(0.0);

        let mut st_a = ConsumerState::new(buf_a.delay_version());
        let mut st_b = ConsumerState::new(buf_b.delay_version());

        let in_frames = 480usize;
        let out_frames_a = 480usize;
        let out_frames_b = 441usize;
        let mut in_buf = vec![0.0f32; in_frames * 2];
        let mut rd_a = vec![0.0f32; out_frames_a * 2];
        let mut rd_b = vec![0.0f32; out_frames_b * 2];

        let impulse_frame = 500i64 * in_rate as i64 / 1000;
        let mut sample_in = 0i64;
        let mut sample_out_a = 0i64;
        let mut sample_out_b = 0i64;
        let (mut peak_a_val, mut peak_a_ms) = (0.0f32, -1.0f64);
        let (mut peak_b_val, mut peak_b_ms) = (0.0f32, -1.0f64);

        for _ in 0..150 {
            in_buf.fill(0.0);
            for i in 0..in_frames {
                let d = (sample_in + i as i64 - impulse_frame) as f64;
                if d.abs() <= 4.0 {
                    let v = (-0.5 * d * d / 1.5).exp() as f32;
                    in_buf[i * 2] = v;
                    in_buf[i * 2 + 1] = v;
                }
            }
            sample_in += in_frames as i64;
            buf_a.write_interleaved(&in_buf, in_frames);
            buf_b.write_interleaved(&in_buf, in_frames);

            buf_a.read_resampled(&mut st_a, &mut rd_a, out_frames_a, out_rate_a, 1.0, false, false);
            buf_b.read_resampled(&mut st_b, &mut rd_b, out_frames_b, out_rate_b, 1.0, false, false);

            for i in 0..out_frames_a {
                if rd_a[i * 2] > peak_a_val {
                    peak_a_val = rd_a[i * 2];
                    peak_a_ms = (sample_out_a + i as i64) as f64 * 1000.0 / out_rate_a as f64;
                }
            }
            for i in 0..out_frames_b {
                if rd_b[i * 2] > peak_b_val {
                    peak_b_val = rd_b[i * 2];
                    peak_b_ms = (sample_out_b + i as i64) as f64 * 1000.0 / out_rate_b as f64;
                }
            }
            sample_out_a += out_frames_a as i64;
            sample_out_b += out_frames_b as i64;
        }

        let delta = peak_a_ms - peak_b_ms;
        assert!((delta - 125.0).abs() <= 1.5, "delta={delta:.2} ms (expected 125.0)");
        assert_eq!(buf_a.glitch_count(), 0);
        assert_eq!(buf_b.glitch_count(), 0);
    }

    #[test]
    fn crossfade_has_zero_click_on_delay_jump() {
        let sr = 48000u32;
        let buf = DelayRingBuffer::new();
        buf.reset(sr);
        let mut st = ConsumerState::new(buf.delay_version());

        let blk = 480usize;
        let mut in_buf = vec![0.0f32; blk * 2];
        let mut out_buf = vec![0.0f32; blk * 2];
        let mut n = 0usize;
        let mut prev = 0.0f32;
        let mut max_delta = 0.0f32;

        for step in 0..120 {
            for i in 0..blk {
                let s = 0.5 * (2.0 * PI * 440.0 * (n + i) as f32 / sr as f32).sin();
                in_buf[i * 2] = s;
                in_buf[i * 2 + 1] = s;
            }
            n += blk;
            buf.write_interleaved(&in_buf, blk);

            if step == 40 {
                buf.set_target_delay_ms(180.0);
            }

            buf.read_resampled(&mut st, &mut out_buf, blk, sr, 1.0, false, false);
            if step >= 35 {
                for i in 0..blk {
                    let cur = out_buf[i * 2];
                    max_delta = max_delta.max((cur - prev).abs());
                    prev = cur;
                }
            } else {
                prev = out_buf[(blk - 1) * 2];
            }
        }

        assert!(max_delta < 0.08, "max_delta={max_delta:.4}");
        assert!((buf.actual_delay_ms() - 180.0).abs() < 2.0);
    }

    #[test]
    fn anti_drift_locks_under_100ppm_clock_skew() {
        let sr = 48000u32;
        let buf = DelayRingBuffer::new();
        buf.reset(sr);
        buf.set_target_delay_ms(100.0);
        let mut st = ConsumerState::new(buf.delay_version());

        let in_blk = 480usize;
        let in_buf = vec![0.0f32; in_blk * 2];
        let mut out_buf = vec![0.0f32; 512 * 2];
        let mut rem = 0.0f64;

        for _ in 0..6000 {
            buf.write_interleaved(&in_buf, in_blk);
            rem += in_blk as f64 * 1.0001; // +100 ppm drift
            let out_frames = rem as usize;
            rem -= out_frames as f64;
            buf.read_resampled(&mut st, &mut out_buf, out_frames, sr, 1.0, false, false);
        }

        assert!((buf.actual_delay_ms() - 100.0).abs() < 1.5, "actual={:.2}", buf.actual_delay_ms());
        assert_eq!(buf.glitch_count(), 0);
    }
}
