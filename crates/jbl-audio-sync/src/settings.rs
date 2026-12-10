use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPreset {
    pub name: String,
    pub input_name: Option<String>,
    pub output_a_name: Option<String>,
    pub output_b_name: Option<String>,
    pub relative_offset_ms: f64,
    pub hw_vol_a: f32,
    pub hw_vol_b: f32,
    pub trim_db_a: f32,
    pub trim_db_b: f32,
    pub invert_phase_a: bool,
    pub invert_phase_b: bool,
}

impl SyncPreset {
    pub fn display_label(&self) -> String {
        let off = if self.relative_offset_ms.abs() < 0.5 {
            "0 ms".to_string()
        } else if self.relative_offset_ms > 0.0 {
            format!("Caixa A +{:.0} ms", self.relative_offset_ms)
        } else {
            format!("Caixa B +{:.0} ms", -self.relative_offset_ms)
        };
        format!("{} ({off})", self.name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSyncSettings {
    pub input_device_id: Option<String>,
    pub input_device_name: Option<String>,
    pub output_a_device_id: Option<String>,
    pub output_a_device_name: Option<String>,
    pub output_b_device_id: Option<String>,
    pub output_b_device_name: Option<String>,
    pub relative_offset_ms: f64,
    pub wide_range_1000ms: bool,
    pub trim_db_a: f32,
    pub trim_db_b: f32,
    pub invert_phase_a: bool,
    pub invert_phase_b: bool,
    pub mute_music_during_pulse: bool,
    pub presets: Vec<SyncPreset>,
}

impl Default for AudioSyncSettings {
    fn default() -> Self {
        Self {
            input_device_id: None,
            input_device_name: None,
            output_a_device_id: None,
            output_a_device_name: None,
            output_b_device_id: None,
            output_b_device_name: None,
            relative_offset_ms: 0.0,
            wide_range_1000ms: false,
            trim_db_a: 0.0,
            trim_db_b: 0.0,
            invert_phase_a: false,
            invert_phase_b: false,
            mute_music_during_pulse: true,
            presets: Vec::new(),
        }
    }
}

impl AudioSyncSettings {
    fn appdata_base() -> PathBuf {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn config_path() -> PathBuf {
        Self::appdata_base().join("Auralis").join("audio_sync.json")
    }

    fn legacy_path() -> PathBuf {
        Self::appdata_base().join("JblAudioSync").join("settings.json")
    }

    /// Carrega configuracoes do Auralis; se ainda nao existir, importa automaticamente
    /// do antigo `%AppData%\JblAudioSync\settings.json` para preservar calibracoes e presets!
    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&raw) {
                return parsed;
            }
        }
        let legacy = Self::legacy_path();
        if let Ok(raw) = fs::read_to_string(&legacy) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&raw) {
                parsed.save();
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
