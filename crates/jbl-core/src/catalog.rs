//! Catalogo de produtos JBL Portable com isolamento rigoroso de protocolos.
//!
//! Correcao critica preservada do `product_list_config.json` original da Harman:
//! - JBL Boombox 3 (`0x206D`): SOMENTE PartyBoost (NUNCA Auracast).
//! - JBL Xtreme 4 (`0x20DC`): Dual Protocol (PartyBoost + Auracast, mutuamente exclusivos no firmware).
//! - JBL Flip 7 (`0x2107`): SOMENTE Auracast (`NON_PARTY_BOOST_SUPPORT`, NUNCA PartyBoost).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqEngine {
    /// 3 bandas simples (`AA 6C` / `AA 6E`): Bass, Mid, Treble (-2..+2)
    Simple3Band,
    /// 5 bandas + presets IIR Biquad Q29 (`AA 98` / `AA 97`): Xtreme 4, Charge 5/6, etc.
    Advanced5BandBiquad,
    /// 7 bandas parametricas float32 BE (`AA 98` / `AA 97`): Flip 7, Charge 6, Boombox 4
    Advanced7BandFloat,
    /// Sem suporte EQ conhecido
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireProtocol {
    /// Protocolo Vimicro `0xAA` (Boombox 3, Xtreme 4, Flip 7, Charge 5/6, Pulse 5, etc.)
    VimicroAA,
    /// Protocolo 4 `00 DD` (geracao 2025/2026+: Boombox 4, Xtreme 5, Pulse 6, Grip)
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
    pub ble_only_discovery: bool,
}

pub const KNOWN_PRODUCTS: &[ProductSpec] = &[
    ProductSpec {
        pid: 0x206D,
        model_name: "JBL Boombox 3",
        slug: "boombox3",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false, // BUG FIX OBRIGATORIO: JSON oficial da Harman marcava Auracast por engano!
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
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
        ble_only_discovery: true,
    },
    // Modelos extras comuns da mesma linha (suporte passivo imediato)
    ProductSpec {
        pid: 0x2035,
        model_name: "JBL Charge 5",
        slug: "charge5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x203D,
        model_name: "JBL Flip 6",
        slug: "flip6",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: true,
        supports_auracast: false,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Simple3Band,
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
        ble_only_discovery: false,
    },
    ProductSpec {
        pid: 0x20D9,
        model_name: "JBL Go 4",
        slug: "go4",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x20DA,
        model_name: "JBL Clip 5",
        slug: "clip5",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced5BandBiquad,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x2108,
        model_name: "JBL Charge 6",
        slug: "charge6",
        wire_protocol: WireProtocol::VimicroAA,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        ble_only_discovery: true,
    },
    ProductSpec {
        pid: 0x214E,
        model_name: "JBL Boombox 4",
        slug: "boombox4",
        wire_protocol: WireProtocol::Protocol4,
        supports_partyboost: false,
        supports_auracast: true,
        supports_feedback_tone: true,
        eq_engine: EqEngine::Advanced7BandFloat,
        ble_only_discovery: true,
    },
];

pub fn lookup_product(pid: u16) -> Option<&'static ProductSpec> {
    KNOWN_PRODUCTS.iter().find(|p| p.pid == pid)
}

pub fn color_name(pid: u16, mid: u8) -> &'static str {
    match (pid, mid) {
        (0x206D, 0x00 | 0x01) => "Black",
        (0x206D, 0x08) => "Squad",
        (0x20DC, 0x00 | 0x01) => "Black",
        (0x20DC, 0x03) => "Blue",
        (0x20DC, 0x07) => "Grey",
        (0x20DC, 0x08) => "Squad",
        (0x20DC, 0x12) => "Tomorrowland",
        (0x2107, 0x00 | 0x01) => "Black",
        (0x2107, 0x02) => "Red",
        (0x2107, 0x03) => "Blue",
        (0x2107, 0x04) => "White",
        (0x2107, 0x08) => "Sand",
        (0x2107, 0x10) => "Pink",
        (0x2107, 0x13) => "Squad",
        (0x2107, 0x14) => "Purple",
        (0x2107, 0x18) => "Turquoise",
        (_, 0x00 | 0x01) => "Black",
        (_, 0x02) => "Red/White",
        (_, 0x03) => "Blue",
        (_, 0x08) => "Squad",
        _ => "Unknown",
    }
}
