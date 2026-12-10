//! Motores de Equalizador originais da Harman/JBL (sem hacks):
//! 1. `Simple3Band`: Boombox 3 (`0x206D`), Charge 5, Flip 6, Pulse 5 (`AA 6C` / `AA 6E`).
//! 2. `Advanced5BandBiquad`: Xtreme 4 (`0x20DC`), Go 4, Clip 5 (`AA 98` / `AA 97` com Q29 RBJ Biquad).
//! 3. `Advanced7BandFloat`: Flip 7 (`0x2107`), Charge 6 (`AA 98` / `AA 97` com float32 Big-Endian).

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const XTREME4_PRESETS_JSON: &str = include_str!("../../data/xtreme4_preset_eq.json");
pub const FLIP7_PRESETS_JSON: &str = include_str!("../../data/flip7_preset_eq.json");
pub const CHARGE6_PRESETS_JSON: &str = include_str!("../../data/charge6_preset_eq.json");
pub const TUNER3_PRESETS_JSON: &str = include_str!("../../data/tuner3_preset_eq.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqCategory {
    Balance = 0x00,
    BassBoost1 = 0x01,
    BassBoost2 = 0x02,
    Vocal = 0x03,
    Metal = 0x04,
    Classical = 0x05,
    Signature = 0x06,
    Relaxing = 0x07,
    Energetic = 0x08,
    Extreme = 0x09,
    Chill = 0x22, // RESERVED_2 = 34 (usado como CHILL no JSON oficial da Xtreme 4 e Flip 7)
    Custom = 0xC1,
    CustomC2 = 0xC2,
}

impl EqCategory {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x00 => Some(Self::Balance),
            0x01 => Some(Self::BassBoost1),
            0x02 => Some(Self::BassBoost2),
            0x03 => Some(Self::Vocal),
            0x04 => Some(Self::Metal),
            0x05 => Some(Self::Classical),
            0x06 => Some(Self::Signature),
            0x07 => Some(Self::Relaxing),
            0x08 => Some(Self::Energetic),
            0x09 => Some(Self::Extreme),
            0x22 => Some(Self::Chill),
            0xC1 => Some(Self::Custom),
            0xC2 => Some(Self::CustomC2),
            _ => None,
        }
    }

    pub fn from_json_id(s: &str) -> Option<Self> {
        match s {
            "SIGNATURE" => Some(Self::Signature),
            "RESERVED_2" | "CHILL" => Some(Self::Chill),
            "ENERGETIC" => Some(Self::Energetic),
            "VOCAL" => Some(Self::Vocal),
            "CUSTOM" => Some(Self::Custom),
            "CUSTOM_C2" => Some(Self::CustomC2),
            _ => None,
        }
    }
}

/// Estado do Equalizador Simples de 3 bandas (Boombox 3: Bass, Mid, Treble em `-scope..=+scope`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimpleEqState {
    pub scope: i8,
    pub active_category: u8,
    pub bass: i8,
    pub mid: i8,
    pub treble: i8,
}

impl SimpleEqState {
    /// Decodifica o payload de `RET_SIMPLE_EQ (0x6D)` conforme `ReqSimpleEqCommand.parseEQPayload`.
    /// Tolera respostas parciais/truncadas sem panico.
    pub fn parse_ret_payload(payload: &[u8]) -> Option<Self> {
        if payload.len() < 4 {
            return None;
        }
        let scope = payload[0] as i8;
        let active_category = payload[1];
        let mut bass: i8 = 0;
        let mut mid: i8 = 0;
        let mut treble: i8 = 0;

        let mut idx = 2usize;
        while idx + 2 <= payload.len() {
            let cat = payload[idx];
            let num_params = payload[idx + 1] as usize;
            idx += 2;
            let is_target = cat == active_category;
            for _ in 0..num_params {
                if idx + 2 > payload.len() {
                    break;
                }
                let ptype = payload[idx];
                let pval = payload[idx + 1] as i8;
                idx += 2;
                if is_target || active_category == 0x01 {
                    match ptype {
                        1 => bass = pval,
                        2 => mid = pval,
                        3 => treble = pval,
                        _ => {}
                    }
                }
            }
        }

        Some(Self {
            scope,
            active_category,
            bass,
            mid,
            treble,
        })
    }

