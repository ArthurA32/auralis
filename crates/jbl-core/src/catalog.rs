//! Catalogo oficial completo das 25 caixas JBL Portable com PartyBoost e/ou Auracast,
//! extraido diretamente do `product_list_config.json` da Harman (v6.9.33) com isolamento rigoroso:
//! - Linha PartyBoost-only (`VimicroAA` 0xAA): Flip 5, Pulse 4, Boombox 2, Xtreme 3, Charge 5, Flip 6, Pulse 5, Boombox 3.
//! - Dual Protocol (`VimicroAA` 0xAA): Xtreme 4 (PartyBoost + Auracast).
//! - Linha Auracast-only (`VimicroAA` 0xAA): Go 4 (2 revisoes), Go 4 DUO L/R, Clip 5, Charge 6, Flip 7, Tuner 3.
//! - Geracao 2025/2026+ (`Protocol4` 00 DD + Service Data 0xFDDF): Boombox 4, Xtreme 5, Pulse 6, Clip 6, Grip, Go 5, Charge Essential 3 SE, Flip Essential 3 SE.
//!
//! Correcao critica preservada:
//! - JBL Boombox 3 (`0x206D`): SOMENTE PartyBoost (NUNCA Auracast).
//! - JBL Flip 7 (`0x2107`): SOMENTE Auracast (`NON_PARTY_BOOST_SUPPORT`, NUNCA PartyBoost).

use serde::{Deserialize, Serialize};

