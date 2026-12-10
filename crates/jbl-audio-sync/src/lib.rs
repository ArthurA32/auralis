//! `jbl-audio-sync` — Motor nativo WASAPI de roteamento multi-caixa com:
//! - Captura Loopback de baixa latencia + Silence Render Client (relogio constante 100 pkt/s)
//! - DelayRingBuffer SPSC lock-free com interpolacao cubica Hermite 4-pontos (48 kHz <-> 44.1 kHz)
//! - Controlador PI Anti-Drift (ASRC) + Crossfade Cosseno Dual-Tap de 15 ms (zero estalos)
//! - Controle de Volume Hardware AVRCP bidirecional (`IAudioEndpointVolume`) + Trim Digital (dB) + Soft-Limiter
//! - Ponte Virtual em 1 clique via `IPolicyConfig::SetEndpointVisibility`
//! - Pulso de Sincronia (Metronomo) integrado para calibracao rapida de ouvido

pub mod devices;
pub mod output;
pub mod policy;
pub mod ring_buffer;
pub mod router;
pub mod settings;

pub use devices::{
    contains_ci, enumerate_snapshot, read_hardware_volume, set_hardware_mute, set_hardware_volume,
    AudioDeviceInfo, DeviceFlow, DeviceSnapshot, HardwareVolumeState,
};
pub use output::{OutputChannelEngine, OutputShared, OutputStatusSnapshot};
pub use policy::set_endpoint_enabled;
pub use router::{RouterTelemetry, SyncAudioRouter};
pub use settings::{AudioSyncSettings, SyncPreset};