    /// Monta o payload do comando `SET_SIMPLE_EQ (0x6E)` para Custom 1 (`0xC1`).
    /// Formato de `SetSimpleEqCommand.java`: `[categoryId, 3, 1, bass, 2, mid, 3, treble]`.
    pub fn encode_set_custom(bass: i8, mid: i8, treble: i8) -> Vec<u8> {
        let b = bass.clamp(-2, 2) as u8;
        let m = mid.clamp(-2, 2) as u8;
        let t = treble.clamp(-2, 2) as u8;
        vec![0xC1, 0x03, 0x01, b, 0x02, m, 0x03, t]
    }
}

/// Estado do Equalizador Avancado de 5 bandas (Xtreme 4) lido de `RET_ADVANCE_EQ (0x99)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Advanced5BandEqState {
    pub active_category: u8,
    pub active_name: String,
    pub scope: i8,
    /// 5 bandas custom em dB (`-6..=+6`), tipicamente 125Hz, 250Hz, 1kHz, 2kHz, 4kHz.
    pub custom_bands: Vec<i8>,
}

impl Advanced5BandEqState {
    pub fn parse_ret_payload(payload: &[u8]) -> Option<Self> {
        if payload.len() < 14 {
            return None;
        }
        let active_category = payload[0];
        let active_name = EqCategory::from_byte(active_category)
            .map(|c| format!("{:?}", c))
            .unwrap_or_else(|| format!("0x{:02X}", active_category));
        let count = payload[3] as usize;
        let mut bands = Vec::with_capacity(count);
        let mut idx = 4usize;
        for _ in 0..count {
            if idx + 1 >= payload.len() {
                break;
            }
            bands.push(payload[idx + 1] as i8);
            idx += 2;
        }
        Some(Self {
            active_category,
            active_name,
            scope: 6,
            custom_bands: bands,
        })
    }