pub use crate::catalog_assets::{color_name, speaker_image_path, ALL_SPEAKER_IMAGE_PATHS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqEngine {
    /// 3 bandas simples (`AA 6C` / `AA 6E`): Bass, Mid, Treble (-2..+2)
    Simple3Band,
    /// 5 bandas + presets IIR Biquad Q29 (`AA 98` / `AA 97`): Xtreme 4, Go 4, Clip 5
    Advanced5BandBiquad,
    /// 7 bandas parametricas float32 BE (`AA 98` / `AA 97` ou Protocolo 4 `EQInfo`/`SetEQ`):
    /// Flip 7, Charge 6, Tuner 3, Boombox 4, Xtreme 5, Pulse 6, Clip 6, Grip, Go 5, Essential 3 SE
    Advanced7BandFloat,
    /// Sem suporte EQ (Flip 5, Pulse 4)
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqPresetProfile {
    None,
    Xtreme4,
    Flip7,
    Charge6,
    Tuner3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireProtocol {
    /// Protocolo Vimicro `0xAA` (geracoes PartyBoost + Auracast ate 2025: Boombox 2/3, Xtreme 3/4, Flip 5/6/7, Charge 5/6, Go 4, Clip 5, Pulse 4/5, Tuner 3)
    VimicroAA,
    /// Protocolo 4 `00 DD` + BLE `0xFDDF` Format 6 (geracao 2025/2026+: Boombox 4, Xtreme 5, Pulse 6, Clip 6, Grip, Go 5, Essential 3 SE)
    Protocol4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductSpec {
    pub pid: u16,
    pub model_name: &'static str,
    pub slug: &'static str,
    pub wire_protocol: WireProtocol,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub supports_feedback_tone: bool,
    pub eq_engine: EqEngine,
    pub eq_preset_profile: EqPresetProfile,
    /// No Protocolo 4, Grip / Go 5 / Charge Essential 3 SE / Flip Essential 3 SE usam
    /// `DeviceFeature::SetEQ` (3711) com tabela de 7 indices de ganho e recebem em `CustomEQData` (3710),
    /// enquanto Boombox 4 / Xtreme 5 / Pulse 6 / Clip 6 usam `DeviceFeature::EQInfo` (3586) float32 BE.
    pub p4_uses_grip_eq: bool,
    pub ble_only_discovery: bool,
}

pub const KNOWN_PRODUCTS: &[ProductSpec] = &[
    // =========================================================================
    // 1. CAUXAS DE BANCADA VALIDADAS EM SILICIO REAL (Arthur)
    // =========================================================================
    ProductSpec {
        pid: 0x206D,
        model_name: "JBL Boombox 3",
        slug: "boombox3",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false, // BUG FIX OBRIGATORIO: Boombox 3 NUNCA suporta Auracast!
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x20DC,
        model_name: "JBL Xtreme 4",
        slug: "xtreme4",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: true, // Dual Protocol
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2107,
        model_name: "JBL Flip 7",
        slug: "flip7",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false, // NON_PARTY_BOOST_SUPPORT
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    // =========================================================================
    // 2. LINHA PARTYBOOST-ONLY (Vimicro 0xAA, 0x0057)
    // =========================================================================
    ProductSpec {
        pid: 0x1F31,
        model_name: "JBL Flip 5",
        slug: "flip5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::None,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x1F56,
        model_name: "JBL Pulse 4",
        slug: "pulse4",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::None,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x1F53,
        model_name: "JBL Boombox 2",
        slug: "boombox2",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x202F,
        model_name: "JBL Xtreme 3",
        slug: "xtreme3",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x2040,
        model_name: "JBL Charge 5",
        slug: "charge5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x204F,
        model_name: "JBL Flip 6",
        slug: "flip6",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x2050,
        model_name: "JBL Pulse 5",
        slug: "pulse5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        eq_preset_profile: EqPresetProfile::None,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    // =========================================================================
    // 3. LINHA AURACAST-ONLY (Vimicro 0xAA, 0x0057)
    // =========================================================================
    ProductSpec {
        pid: 0x20E4,
        model_name: "JBL Go 4",
        slug: "go4",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x210A,
        model_name: "JBL Go 4",
        slug: "go4",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x215C,
        model_name: "JBL Go 4 DUO L",
        slug: "go4duol",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2181,
        model_name: "JBL Go 4 DUO R",
        slug: "go4duor",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x20F5,
        model_name: "JBL Clip 5",
        slug: "clip5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        eq_preset_profile: EqPresetProfile::Xtreme4,
        p4_uses_grip_eq: false,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x20E3,
        model_name: "JBL Charge 6",
        slug: "charge6",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Charge6,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x214C,
        model_name: "JBL Tuner 3",
        slug: "tuner3",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Tuner3,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    // =========================================================================
    // 4. GERACAO 2025/2026+ PROTOCOLO 4 (00 DD + Service Data 0xFDDF Format 6)
    // =========================================================================
    ProductSpec {
        pid: 0x214E,
        model_name: "JBL Boombox 4",
        slug: "boombox4",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2169,
        model_name: "JBL Xtreme 5",
        slug: "xtreme5",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x218B,
        model_name: "JBL Pulse 6",
        slug: "pulse6",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x21A2,
        model_name: "JBL Clip 6",
        slug: "clip6",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: false,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2132,
        model_name: "JBL Grip",
        slug: "grip",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: true,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2168,
        model_name: "JBL Go 5",
        slug: "go5",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: true,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x218A,
        model_name: "JBL Charge Essential 3 SE",
        slug: "charge3ess",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Charge6,
        p4_uses_grip_eq: true,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2185,
        model_name: "JBL Flip Essential 3 SE",
        slug: "flip3ess",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        eq_preset_profile: EqPresetProfile::Flip7,
        p4_uses_grip_eq: true,
        ble_only_discovery: true,
    },
];

pub fn lookup_product(pid: u16) -> Option<&'static ProductSpec> {
    KNOWN_PRODUCTS.iter().find(|p| p.pid == pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;

    #[test]
    fn catalog_has_all_25_unique_pids_and_strict_protocol_isolation() {
        assert_eq!(KNOWN_PRODUCTS.len(), 25);
        let mut seen = HashSet::new();
        for p in KNOWN_PRODUCTS {
            assert!(seen.insert(p.pid), "PID duplicado no catalogo: 0x{:04X}", p.pid);
            assert!(
                p.supports_partyboost || p.supports_auracast,
                "{} precisa suportar PartyBoost ou Auracast",
                p.model_name
            );
            if p.wire_protocol == WireProtocol::Protocol4 {
                assert!(!p.supports_partyboost, "Protocolo 4 nunca suporta PartyBoost: {}", p.model_name);
                assert!(p.supports_auracast, "Protocolo 4 deve suportar Auracast: {}", p.model_name);
            }
        }

        // Invariantes criticas das caixas reais de bancada
        let bb3 = lookup_product(0x206D).unwrap();
        assert!(bb3.supports_partyboost);
        assert!(!bb3.supports_auracast);
        assert_eq!(bb3.wire_protocol, WireProtocol::VimicroAA);

        let xt4 = lookup_product(0x20DC).unwrap();
        assert!(xt4.supports_partyboost);
        assert!(xt4.supports_auracast);
        assert_eq!(xt4.wire_protocol, WireProtocol::VimicroAA);

        let f7 = lookup_product(0x2107).unwrap();
        assert!(!f7.supports_partyboost);
        assert!(f7.supports_auracast);
        assert_eq!(f7.wire_protocol, WireProtocol::VimicroAA);

        // PIDs oficiais corrigidos vs legado
        assert_eq!(lookup_product(0x2040).unwrap().model_name, "JBL Charge 5");
        assert_eq!(lookup_product(0x204F).unwrap().model_name, "JBL Flip 6");
        assert_eq!(lookup_product(0x20E4).unwrap().model_name, "JBL Go 4");
        assert_eq!(lookup_product(0x210A).unwrap().model_name, "JBL Go 4");
        assert_eq!(lookup_product(0x20F5).unwrap().model_name, "JBL Clip 5");
        assert_eq!(lookup_product(0x20E3).unwrap().model_name, "JBL Charge 6");

        // Geracao Protocolo 4
        let bb4 = lookup_product(0x214E).unwrap();
        assert_eq!(bb4.wire_protocol, WireProtocol::Protocol4);
        assert!(!bb4.p4_uses_grip_eq);
        let go5 = lookup_product(0x2168).unwrap();
        assert_eq!(go5.wire_protocol, WireProtocol::Protocol4);
        assert!(go5.p4_uses_grip_eq);
    }

    #[test]
    fn every_catalog_speaker_and_asset_exists_on_disk() {
        let ui_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../jbl-desktop/ui");
        assert!(ui_root.exists(), "Diretorio UI nao encontrado: {:?}", ui_root);

        for p in KNOWN_PRODUCTS {
            let default_img = speaker_image_path(p.slug, 0x00);
            assert!(
                default_img.ends_with(".webp"),
                "Modelo {} deveria apontar para foto 3D WebP, mas retornou {}",
                p.model_name,
                default_img
            );
            assert!(
                ui_root.join(default_img).exists(),
                "Arquivo de imagem faltando para {}: {}",
                p.model_name,
                default_img
            );
        }

        assert!(ALL_SPEAKER_IMAGE_PATHS.len() >= 140);
        for rel in ALL_SPEAKER_IMAGE_PATHS {
            assert!(
                ui_root.join(rel).exists(),
                "Asset WebP listado no catalogo nao existe em disco: {}",
                rel
            );
        }
    }
}