    /// Monta o payload de `SET_ADVANCE_EQ (0x97)` para EQ Custom 5 bandas da Xtreme 4.
    /// `SetAdvancedEQCommand.java`: `[activeId=0xC1, 0xC1, scope=6, count=5, 1, b0, 2, b1, ..., 5, b4]`
    pub fn encode_set_custom(bands: &[i8; 5]) -> Vec<u8> {
        let mut out = Vec::with_capacity(14);
        out.push(EqCategory::Custom as u8);
        out.push(EqCategory::Custom as u8);
        out.push(6); // levelScope = ±6
        out.push(5); // 5 bands
        for (i, &g) in bands.iter().enumerate() {
            out.push((i + 1) as u8);
            out.push(g.clamp(-6, 6) as u8);
        }
        out
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetJsonEntry {
    pub category_id: String,
    pub display_name: String,
    pub params: Vec<FilterParamJson>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterParamJson {
    #[serde(rename = "type")]
    pub filter_type: String,
    pub sample_rate: u32,
    pub frequency: f32,
    pub gain: f32,
    pub q_value: f32,
}

impl FilterParamJson {
    pub fn filter_type_byte(&self) -> u8 {
        match self.filter_type.as_str() {
            "PEAKING_EQ" => 0,
            "LOW_SHELF_FILTER" => 1,
            "HIGH_SHELF_FILTER" => 2,
            "LOW_PASS_FILTER" => 3,
            "HIGH_PASS_FILTER" => 4,
            _ => 0,
        }
    }
}

pub fn load_xtreme4_presets() -> Vec<PresetJsonEntry> {
    serde_json::from_str(XTREME4_PRESETS_JSON).unwrap_or_default()
}

pub fn load_flip7_presets() -> Vec<PresetJsonEntry> {
    serde_json::from_str(FLIP7_PRESETS_JSON).unwrap_or_default()
}

pub fn load_charge6_presets() -> Vec<PresetJsonEntry> {
    serde_json::from_str(CHARGE6_PRESETS_JSON).unwrap_or_default()
}

pub fn load_tuner3_presets() -> Vec<PresetJsonEntry> {
    serde_json::from_str(TUNER3_PRESETS_JSON).unwrap_or_default()
}

pub fn load_presets_for_profile(profile: crate::catalog::EqPresetProfile) -> Vec<PresetJsonEntry> {
    match profile {
        crate::catalog::EqPresetProfile::Xtreme4 => load_xtreme4_presets(),
        crate::catalog::EqPresetProfile::Charge6 => load_charge6_presets(),
        crate::catalog::EqPresetProfile::Tuner3 => load_tuner3_presets(),
        crate::catalog::EqPresetProfile::Flip7 | crate::catalog::EqPresetProfile::None => {
            load_flip7_presets()
        }
    }
}

/// Gera coeficientes IIR Biquad em ponto fixo Q29 (int32 little-endian) identicos a
/// `DefaultPresetEQPayload.genFirmwarePayload` para presets da Xtreme 4.
pub fn encode_xtreme4_preset_payload(preset: &PresetJsonEntry) -> Option<Vec<u8>> {
    let cat = EqCategory::from_json_id(&preset.category_id)?;
    let mut coeffs: Vec<i32> = Vec::with_capacity(preset.params.len() * 5);

    for p in &preset.params {
        let k = 1.0_f64 / ((PI * (p.frequency as f64)) / (p.sample_rate as f64)).tan();
        let k2 = k * k;
        let mut v = 10.0_f64.powf((p.gain as f64) * 0.05);
        let mut v_inv = 1.0_f64;
        let mut q = p.q_value as f64;

        let (b0, b1, b2, a0, a1, a2) = match p.filter_type.as_str() {
            "PEAKING_EQ" => {
                if v < 1.0 {
                    q *= v;
                }
                let vk_q = (v * k) / q;
                let k_q = k / q;
                let b0 = 1.0 + vk_q + k2;
                let a0 = 1.0 + k_q + k2;
                let b2 = 1.0 - vk_q + k2;
                let b1 = 2.0 * (1.0 - k2);
                let a2 = k2 + (1.0 - k_q);
                (b0, b1, b2, a0, b1, a2)
            }
            "HIGH_SHELF_FILTER" => {
                if v <= 1.0 {
                    v_inv = 1.0 / v;
                    v = 1.0;
                }
                let vk2 = v * k2;
                let b0 = 1.0 + (v.sqrt() * k) / q + vk2;
                let b1 = 2.0 * (1.0 - vk2);
                let b2 = 1.0 - (v.sqrt() * k) / q + vk2;
                let vik2 = v_inv * k2;
                let a0 = 1.0 + (v_inv.sqrt() * k) / q + vik2;
                let a1 = 2.0 * (1.0 - vik2);
                let a2 = vik2 + (1.0 - (v_inv.sqrt() * k) / q);
                (b0, b1, b2, a0, a1, a2)
            }
            "LOW_SHELF_FILTER" => {
                if v <= 1.0 {
                    v_inv = 1.0 / v;
                    v = 1.0;
                }
                let b0 = ((v.sqrt() * k) / q) + v + k2;
                let b1 = 2.0 * (v - k2);
                let b2 = (v - (v.sqrt() * k) / q) + k2;
                let a0 = v_inv + ((v_inv.sqrt() * k) / q) + k2;
                let a1 = 2.0 * (v_inv - k2);
                let a2 = (v_inv - (v_inv.sqrt() * k) / q) + k2;
                (b0, b1, b2, a0, a1, a2)
            }
            "HIGH_PASS_FILTER" => {
                let k_q = k / q;
                (k2, -2.0 * k2, k2, 1.0 + k_q + k2, 2.0 * (1.0 - k2), 1.0 - k_q + k2)
            }
            "LOW_PASS_FILTER" => {
                let k_q = k / q;
                (1.0, 2.0, 1.0, 1.0 + k_q + k2, 2.0 * (1.0 - k2), k2 + (1.0 - k_q))
            }
            _ => (1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
        };

        let norm = 1.0 / a0;
        let scale = 536_870_912.0_f64; // 2^29 (Q29)
        coeffs.push(((b0 * norm * scale) + 0.5) as i32);
        coeffs.push(((b1 * norm * scale) + 0.5) as i32);
        coeffs.push(((b2 * norm * scale) + 0.5) as i32);
        coeffs.push((((-a1) * norm * scale) + 0.5) as i32);
        coeffs.push((((-a2) * norm * scale) + 0.5) as i32);
    }

    let mut payload = Vec::with_capacity(1 + coeffs.len() * 4);
    payload.push(cat as u8);
    for c in coeffs {
        payload.extend_from_slice(&c.to_le_bytes());
    }
    Some(payload)
}

/// Estado do Equalizador Avancado de 7 bandas parametricas (Flip 7 / Charge 6)
/// decodificado de `RET_ADVANCE_EQ (0x99)` conforme `ReqAdvancedEQCommand` + `CommandProcessor.processC2EQResponse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Advanced7BandEqState {
    pub active_category: u8,
    pub active_name: String,
    pub sample_rate: u32,
    /// 7 ganhos em dB (`-6.0..=+6.0`), tipicamente 125Hz, 250Hz, 500Hz, 1kHz, 2kHz, 4kHz, 8kHz.
    pub custom_gains: Vec<f32>,
    pub frequencies: Vec<f32>,
}

impl Advanced7BandEqState {
    /// Decodifica o payload de `RET_ADVANCE_EQ (0x99)` para modelos 7-bandas `0xAA` (Flip 7).
    /// Layout verificado em `CommandProcessor.processC2EQResponse(r14, r15, isProtocol4 = false)`:
    /// `[0]=activeCat, [1]=innerCat, [2]=bandCount, [3..7]=sampleRate(u32 BE)`,
    /// seguido de `bandCount` blocos de 13 bytes começando em offset 7:
    /// `[+0]=type, [+1..+5]=gain(f32 BE), [+5..+9]=freq(f32 BE), [+9..+13]=q(f32 BE)`.
    pub fn parse_ret_payload(payload: &[u8]) -> Option<Self> {
        if payload.len() < 20 {
            return None;
        }
        let active_category = payload[0];
        let active_name = EqCategory::from_byte(active_category)
            .map(|c| format!("{:?}", c))
            .unwrap_or_else(|| format!("0x{:02X}", active_category));
        let band_count = payload[2] as usize;
        if band_count == 0 || band_count > 16 {
            return None;
        }
        let sample_rate = u32::from_be_bytes([payload[3], payload[4], payload[5], payload[6]]);

        let mut gains = Vec::with_capacity(band_count);
        let mut freqs = Vec::with_capacity(band_count);
        let mut pos = 6usize;
        for _ in 0..band_count {
            if pos + 13 >= payload.len() {
                break;
            }
            let gain = f32::from_be_bytes([
                payload[pos + 2],
                payload[pos + 3],
                payload[pos + 4],
                payload[pos + 5],
            ]);
            let freq = f32::from_be_bytes([
                payload[pos + 6],
                payload[pos + 7],
                payload[pos + 8],
                payload[pos + 9],
            ]);
            let clean_gain = if gain.is_finite() {
                ((gain.clamp(-6.0, 6.0) * 2.0).round()) / 2.0
            } else {
                0.0
            };
            gains.push(clean_gain);
            freqs.push(if freq.is_finite() { freq } else { 0.0 });
            pos += 13;
        }

        if gains.is_empty() {
            return None;
        }

        Some(Self {
            active_category,
            active_name,
            sample_rate,
            custom_gains: gains,
            frequencies: freqs,
        })
    }
}

/// Monta o payload de `SET_ADVANCE_EQ (0x97)` para Flip 7 (7 bandas parametricas float32 BE)
/// conforme `SetAdvancedNewEQCommand.java`.
pub fn encode_flip7_eq_payload(active_cat: EqCategory, params: &[FilterParamJson]) -> Vec<u8> {
    let sample_rate = params.first().map(|p| p.sample_rate).unwrap_or(48000);
    let mut inner = Vec::with_capacity(2 + 4 + params.len() * 13);
    inner.push(active_cat as u8);
    inner.push(params.len() as u8);
    inner.extend_from_slice(&sample_rate.to_be_bytes());
    for p in params {
        inner.push(p.filter_type_byte());
        inner.extend_from_slice(&p.gain.to_be_bytes());
        inner.extend_from_slice(&p.frequency.to_be_bytes());
        inner.extend_from_slice(&p.q_value.to_be_bytes());
    }
    let mut payload = Vec::with_capacity(1 + inner.len());
    payload.push(active_cat as u8);
    payload.extend_from_slice(&inner);
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip7_7band_eq_roundtrip() {
        let mut base = load_flip7_presets()
            .into_iter()
            .find(|p| p.category_id == "SIGNATURE")
            .expect("SIGNATURE preset");
        let target_gains = [3.5_f32, 1.5, -1.0, 0.0, 2.0, -2.5, 4.0];
        for (p, &g) in base.params.iter_mut().zip(target_gains.iter()) {
            p.gain = g;
        }
        let encoded = encode_flip7_eq_payload(EqCategory::CustomC2, &base.params);
        assert_eq!(encoded.len(), 98);

        let parsed = Advanced7BandEqState::parse_ret_payload(&encoded).expect("parsed 7-band");
        assert_eq!(parsed.active_category, EqCategory::CustomC2 as u8);
        assert_eq!(parsed.sample_rate, 48000);
        assert_eq!(parsed.custom_gains, target_gains);
        assert_eq!(
            parsed.frequencies,
            vec![125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0]
        );
    }
}
