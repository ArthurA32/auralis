//! Backend Tauri v2 do Auralis Audio Control para Windows (100% Bluetooth real via `jbl-core`).

mod notifier;
mod updater;

use jbl_core::{
    crc16_mac_u64, list_windows_bt_batteries, lookup_product, parse_mac_str, AaFrame,
    Advanced5BandEqState, Advanced7BandEqState, BatteryReading, BtPeripheralBattery,
    ContinuousBleScanner, DeviceRole, DiscoveredSpeaker, EqEngine, JblSpeakerSession, LinkMode,
    SimpleEqState, SpeakerDevInfo,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::Mutex as TokioMutex;
use tracing::{info, warn};

const BLE_TTL: Duration = Duration::from_secs(180);
const GROUP_MEMBER_TTL: Duration = Duration::from_secs(600);
const GROUP_CMD_GRACE: Duration = Duration::from_secs(12);
const ACTIVE_BATT_POLL_INTERVAL: Duration = Duration::from_secs(60);
const PASSIVE_BATT_PROBE_INTERVAL: Duration = Duration::from_secs(180);
const BATT_CACHE_FRESH_MS: u64 = 15 * 60 * 1000;
const MAX_WIRE_LOGS: usize = 120;

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSpeaker {
    pub ble_mac: String,
    pub classic_mac: Option<String>,
    #[serde(default)]
    pub classic_mac_crc: Option<u16>,
    pub pid: u16,
    pub mid: u8,
    pub name: String,
    pub model_name: String,
    pub slug: String,
    pub color: String,
    pub image_path: String,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub eq_engine: EqEngine,
    pub last_battery_percent: Option<u8>,
    pub last_charging: Option<bool>,
    pub last_firmware: Option<String>,
    #[serde(default)]
    pub last_feedback_tone: Option<bool>,
    #[serde(default)]
    pub last_simple_eq: Option<SimpleEqState>,
    #[serde(default)]
    pub last_adv_eq: Option<Advanced5BandEqState>,
    #[serde(default)]
    pub last_adv7_eq: Option<Advanced7BandEqState>,
    #[serde(default)]
    pub last_battery_ts_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerCardDto {
    pub ble_mac: String,
    pub ble_address_is_random: bool,
    pub classic_mac: Option<String>,
    pub classic_mac_crc: Option<u16>,
    pub pid: u16,
    pub mid: u8,
    pub display_name: String,
    pub model_name: String,
    pub slug: String,
    pub color: String,
    pub image_path: String,
    pub rssi_dbm: i16,
    pub online: bool,
    pub is_ble_connectable: bool,
    pub is_a2dp_connected: bool,
    pub is_gatt_session_open: bool,
    pub role: DeviceRole,
    pub auracast_active: bool,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub eq_engine: EqEngine,
    pub battery_percent: Option<u8>,
    pub battery_charging: Option<bool>,
    pub battery_coarse_3bit: Option<u8>,
    pub firmware: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerDetailDto {
    pub ble_mac: String,
    pub pid: u16,
    pub model_name: String,
    pub slug: String,
    pub color: String,
    pub image_path: String,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub eq_engine: EqEngine,
    pub info: SpeakerDevInfo,
    pub simple_eq: Option<SimpleEqState>,
    pub advanced_eq: Option<Advanced5BandEqState>,
    pub advanced_7band_eq: Option<Advanced7BandEqState>,
    pub gatt_session_open: bool,
    pub group_locked: bool,
    pub online: bool,
    pub is_a2dp_connected: bool,
    pub is_ble_connectable: bool,
    pub auracast_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireLogEntry {
    pub ts_ms: u64,
    pub direction: String, // "INFO" | "TX" | "RX" | "ERR"
    pub target: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub minimize_to_tray: bool,
    pub start_with_windows: bool,
    pub battery_alert_enabled: bool,
    pub battery_alert_threshold: u8,
    pub monitor_other_bt_peripherals: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            minimize_to_tray: true,
            start_with_windows: false,
            battery_alert_enabled: true,
            battery_alert_threshold: 20,
            monitor_other_bt_peripherals: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDto {
    pub speakers: Vec<SpeakerCardDto>,
    pub other_peripherals: Vec<BtPeripheralBattery>,
    pub active_ble_mac: Option<String>,
    pub dismissed_count: usize,
    pub logs: Vec<WireLogEntry>,
}

struct ActiveSession {
    ble_mac: String,
    pid: u16,
    mid: u8,
    session: JblSpeakerSession,
    last_info: SpeakerDevInfo,
    last_simple_eq: Option<SimpleEqState>,
    last_adv_eq: Option<Advanced5BandEqState>,
    last_adv7_eq: Option<Advanced7BandEqState>,
}

#[derive(Debug, Clone)]
struct GroupMemberMemory {
    role: DeviceRole,
    auracast_active: bool,
    confirmed_at: Instant,
    from_command: bool,
}

pub struct AppState {
    scanner: Arc<StdMutex<Option<ContinuousBleScanner>>>,
    active: TokioMutex<Option<ActiveSession>>,
    saved: StdMutex<Vec<SavedSpeaker>>,
    saved_path: PathBuf,
    settings: StdMutex<AppSettings>,
    settings_path: PathBuf,
    toast_seq: AtomicU64,
    other_peripherals: StdMutex<Vec<BtPeripheralBattery>>,
    /// Memoria de caixas atualmente em grupo PartyBoost/Auracast para nao sumirem quando o BLE silencia.
    group_members: StdMutex<HashMap<String, GroupMemberMemory>>,
    /// Controle de frequencia da leitura automatica de bateria direta via BLE GATT por caixa.
    last_batt_probe: StdMutex<HashMap<String, Instant>>,
    /// Ultima leitura de bateria na sessao GATT aberta.
    last_active_batt_poll: StdMutex<Option<Instant>>,
    /// Mapa dispositivo -> ultimo % alertado (histerese anti-spam para notificacoes de bateria baixa).
    alerted_batteries: StdMutex<HashMap<String, u8>>,
    /// Identidades ocultadas manualmente pelo usuario na sessao atual (limpas ao clicar em Restaurar / Atualizar).
    dismissed: StdMutex<HashSet<String>>,
    /// Caminho do binario ja baixado e verificado via SHA-256 aguardando reinicio.
    staged_update: StdMutex<Option<PathBuf>>,
    /// True somente quando o usuario pede "Sair completamente" ou durante reinicio de auto-update.
    quitting: AtomicBool,
    logs: StdMutex<VecDeque<WireLogEntry>>,
}

fn compute_crc_from_classic(classic_mac: Option<&str>) -> Option<u16> {
    classic_mac
        .and_then(parse_mac_str)
        .map(crc16_mac_u64)
        .filter(|&crc| crc != 0)
}

fn canonical_dismiss_key(pid: u16, classic_mac_crc: Option<u16>, classic_mac: Option<&str>, ble_mac: &str) -> String {
    let crc = classic_mac_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(classic_mac));
    if let Some(c) = crc {
        format!("pid:{:04X}:crc:{:04X}", pid, c)
    } else if let Some(cm) = classic_mac {
        format!("classic:{}", cm.to_uppercase())
    } else {
        format!("ble:{}", ble_mac.to_uppercase())
    }
}

fn same_identity(
    pid_a: u16,
    crc_a: Option<u16>,
    classic_a: Option<&str>,
    ble_a: &str,
    pid_b: u16,
    crc_b: Option<u16>,
    classic_b: Option<&str>,
    ble_b: &str,
) -> bool {
    if let (Some(ca), Some(cb)) = (classic_a, classic_b) {
        if !ca.is_empty() && ca.eq_ignore_ascii_case(cb) {
            return true;
        }
    }
    let eff_crc_a = crc_a
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(classic_a));
    let eff_crc_b = crc_b
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(classic_b));
    if pid_a != 0 && pid_a == pid_b {
        if let (Some(ka), Some(kb)) = (eff_crc_a, eff_crc_b) {
            if ka == kb {
                return true;
            }
        }
    }
    !ble_a.is_empty() && ble_a.eq_ignore_ascii_case(ble_b)
}

fn is_generic_name(name: &str, model_name: &str) -> bool {
    let n = name.trim();
    n.is_empty() || n.eq_ignore_ascii_case(model_name.trim())
}

fn merge_saved_into(target: &mut SavedSpeaker, incoming: SavedSpeaker) {
    // Atualiza MAC BLE mais recente (ex: Flip 7 com MAC rotativo)
    if !incoming.ble_mac.is_empty() {
        target.ble_mac = incoming.ble_mac;
    }
    if incoming.classic_mac.is_some() {
        target.classic_mac = incoming.classic_mac;
    }
    let inc_crc = incoming
        .classic_mac_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(target.classic_mac.as_deref()));
    if inc_crc.is_some() {
        target.classic_mac_crc = inc_crc;
    }
    if is_generic_name(&target.name, &target.model_name)
        && !is_generic_name(&incoming.name, &incoming.model_name)
    {
        target.name = incoming.name;
    }
    if incoming.last_battery_percent.is_some() {
        target.last_battery_percent = incoming.last_battery_percent;
        target.last_charging = incoming.last_charging;
        if incoming.last_battery_ts_ms.is_some() {
            target.last_battery_ts_ms = incoming.last_battery_ts_ms;
        }
    }
    if incoming.last_firmware.is_some() {
        target.last_firmware = incoming.last_firmware;
    }
    if incoming.last_feedback_tone.is_some() {
        target.last_feedback_tone = incoming.last_feedback_tone;
    }
    if incoming.last_simple_eq.is_some() {
        target.last_simple_eq = incoming.last_simple_eq;
    }
    if incoming.last_adv_eq.is_some() {
        target.last_adv_eq = incoming.last_adv_eq;
    }
    if incoming.last_adv7_eq.is_some() {
        target.last_adv7_eq = incoming.last_adv7_eq;
    }
    if incoming.pid != 0 {
        target.pid = incoming.pid;
    }
    target.mid = incoming.mid;
    target.color = incoming.color;
    target.image_path = incoming.image_path;
    target.supports_partyboost = incoming.supports_partyboost;
    target.supports_auracast = incoming.supports_auracast;
    target.eq_engine = incoming.eq_engine;
}

fn deduplicate_saved(list: &mut Vec<SavedSpeaker>) -> bool {
    let orig_len = list.len();
    let mut changed = false;
    for sv in list.iter_mut() {
        if sv.classic_mac_crc.unwrap_or(0) == 0 {
            if let Some(crc) = compute_crc_from_classic(sv.classic_mac.as_deref()) {
                sv.classic_mac_crc = Some(crc);
                changed = true;
            }
        }
    }

    let mut unique: Vec<SavedSpeaker> = Vec::with_capacity(orig_len);
    for sv in list.drain(..) {
        if let Some(existing) = unique.iter_mut().find(|u| {
            same_identity(
                u.pid,
                u.classic_mac_crc,
                u.classic_mac.as_deref(),
                &u.ble_mac,
                sv.pid,
                sv.classic_mac_crc,
                sv.classic_mac.as_deref(),
                &sv.ble_mac,
            )
        }) {
            merge_saved_into(existing, sv);
            changed = true;
        } else {
            unique.push(sv);
        }
    }
    *list = unique;
    changed || list.len() != orig_len
}

impl AppState {
    fn new() -> Self {
        let base_dir = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = base_dir.join("Auralis");
        let _ = std::fs::create_dir_all(&dir);
        let saved_path = dir.join("saved_devices.json");
        let settings_path = dir.join("settings.json");

        let mut settings = std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default();
        settings.start_with_windows = notifier::is_autostart_enabled();
        settings.battery_alert_threshold = settings.battery_alert_threshold.clamp(5, 50);

        let legacy_path = base_dir.join("JblPortableWin").join("saved_devices.json");
        let raw_saved = std::fs::read_to_string(&saved_path)
            .or_else(|_| std::fs::read_to_string(&legacy_path))
            .ok();
        let migrated_from_legacy = !saved_path.exists() && legacy_path.exists();
        let mut saved = raw_saved
            .and_then(|s| serde_json::from_str::<Vec<SavedSpeaker>>(&s).ok())
            .unwrap_or_default();

        // Limpa automaticamente duplicatas antigas (ex: Flip 7 com MACs BLE rotacionados),
        // sincroniza caminhos das fotos 3D reais das caixas e migra de JblPortableWin
        let mut img_migrated = false;
        for sv in saved.iter_mut() {
            let expected_img = resolve_speaker_image(&sv.slug, sv.mid);
            if sv.image_path != expected_img {
                sv.image_path = expected_img;
                img_migrated = true;
            }
        }
        if deduplicate_saved(&mut saved) || migrated_from_legacy || img_migrated {
            if let Ok(json) = serde_json::to_string_pretty(&saved) {
                let _ = std::fs::write(&saved_path, json);
            }
        }

        Self {
            scanner: Arc::new(StdMutex::new(None)),
            active: TokioMutex::new(None),
            saved: StdMutex::new(saved),
            saved_path,
            settings: StdMutex::new(settings),
            settings_path,
            toast_seq: AtomicU64::new(0),
            other_peripherals: StdMutex::new(Vec::new()),
            group_members: StdMutex::new(HashMap::new()),
            last_batt_probe: StdMutex::new(HashMap::new()),
            last_active_batt_poll: StdMutex::new(None),
            alerted_batteries: StdMutex::new(HashMap::new()),
            dismissed: StdMutex::new(HashSet::new()),
            staged_update: StdMutex::new(None),
            quitting: AtomicBool::new(false),
            logs: StdMutex::new(VecDeque::with_capacity(MAX_WIRE_LOGS)),
        }
    }

    fn persist_settings_locked(&self, cfg: &AppSettings) {
        if let Ok(json) = serde_json::to_string_pretty(cfg) {
            let _ = std::fs::write(&self.settings_path, json);
        }
    }

    fn push_log(&self, direction: &str, target: &str, message: impl Into<String>) {
        let ts_ms = now_epoch_ms();
        let entry = WireLogEntry {
            ts_ms,
            direction: direction.to_string(),
            target: target.to_string(),
            message: message.into(),
        };
        if let Ok(mut q) = self.logs.lock() {
            if q.len() >= MAX_WIRE_LOGS {
                q.pop_front();
            }
            q.push_back(entry);
        }
    }

    fn persist_saved_locked(&self, list: &[SavedSpeaker]) {
        if let Ok(json) = serde_json::to_string_pretty(list) {
            let _ = std::fs::write(&self.saved_path, json);
        }
    }

    fn upsert_from_discovered(&self, sp: &DiscoveredSpeaker) {
        let spec = lookup_product(sp.adv.pid);
        let eq_engine = spec.map(|s| s.eq_engine).unwrap_or(EqEngine::None);
        let classic_mac = sp.paired_classic.as_ref().map(|p| p.classic_mac.clone());
        let classic_crc = sp
            .adv
            .classic_mac_crc
            .filter(|&c| c != 0)
            .or_else(|| compute_crc_from_classic(classic_mac.as_deref()));
        let best_name = sp
            .paired_classic
            .as_ref()
            .map(|p| p.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                if sp.adv_name.is_empty() {
                    None
                } else {
                    Some(sp.adv_name.clone())
                }
            })
            .unwrap_or_else(|| sp.model_name.clone());

        if let Ok(mut list) = self.saved.lock() {
            if let Some(existing) = list.iter_mut().find(|x| {
                same_identity(
                    x.pid,
                    x.classic_mac_crc,
                    x.classic_mac.as_deref(),
                    &x.ble_mac,
                    sp.adv.pid,
                    classic_crc,
                    classic_mac.as_deref(),
                    &sp.ble_mac,
                )
            }) {
                // Atualiza MAC BLE in-place quando a caixa (ex: Flip 7) gira endereco BLE aleatorio
                existing.ble_mac = sp.ble_mac.clone();
                if is_generic_name(&existing.name, &existing.model_name) {
                    existing.name = best_name;
                }
                if classic_mac.is_some() {
                    existing.classic_mac = classic_mac;
                }
                if classic_crc.is_some() {
                    existing.classic_mac_crc = classic_crc;
                }
                existing.pid = sp.adv.pid;
                existing.mid = sp.adv.mid;
                existing.color = sp.color.clone();
                existing.image_path = resolve_speaker_image(&sp.slug, sp.adv.mid);
                existing.supports_partyboost = sp.supports_partyboost;
                existing.supports_auracast = sp.supports_auracast;
                existing.eq_engine = eq_engine;
            } else {
                list.push(SavedSpeaker {
                    ble_mac: sp.ble_mac.clone(),
                    classic_mac,
                    classic_mac_crc: classic_crc,
                    pid: sp.adv.pid,
                    mid: sp.adv.mid,
                    name: best_name,
                    model_name: sp.model_name.clone(),
                    slug: sp.slug.clone(),
                    color: sp.color.clone(),
                    image_path: resolve_speaker_image(&sp.slug, sp.adv.mid),
                    supports_partyboost: sp.supports_partyboost,
                    supports_auracast: sp.supports_auracast,
                    eq_engine,
                    last_battery_percent: None,
                    last_charging: None,
                    last_firmware: None,
                    last_feedback_tone: None,
                    last_simple_eq: None,
                    last_adv_eq: None,
                    last_adv7_eq: None,
                    last_battery_ts_ms: None,
                });
            }
            deduplicate_saved(&mut list);
            self.persist_saved_locked(&list);
        }
    }

    fn upsert_from_gatt_info(&self, ble_mac: &str, pid: u16, mid: u8, info: &SpeakerDevInfo) {
        let spec = lookup_product(pid);
        let model_name = spec
            .map(|s| s.model_name.to_string())
            .unwrap_or_else(|| format!("JBL 0x{:04X}", pid));
        let slug = spec
            .map(|s| s.slug.to_string())
            .unwrap_or_else(|| format!("pid_{:04x}", pid));
        let color = jbl_core::catalog::color_name(pid, mid).to_string();
        let img = resolve_speaker_image(&slug, mid);
        let classic_crc = compute_crc_from_classic(info.classic_mac.as_deref());

        if let Ok(mut list) = self.saved.lock() {
            if let Some(existing) = list.iter_mut().find(|x| {
                same_identity(
                    x.pid,
                    x.classic_mac_crc,
                    x.classic_mac.as_deref(),
                    &x.ble_mac,
                    pid,
                    classic_crc,
                    info.classic_mac.as_deref(),
                    ble_mac,
                )
            }) {
                existing.ble_mac = ble_mac.to_uppercase();
                if let Some(ref n) = info.name {
                    if !n.is_empty() {
                        existing.name = n.clone();
                    }
                }
                if let Some(ref cm) = info.classic_mac {
                    existing.classic_mac = Some(cm.clone());
                }
                if classic_crc.is_some() {
                    existing.classic_mac_crc = classic_crc;
                }
                if let Some(b) = info.battery {
                    existing.last_battery_percent = Some(b.percent);
                    existing.last_charging = Some(b.charging);
                    existing.last_battery_ts_ms = Some(now_epoch_ms());
                }
                if let Some(ref fw) = info.firmware_version {
                    existing.last_firmware = Some(fw.clone());
                }
                if info.feedback_tone.is_some() {
                    existing.last_feedback_tone = info.feedback_tone;
                }
                existing.pid = pid;
                existing.mid = mid;
                existing.color = color;
                existing.image_path = img;
            } else {
                list.push(SavedSpeaker {
                    ble_mac: ble_mac.to_uppercase(),
                    classic_mac: info.classic_mac.clone(),
                    classic_mac_crc: classic_crc,
                    pid,
                    mid,
                    name: info.name.clone().unwrap_or_else(|| model_name.clone()),
                    model_name,
                    slug,
                    color,
                    image_path: img,
                    supports_partyboost: spec.map(|s| s.supports_partyboost).unwrap_or(true),
                    supports_auracast: spec.map(|s| s.supports_auracast).unwrap_or(false),
                    eq_engine: spec.map(|s| s.eq_engine).unwrap_or(EqEngine::None),
                    last_battery_percent: info.battery.map(|b| b.percent),
                    last_charging: info.battery.map(|b| b.charging),
                    last_firmware: info.firmware_version.clone(),
                    last_feedback_tone: info.feedback_tone,
                    last_simple_eq: None,
                    last_adv_eq: None,
                    last_adv7_eq: None,
                    last_battery_ts_ms: info.battery.map(|_| now_epoch_ms()),
                });
            }
            deduplicate_saved(&mut list);
            self.persist_saved_locked(&list);
        }
    }

    fn persist_eq_and_tone(
        &self,
        ble_mac: &str,
        pid: u16,
        classic_mac: Option<&str>,
        feedback_tone: Option<bool>,
        simple: Option<&SimpleEqState>,
        adv5: Option<&Advanced5BandEqState>,
        adv7: Option<&Advanced7BandEqState>,
    ) {
        let classic_crc = compute_crc_from_classic(classic_mac);
        if let Ok(mut list) = self.saved.lock() {
            if let Some(sv) = list.iter_mut().find(|x| {
                same_identity(
                    x.pid,
                    x.classic_mac_crc,
                    x.classic_mac.as_deref(),
                    &x.ble_mac,
                    pid,
                    classic_crc,
                    classic_mac,
                    ble_mac,
                )
            }) {
                if feedback_tone.is_some() {
                    sv.last_feedback_tone = feedback_tone;
                }
                if let Some(s) = simple {
                    sv.last_simple_eq = Some(s.clone());
                }
                if let Some(a5) = adv5 {
                    sv.last_adv_eq = Some(a5.clone());
                }
                if let Some(a7) = adv7 {
                    sv.last_adv7_eq = Some(a7.clone());
                }
                self.persist_saved_locked(&list);
            }
        }
    }

    fn update_saved_battery(
        &self,
        ble_mac: &str,
        pid: u16,
        classic_mac_crc: Option<u16>,
        classic_mac: Option<&str>,
        bat: BatteryReading,
    ) {
        let eff_crc = classic_mac_crc
            .filter(|&c| c != 0)
            .or_else(|| compute_crc_from_classic(classic_mac));
        if let Ok(mut list) = self.saved.lock() {
            if let Some(sv) = list.iter_mut().find(|x| {
                same_identity(
                    x.pid,
                    x.classic_mac_crc,
                    x.classic_mac.as_deref(),
                    &x.ble_mac,
                    pid,
                    eff_crc,
                    classic_mac,
                    ble_mac,
                )
            }) {
                sv.last_battery_percent = Some(bat.percent);
                sv.last_charging = Some(bat.charging);
                sv.last_battery_ts_ms = Some(now_epoch_ms());
                self.persist_saved_locked(&list);
            }
        }
    }

    fn record_group_state(
        &self,
        key: &str,
        role: DeviceRole,
        auracast_active: bool,
        from_command: bool,
    ) {
        if let Ok(mut map) = self.group_members.lock() {
            if matches!(role, DeviceRole::Master | DeviceRole::Slave) || auracast_active {
                map.insert(
                    key.to_string(),
                    GroupMemberMemory {
                        role,
                        auracast_active,
                        confirmed_at: Instant::now(),
                        from_command,
                    },
                );
            } else if from_command {
                map.remove(key);
            } else if let Some(prev) = map.get(key) {
                // Evita que 1 beacon antigo em voo apague o estado logo apos o usuario ligar o grupo
                if !(prev.from_command && prev.confirmed_at.elapsed() < GROUP_CMD_GRACE) {
                    map.remove(key);
                }
            }
        }
    }

    fn fresh_group_memory(&self, key: &str) -> Option<GroupMemberMemory> {
        let mut map = self.group_members.lock().ok()?;
        if let Some(mem) = map.get(key) {
            if mem.confirmed_at.elapsed() <= GROUP_MEMBER_TTL {
                return Some(mem.clone());
            }
            map.remove(key);
        }
        None
    }

    async fn build_snapshot(&self) -> SnapshotDto {
        let dismissed_set: HashSet<String> = self
            .dismissed
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let dismissed_count = dismissed_set.len();

        let live_raw: Vec<DiscoveredSpeaker> = self
            .scanner
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.snapshot(BLE_TTL)))
            .unwrap_or_default();

        // Filtra caixas ocultadas/excluidas manualmente nesta sessao antes de salvar ou renderizar
        let live_list: Vec<DiscoveredSpeaker> = live_raw
            .into_iter()
            .filter(|sp| {
                let k = canonical_dismiss_key(
                    sp.adv.pid,
                    sp.adv.classic_mac_crc,
                    sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str()),
                    &sp.ble_mac,
                );
                !dismissed_set.contains(&k)
                    && !dismissed_set.contains(&format!("ble:{}", sp.ble_mac.to_uppercase()))
            })
            .collect();

        for sp in &live_list {
            self.upsert_from_discovered(sp);
        }

        let paired_classic = self
            .scanner
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.paired_jbl_classic()))
            .unwrap_or_default();

        let now_ms = now_epoch_ms();
        let active_guard = self.active.lock().await;
        let active_ble_mac = active_guard.as_ref().map(|a| a.ble_mac.clone());
        let active_info = active_guard
            .as_ref()
            .map(|a| (a.ble_mac.clone(), a.pid, a.last_info.clone()));
        drop(active_guard);

        let saved_list = self.saved.lock().map(|g| g.clone()).unwrap_or_default();
        let mut cards: Vec<SpeakerCardDto> = Vec::new();

        // 1) Primeiro, todas as caixas detectadas ao vivo pelo BLE
        for sp in &live_list {
            let spec = lookup_product(sp.adv.pid);
            let live_classic = sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
            let live_crc = sp
                .adv
                .classic_mac_crc
                .filter(|&c| c != 0)
                .or_else(|| compute_crc_from_classic(live_classic));

            let saved_match = saved_list.iter().find(|s| {
                same_identity(
                    s.pid,
                    s.classic_mac_crc,
                    s.classic_mac.as_deref(),
                    &s.ble_mac,
                    sp.adv.pid,
                    live_crc,
                    live_classic,
                    &sp.ble_mac,
                )
            });

            let canon_key = canonical_dismiss_key(
                sp.adv.pid,
                live_crc.or_else(|| saved_match.and_then(|s| s.classic_mac_crc)),
                live_classic.or_else(|| saved_match.and_then(|s| s.classic_mac.as_deref())),
                &sp.ble_mac,
            );

            let is_open = active_info
                .as_ref()
                .map(|(amac, apid, ainfo)| {
                    same_identity(
                        *apid,
                        compute_crc_from_classic(ainfo.classic_mac.as_deref()),
                        ainfo.classic_mac.as_deref(),
                        amac,
                        sp.adv.pid,
                        live_crc,
                        live_classic,
                        &sp.ble_mac,
                    )
                })
                .unwrap_or(false);

            let active_batt: Option<BatteryReading> = if is_open {
                active_info.as_ref().and_then(|(_, _, i)| i.battery)
            } else {
                None
            };
            let active_role = if is_open {
                active_info.as_ref().and_then(|(_, _, i)| i.role)
            } else {
                None
            };

            // Sincroniza memoria de grupo com o anuncio BLE / sessao ativa
            let raw_role = active_role.unwrap_or(sp.adv.role);
            let raw_ac = sp.adv.adv_auracast_active;
            self.record_group_state(&canon_key, raw_role, raw_ac, false);
            let group_mem = self.fresh_group_memory(&canon_key);
            let eff_role = if matches!(raw_role, DeviceRole::Master | DeviceRole::Slave) {
                raw_role
            } else if let Some(ref gm) = group_mem {
                gm.role
            } else {
                raw_role
            };
            let eff_ac = raw_ac || group_mem.as_ref().map(|g| g.auracast_active).unwrap_or(false);

            // Evita exibir bateria antiga congelada de dias atras quando o beacon BLE mostra outro patamar
            let coarse_pct = coarse_3bit_to_percent(sp.adv.battery_coarse_3bit);
            let saved_batt_fresh = saved_match.and_then(|s| {
                let pct = s.last_battery_percent?;
                let age_ok = s
                    .last_battery_ts_ms
                    .map(|ts| now_ms.saturating_sub(ts) <= BATT_CACHE_FRESH_MS)
                    .unwrap_or(false);
                if age_ok || pct.abs_diff(coarse_pct) < 20 {
                    Some((pct, s.last_charging))
                } else {
                    None
                }
            });

            let display_name = saved_match
                .map(|s| s.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| sp.paired_classic.as_ref().map(|p| p.name.clone()))
                .or_else(|| {
                    if !sp.adv_name.is_empty() {
                        Some(sp.adv_name.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| sp.model_name.clone());

            cards.push(SpeakerCardDto {
                ble_mac: sp.ble_mac.clone(),
                ble_address_is_random: sp.ble_address_is_random,
                classic_mac: sp
                    .paired_classic
                    .as_ref()
                    .map(|p| p.classic_mac.clone())
                    .or_else(|| saved_match.and_then(|s| s.classic_mac.clone())),
                classic_mac_crc: live_crc.or_else(|| saved_match.and_then(|s| s.classic_mac_crc)),
                pid: sp.adv.pid,
                mid: sp.adv.mid,
                display_name,
                model_name: sp.model_name.clone(),
                slug: sp.slug.clone(),
                color: sp.color.clone(),
                image_path: resolve_speaker_image(&sp.slug, sp.adv.mid),
                rssi_dbm: sp.rssi_dbm,
                online: true,
                is_ble_connectable: sp.is_ble_connectable || is_open,
                is_a2dp_connected: sp
                    .paired_classic
                    .as_ref()
                    .map(|p| p.is_connected)
                    .unwrap_or(false),
                is_gatt_session_open: is_open,
                role: eff_role,
                auracast_active: eff_ac,
                supports_partyboost: sp.supports_partyboost,
                supports_auracast: sp.supports_auracast,
                eq_engine: spec.map(|s| s.eq_engine).unwrap_or(EqEngine::None),
                battery_percent: active_batt
                    .map(|b| b.percent)
                    .or_else(|| saved_batt_fresh.map(|(p, _)| p)),
                battery_charging: active_batt
                    .map(|b| b.charging)
                    .or_else(|| saved_batt_fresh.and_then(|(_, c)| c)),
                battery_coarse_3bit: Some(sp.adv.battery_coarse_3bit),
                firmware: saved_match.and_then(|s| s.last_firmware.clone()),
            });
        }

        // 2) Depois, caixas salvas em "Meus produtos" (inclui caixas em grupo cujo BLE silenciou temporariamente!)
        for sv in &saved_list {
            if cards.iter().any(|c| {
                same_identity(
                    c.pid,
                    c.classic_mac_crc,
                    c.classic_mac.as_deref(),
                    &c.ble_mac,
                    sv.pid,
                    sv.classic_mac_crc,
                    sv.classic_mac.as_deref(),
                    &sv.ble_mac,
                )
            }) {
                continue;
            }
            let canon_key = canonical_dismiss_key(
                sv.pid,
                sv.classic_mac_crc,
                sv.classic_mac.as_deref(),
                &sv.ble_mac,
            );
            let is_open = active_info
                .as_ref()
                .map(|(amac, apid, ainfo)| {
                    same_identity(
                        *apid,
                        compute_crc_from_classic(ainfo.classic_mac.as_deref()),
                        ainfo.classic_mac.as_deref(),
                        amac,
                        sv.pid,
                        sv.classic_mac_crc,
                        sv.classic_mac.as_deref(),
                        &sv.ble_mac,
                    )
                })
                .unwrap_or(false);
            let is_a2dp = sv
                .classic_mac
                .as_ref()
                .map(|cm| {
                    paired_classic
                        .iter()
                        .any(|p| p.classic_mac.eq_ignore_ascii_case(cm) && p.is_connected)
                })
                .unwrap_or(false);

            let group_mem = self.fresh_group_memory(&canon_key);
            let in_mem_group = group_mem.is_some();
            let active_role = if is_open {
                active_info
                    .as_ref()
                    .and_then(|(_, _, i)| i.role)
                    .unwrap_or(DeviceRole::Normal)
            } else if let Some(ref gm) = group_mem {
                gm.role
            } else {
                DeviceRole::Normal
            };
            let eff_ac = group_mem
                .as_ref()
                .map(|g| g.auracast_active)
                .unwrap_or(false);

            cards.push(SpeakerCardDto {
                ble_mac: sv.ble_mac.clone(),
                ble_address_is_random: true,
                classic_mac: sv.classic_mac.clone(),
                classic_mac_crc: sv.classic_mac_crc,
                pid: sv.pid,
                mid: sv.mid,
                display_name: sv.name.clone(),
                model_name: sv.model_name.clone(),
                slug: sv.slug.clone(),
                color: sv.color.clone(),
                image_path: resolve_speaker_image(&sv.slug, sv.mid),
                rssi_dbm: if in_mem_group || is_a2dp { -65 } else { -100 },
                online: is_open || is_a2dp || in_mem_group,
                is_ble_connectable: is_open,
                is_a2dp_connected: is_a2dp,
                is_gatt_session_open: is_open,
                role: active_role,
                auracast_active: eff_ac,
                supports_partyboost: sv.supports_partyboost,
                supports_auracast: sv.supports_auracast,
                eq_engine: sv.eq_engine,
                battery_percent: sv.last_battery_percent,
                battery_charging: sv.last_charging,
                battery_coarse_3bit: None,
                firmware: sv.last_firmware.clone(),
            });
        }

        // Ordenacao estavel (nao oscila por flutuacao de 1 dBm de RSSI entre duas caixas conectadas!)
        cards.sort_by(|a, b| {
            let a_master = a.role == DeviceRole::Master;
            let b_master = b.role == DeviceRole::Master;
            let a_group = matches!(a.role, DeviceRole::Master | DeviceRole::Slave) || a.auracast_active;
            let b_group = matches!(b.role, DeviceRole::Master | DeviceRole::Slave) || b.auracast_active;
            b_master
                .cmp(&a_master)
                .then(b_group.cmp(&a_group))
                .then(b.is_a2dp_connected.cmp(&a.is_a2dp_connected))
                .then(b.is_gatt_session_open.cmp(&a.is_gatt_session_open))
                .then(b.online.cmp(&a.online))
                .then(a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
        });

        let logs = self
            .logs
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default();

        let monitor_others = self
            .settings
            .lock()
            .map(|s| s.monitor_other_bt_peripherals)
            .unwrap_or(true);
        let other_peripherals: Vec<BtPeripheralBattery> = if monitor_others {
            self.other_peripherals
                .lock()
                .map(|list| {
                    list.iter()
                        .filter(|p| {
                            !cards.iter().any(|c| {
                                p.mac
                                    .as_deref()
                                    .zip(c.classic_mac.as_deref())
                                    .map(|(a, b)| a.eq_ignore_ascii_case(b))
                                    .unwrap_or(false)
                                    || p.name.eq_ignore_ascii_case(&c.display_name)
                            })
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        SnapshotDto {
            speakers: cards,
            other_peripherals,
            active_ble_mac,
            dismissed_count,
            logs,
        }
    }
}

fn coarse_3bit_to_percent(b3: u8) -> u8 {
    match b3.min(7) {
        0 => 5,
        1 => 15,
        2 => 30,
        3 => 45,
        4 => 60,
        5 => 75,
        6 => 90,
        _ => 100,
    }
}

fn resolve_speaker_image(slug: &str, mid: u8) -> String {
    match (slug, mid) {
        ("boombox3", 0x08) => "assets/speakers/boombox3/08_camo.png".to_string(),
        ("boombox3", _) => "assets/speakers/boombox3/00_black.png".to_string(),
        ("xtreme4", 0x03) => "assets/speakers/xtreme4/03_blue.png".to_string(),
        ("xtreme4", 0x08 | 0x13) => "assets/speakers/xtreme4/13_camo.png".to_string(),
        ("xtreme4", 0x12) => "assets/speakers/xtreme4/12_tml.png".to_string(),
        ("xtreme4", _) => "assets/speakers/xtreme4/01_black.png".to_string(),
        ("flip7", 0x02) => "assets/speakers/flip7/02_red.png".to_string(),
        ("flip7", 0x03) => "assets/speakers/flip7/03_blue.png".to_string(),
        ("flip7", 0x04) => "assets/speakers/flip7/04_white.png".to_string(),
        ("flip7", 0x08) => "assets/speakers/flip7/08_sand.png".to_string(),
        ("flip7", 0x10) => "assets/speakers/flip7/10_pink.png".to_string(),
        ("flip7", 0x12) => "assets/speakers/flip7/12_tomorrowland.png".to_string(),
        ("flip7", 0x13) => "assets/speakers/flip7/13_camo.png".to_string(),
        ("flip7", 0x14) => "assets/speakers/flip7/14_purple.png".to_string(),
        ("flip7", 0x18) => "assets/speakers/flip7/18_turquoise.png".to_string(),
        ("flip7", _) => "assets/speakers/flip7/01_black.png".to_string(),
        _ => "assets/speakers/generic.svg".to_string(),
    }
}

fn format_frames_hex(frames: &[AaFrame]) -> String {
    if frames.is_empty() {
        return "(sem resposta)".to_string();
    }
    frames
        .iter()
        .map(|f| {
            f.raw
                .iter()
                .map(|b| format!("{:02x}", b))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn find_known_meta(state: &AppState, ble_mac: &str) -> (String, bool, Option<u16>, u8, Option<String>, Option<u16>) {
    let saved_entry = state.saved.lock().ok().and_then(|list| {
        list.iter()
            .find(|s| s.ble_mac.eq_ignore_ascii_case(ble_mac))
            .cloned()
    });

    if let Ok(guard) = state.scanner.lock() {
        if let Some(ref sc) = *guard {
            let snap = sc.snapshot(BLE_TTL);
            if let Some(sp) = snap.iter().find(|sp| {
                sp.ble_mac.eq_ignore_ascii_case(ble_mac)
                    || saved_entry
                        .as_ref()
                        .map(|sv| {
                            same_identity(
                                sv.pid,
                                sv.classic_mac_crc,
                                sv.classic_mac.as_deref(),
                                &sv.ble_mac,
                                sp.adv.pid,
                                sp.adv.classic_mac_crc,
                                sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str()),
                                &sp.ble_mac,
                            )
                        })
                        .unwrap_or(false)
            }) {
                let classic = sp
                    .paired_classic
                    .as_ref()
                    .map(|p| p.classic_mac.clone())
                    .or_else(|| saved_entry.as_ref().and_then(|s| s.classic_mac.clone()));
                let crc = sp
                    .adv
                    .classic_mac_crc
                    .filter(|&c| c != 0)
                    .or_else(|| saved_entry.as_ref().and_then(|s| s.classic_mac_crc));
                return (
                    sp.ble_mac.clone(),
                    sp.ble_address_is_random,
                    Some(sp.adv.pid),
                    sp.adv.mid,
                    classic,
                    crc,
                );
            }
        }
    }

    if let Some(sv) = saved_entry {
        return (
            sv.ble_mac,
            true,
            Some(sv.pid),
            sv.mid,
            sv.classic_mac,
            sv.classic_mac_crc,
        );
    }

    (ble_mac.to_uppercase(), true, None, 0x01, None, None)
}

fn build_detail_dto(state: &AppState, active: &ActiveSession) -> SpeakerDetailDto {
    let spec = lookup_product(active.pid);
    let model_name = spec
        .map(|s| s.model_name.to_string())
        .unwrap_or_else(|| format!("JBL 0x{:04X}", active.pid));
    let slug = spec
        .map(|s| s.slug.to_string())
        .unwrap_or_else(|| format!("pid_{:04x}", active.pid));
    let color = jbl_core::catalog::color_name(active.pid, active.mid).to_string();

    let (is_a2dp, auracast_active) = state
        .scanner
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.snapshot(BLE_TTL)))
        .and_then(|list| {
            list.into_iter().find(|sp| {
                same_identity(
                    active.pid,
                    compute_crc_from_classic(active.last_info.classic_mac.as_deref()),
                    active.last_info.classic_mac.as_deref(),
                    &active.ble_mac,
                    sp.adv.pid,
                    sp.adv.classic_mac_crc,
                    sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str()),
                    &sp.ble_mac,
                )
            })
        })
        .map(|sp| {
            (
                sp.paired_classic
                    .as_ref()
                    .map(|p| p.is_connected)
                    .unwrap_or(false),
                sp.adv.adv_auracast_active,
            )
        })
        .unwrap_or((false, false));

    SpeakerDetailDto {
        ble_mac: active.ble_mac.clone(),
        pid: active.pid,
        model_name,
        slug: slug.clone(),
        color,
        image_path: resolve_speaker_image(&slug, active.mid),
        supports_partyboost: spec.map(|s| s.supports_partyboost).unwrap_or(true),
        supports_auracast: spec.map(|s| s.supports_auracast).unwrap_or(false),
        eq_engine: spec.map(|s| s.eq_engine).unwrap_or(EqEngine::None),
        info: active.last_info.clone(),
        simple_eq: active.last_simple_eq.clone(),
        advanced_eq: active.last_adv_eq.clone(),
        advanced_7band_eq: active.last_adv7_eq.clone(),
        gatt_session_open: true,
        group_locked: false,
        online: true,
        is_a2dp_connected: is_a2dp,
        is_ble_connectable: true,
        auracast_active,
    }
}

async fn build_readonly_detail_dto(state: &AppState, ble_mac: &str) -> Result<SpeakerDetailDto, String> {
    let snap = state.build_snapshot().await;
    let card = snap
        .speakers
        .into_iter()
        .find(|c| c.ble_mac.eq_ignore_ascii_case(ble_mac))
        .ok_or_else(|| format!("Caixa {ble_mac} não encontrada na lista atual."))?;

    let saved_match = state.saved.lock().ok().and_then(|list| {
        list.iter()
            .find(|s| {
                same_identity(
                    s.pid,
                    s.classic_mac_crc,
                    s.classic_mac.as_deref(),
                    &s.ble_mac,
                    card.pid,
                    card.classic_mac_crc,
                    card.classic_mac.as_deref(),
                    &card.ble_mac,
                )
            })
            .cloned()
    });

    let battery = card
        .battery_percent
        .or_else(|| card.battery_coarse_3bit.map(coarse_3bit_to_percent))
        .map(|pct| BatteryReading {
            percent: pct,
            charging: card.battery_charging.unwrap_or(false),
            raw_byte: pct,
        });

    let info = SpeakerDevInfo {
        pid: Some(card.pid),
        mid: Some(card.mid),
        name: Some(card.display_name.clone()),
        classic_mac: card.classic_mac.clone(),
        battery,
        firmware_version: card.firmware.clone(),
        feedback_tone: saved_match.as_ref().and_then(|s| s.last_feedback_tone),
        role: Some(card.role),
        ..Default::default()
    };

    let in_group =
        matches!(card.role, DeviceRole::Master | DeviceRole::Slave) || card.auracast_active;

    Ok(SpeakerDetailDto {
        ble_mac: card.ble_mac,
        pid: card.pid,
        model_name: card.model_name,
        slug: card.slug,
        color: card.color,
        image_path: card.image_path,
        supports_partyboost: card.supports_partyboost,
        supports_auracast: card.supports_auracast,
        eq_engine: card.eq_engine,
        info,
        simple_eq: saved_match.as_ref().and_then(|s| s.last_simple_eq.clone()),
        advanced_eq: saved_match.as_ref().and_then(|s| s.last_adv_eq.clone()),
        advanced_7band_eq: saved_match.as_ref().and_then(|s| s.last_adv7_eq.clone()),
        gatt_session_open: false,
        group_locked: in_group && !card.is_ble_connectable,
        online: card.online,
        is_a2dp_connected: card.is_a2dp_connected,
        is_ble_connectable: card.is_ble_connectable,
        auracast_active: card.auracast_active,
    })
}

async fn ensure_active_session<'a>(
    state: &'a AppState,
    ble_mac: &str,
) -> Result<tokio::sync::MutexGuard<'a, Option<ActiveSession>>, String> {
    let (resolved_mac, is_random, known_pid, mid, known_classic, known_crc) =
        find_known_meta(state, ble_mac);

    let mut guard = state.active.lock().await;
    if let Some(ref act) = *guard {
        let same_spk = act.ble_mac.eq_ignore_ascii_case(ble_mac)
            || act.ble_mac.eq_ignore_ascii_case(&resolved_mac)
            || same_identity(
                act.pid,
                compute_crc_from_classic(act.last_info.classic_mac.as_deref()),
                act.last_info.classic_mac.as_deref(),
                &act.ble_mac,
                known_pid.unwrap_or(0),
                known_crc,
                known_classic.as_deref(),
                &resolved_mac,
            );
        if same_spk {
            if act.session.is_connected() {
                return Ok(guard);
            }
            state.push_log(
                "INFO",
                &act.ble_mac,
                "Sessao BLE antiga caiu no radio — reconectando automaticamente...",
            );
        }
    }

    // Fecha sessao anterior explicitamente antes de abrir outra
    if let Some(old) = guard.take() {
        state.push_log("INFO", &old.ble_mac, "Fechando sessao GATT anterior");
        old.session.close();
    }

    let addr =
        parse_mac_str(&resolved_mac).ok_or_else(|| format!("MAC BLE invalido: {}", resolved_mac))?;

    state.push_log(
        "INFO",
        &resolved_mac,
        format!(
            "Abrindo conexao BLE GATT (PID={:?})...",
            known_pid.map(|p| format!("0x{:04X}", p))
        ),
    );

    let mut session = JblSpeakerSession::connect(addr, is_random, known_pid)
        .await
        .map_err(|e| {
            state.push_log("ERR", &resolved_mac, format!("Falha GATT: {e}"));
            format!("{e}")
        })?;

    let info = session.read_full_info().await.map_err(|e| {
        state.push_log("ERR", &resolved_mac, format!("Falha read_full_info: {e}"));
        format!("{e}")
    })?;

    let resolved_pid = info.pid.or(known_pid).unwrap_or(0);
    let resolved_mid = info.mid.unwrap_or(mid);
    let eq_engine = lookup_product(resolved_pid)
        .map(|s| s.eq_engine)
        .unwrap_or(EqEngine::None);

    let mut simple_eq = None;
    let mut adv_eq = None;
    let mut adv7_eq = None;
    match eq_engine {
        EqEngine::Simple3Band => {
            if let Ok((st, frames)) = session.read_simple_eq().await {
                state.push_log(
                    "RX",
                    &resolved_mac,
                    format!("SimpleEQ: {}", format_frames_hex(&frames)),
                );
                simple_eq = st;
            }
        }
        EqEngine::Advanced5BandBiquad => {
            if let Ok((st, frames)) = session.read_advanced_eq().await {
                state.push_log(
                    "RX",
                    &resolved_mac,
                    format!("AdvEQ 5B: {}", format_frames_hex(&frames)),
                );
                adv_eq = st;
            }
        }
        EqEngine::Advanced7BandFloat => {
            if let Ok((st, frames)) = session.read_flip7_eq().await {
                state.push_log(
                    "RX",
                    &resolved_mac,
                    format!("AdvEQ 7B: {}", format_frames_hex(&frames)),
                );
                adv7_eq = st;
            }
        }
        EqEngine::None => {}
    }

    state.upsert_from_gatt_info(&resolved_mac, resolved_pid, resolved_mid, &info);
    state.persist_eq_and_tone(
        &resolved_mac,
        resolved_pid,
        info.classic_mac.as_deref().or(known_classic.as_deref()),
        info.feedback_tone,
        simple_eq.as_ref(),
        adv_eq.as_ref(),
        adv7_eq.as_ref(),
    );
    if let Some(role) = info.role {
        let ckey = canonical_dismiss_key(
            resolved_pid,
            known_crc,
            info.classic_mac.as_deref().or(known_classic.as_deref()),
            &resolved_mac,
        );
        state.record_group_state(&ckey, role, false, false);
    }

    state.push_log(
        "RX",
        &resolved_mac,
        format!(
            "Conectado: {} | Bat={:?} | FW={:?} | Role={:?}",
            info.name.as_deref().unwrap_or("-"),
            info.battery.map(|b| format!("{}%{}", b.percent, if b.charging { " ⚡" } else { "" })),
            info.firmware_version,
            info.role
        ),
    );

    if let Ok(mut lp) = state.last_active_batt_poll.lock() {
        *lp = Some(Instant::now());
    }

    *guard = Some(ActiveSession {
        ble_mac: resolved_mac.to_uppercase(),
        pid: resolved_pid,
        mid: resolved_mid,
        session,
        last_info: info,
        last_simple_eq: simple_eq,
        last_adv_eq: adv_eq,
        last_adv7_eq: adv7_eq,
    });

    Ok(guard)
}

#[tauri::command]
async fn get_speakers_snapshot(state: State<'_, AppState>) -> Result<SnapshotDto, String> {
    Ok(state.build_snapshot().await)
}

#[tauri::command]
async fn connect_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
) -> Result<SpeakerDetailDto, String> {
    let guard = ensure_active_session(&state, &ble_mac).await?;
    let dto = build_detail_dto(&state, guard.as_ref().unwrap());
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

/// Abre o painel da caixa a partir de "Minhas Caixas" MESMO quando ela está bloqueada em grupo:
/// - Se o BLE estiver disponível/conectável, abre a sessão GATT ao vivo com controle completo;
/// - Se o firmware bloquear novas conexões BLE em grupo (ex.: Xtreme 4 em PartyBoost/Auracast),
///   abre o painel em modo visualização com a última equalização lida + botões de controle de grupo.
#[tauri::command]
async fn open_speaker_panel(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
) -> Result<SpeakerDetailDto, String> {
    let snap = state.build_snapshot().await;
    let card_opt = snap
        .speakers
        .iter()
        .find(|c| c.ble_mac.eq_ignore_ascii_case(&ble_mac))
        .cloned();

    let should_try_gatt = card_opt
        .as_ref()
        .map(|c| c.is_gatt_session_open || (c.online && c.is_ble_connectable))
        .unwrap_or(true);

    if should_try_gatt {
        match ensure_active_session(&state, &ble_mac).await {
            Ok(guard) => {
                let dto = build_detail_dto(&state, guard.as_ref().unwrap());
                drop(guard);
                let _ = app.emit("speakers-updated", ());
                return Ok(dto);
            }
            Err(e) => {
                state.push_log(
                    "INFO",
                    &ble_mac,
                    format!("Abrindo em modo visualizacao (BLE indisponivel no momento: {e})"),
                );
            }
        }
    }

    let dto = build_readonly_detail_dto(&state, &ble_mac).await?;
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn refresh_active_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<SpeakerDetailDto>, String> {
    let mut guard = state.active.lock().await;
    let Some(ref mut act) = *guard else {
        return Ok(None);
    };
    let info = act
        .session
        .read_full_info()
        .await
        .map_err(|e| format!("{e}"))?;
    act.last_info = info.clone();
    let eq_engine = lookup_product(act.pid)
        .map(|s| s.eq_engine)
        .unwrap_or(EqEngine::None);
    match eq_engine {
        EqEngine::Simple3Band => {
            if let Ok((st, _)) = act.session.read_simple_eq().await {
                act.last_simple_eq = st;
            }
        }
        EqEngine::Advanced5BandBiquad => {
            if let Ok((st, _)) = act.session.read_advanced_eq().await {
                act.last_adv_eq = st;
            }
        }
        EqEngine::Advanced7BandFloat => {
            if let Ok((st, _)) = act.session.read_flip7_eq().await {
                act.last_adv7_eq = st;
            }
        }
        EqEngine::None => {}
    }
    state.upsert_from_gatt_info(&act.ble_mac, act.pid, act.mid, &info);
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        info.classic_mac.as_deref(),
        info.feedback_tone,
        act.last_simple_eq.as_ref(),
        act.last_adv_eq.as_ref(),
        act.last_adv7_eq.as_ref(),
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(Some(dto))
}

#[tauri::command]
async fn disconnect_active_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut guard = state.active.lock().await;
    if let Some(old) = guard.take() {
        state.push_log("INFO", &old.ble_mac, "Sessao BLE GATT fechada pelo usuario");
        old.session.close();
    }
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(())
}

#[tauri::command]
async fn set_feedback_tone(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    enabled: bool,
) -> Result<SpeakerDetailDto, String> {
    let mut guard = ensure_active_session(&state, &ble_mac).await?;
    let act = guard.as_mut().unwrap();
    state.push_log(
        "TX",
        &act.ble_mac,
        format!("AA 67 01 {:02x} (Sons de aviso {})", if enabled { 1 } else { 0 }, if enabled { "ON" } else { "OFF" }),
    );
    let frames = act
        .session
        .set_feedback_tone(enabled)
        .await
        .map_err(|e| {
            state.push_log("ERR", &act.ble_mac, format!("{e}"));
            format!("{e}")
        })?;
    state.push_log("RX", &act.ble_mac, format_frames_hex(&frames));
    if let Ok(confirmed) = act.session.read_feedback_tone().await {
        act.last_info.feedback_tone = Some(confirmed);
    } else {
        act.last_info.feedback_tone = Some(enabled);
    }
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        act.last_info.classic_mac.as_deref(),
        act.last_info.feedback_tone,
        None,
        None,
        None,
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

fn extract_role_from_frames(frames: &[AaFrame], fallback_mode: LinkMode) -> DeviceRole {
    for f in frames.iter().rev() {
        if f.cmd == 0x16 && !f.payload.is_empty() {
            return DeviceRole::from_byte(f.payload[0]);
        }
        if f.cmd == 0x6B && !f.payload.is_empty() {
            return match f.payload[0] {
                0 => DeviceRole::Normal,
                1 => DeviceRole::Master,
                2 => DeviceRole::Slave,
                _ => match fallback_mode {
                    LinkMode::Off => DeviceRole::Normal,
                    _ => DeviceRole::Master,
                },
            };
        }
    }
    match fallback_mode {
        LinkMode::Off => DeviceRole::Normal,
        LinkMode::PartyBoost | LinkMode::Auracast => DeviceRole::Master,
    }
}

/// Se duas caixas PartyBoost acabarem ambas como `Master` isoladas (ex.: Boombox 3 + Xtreme 4),
/// reinicia automaticamente o PartyBoost (`OFF -> 900ms -> PartyBoost`) na outra caixa acessível
/// para que elas se enxerguem e sincronizem o áudio sem o usuário precisar desligar/religar manualmente.
async fn try_auto_resync_conflicting_master(state: &AppState, triggered_key: &str) {
    let snap = state.build_snapshot().await;
    let other_master = snap.speakers.into_iter().find(|c| {
        let k = canonical_dismiss_key(c.pid, c.classic_mac_crc, c.classic_mac.as_deref(), &c.ble_mac);
        k != triggered_key
            && c.online
            && c.supports_partyboost
            && !c.auracast_active
            && c.role == DeviceRole::Master
            && (c.is_gatt_session_open || c.is_ble_connectable)
    });

    let Some(target) = other_master else {
        return;
    };

    state.push_log(
        "INFO",
        &target.ble_mac,
        format!(
            "Conflito Master+Master detectado — reiniciando PartyBoost automaticamente em {} para sincronizar...",
            target.display_name
        ),
    );

    // Tenta pela sessao ativa aberta se for a mesma caixa, ou via sessao BLE temporaria
    {
        let mut ag = state.active.lock().await;
        if let Some(ref mut act) = *ag {
            if act.ble_mac.eq_ignore_ascii_case(&target.ble_mac) && act.session.is_connected() {
                if let Ok(rf) = act.session.resync_link_mode(LinkMode::PartyBoost).await {
                    let new_role = extract_role_from_frames(&rf, LinkMode::PartyBoost);
                    act.last_info.role = Some(new_role);
                    let tk = canonical_dismiss_key(
                        target.pid,
                        target.classic_mac_crc,
                        target.classic_mac.as_deref(),
                        &target.ble_mac,
                    );
                    state.record_group_state(&tk, new_role, false, true);
                    state.push_log(
                        "RX",
                        &target.ble_mac,
                        format!("Auto-resync concluido (Role={:?}): {}", new_role, format_frames_hex(&rf)),
                    );
                }
                return;
            }
        }
    }

    if let Some(addr) = parse_mac_str(&target.ble_mac) {
        if let Ok(mut tmp) =
            JblSpeakerSession::connect(addr, target.ble_address_is_random, Some(target.pid)).await
        {
            if let Ok(rf) = tmp.resync_link_mode(LinkMode::PartyBoost).await {
                let new_role = extract_role_from_frames(&rf, LinkMode::PartyBoost);
                let tk = canonical_dismiss_key(
                    target.pid,
                    target.classic_mac_crc,
                    target.classic_mac.as_deref(),
                    &target.ble_mac,
                );
                state.record_group_state(&tk, new_role, false, true);
                state.push_log(
                    "RX",
                    &target.ble_mac,
                    format!("Auto-resync BLE concluido (Role={:?}): {}", new_role, format_frames_hex(&rf)),
                );
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            tmp.close();
        }
    }
}

#[tauri::command]
async fn set_link_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    mode: String,
    is_secondary: bool,
) -> Result<String, String> {
    let link_mode = match mode.to_lowercase().as_str() {
        "off" => LinkMode::Off,
        "partyboost" | "pb" => LinkMode::PartyBoost,
        "auracast" | "ac" => LinkMode::Auracast,
        other => return Err(format!("Modo invalido: {}", other)),
    };

    let (resolved_mac, is_random, known_pid, _, known_classic, known_crc) =
        find_known_meta(&state, &ble_mac);
    let canon_key = canonical_dismiss_key(
        known_pid.unwrap_or(0),
        known_crc,
        known_classic.as_deref(),
        &resolved_mac,
    );

    if !is_secondary {
        // Caixa PRINCIPAL: usa e MANTEM a sessao BLE persistente aberta (validado ao vivo na Boombox 3!)
        // Se a sessao ativa falhar (zumbi), fecha, reconecta limpo 1x e reenvia automaticamente!
        let mut frames_opt: Option<Vec<AaFrame>> = None;
        let mut last_err = String::new();

        for pass in 1..=2u8 {
            let mut guard = match ensure_active_session(&state, &resolved_mac).await {
                Ok(g) => g,
                Err(e) => {
                    last_err = e;
                    break;
                }
            };
            let act = guard.as_mut().unwrap();
            state.push_log(
                "TX",
                &act.ble_mac,
                format!(
                    "AA 6A 01 {:02x} ({:?} na principal, tentativa {})",
                    link_mode.wire_byte(),
                    link_mode,
                    pass
                ),
            );
            match act.session.set_link_mode(link_mode).await {
                Ok(frames) => {
                    let rx_str = format_frames_hex(&frames);
                    state.push_log("RX", &act.ble_mac, &rx_str);
                    let new_role = extract_role_from_frames(&frames, link_mode);
                    act.last_info.role = Some(new_role);
                    state.record_group_state(
                        &canon_key,
                        new_role,
                        link_mode == LinkMode::Auracast,
                        true,
                    );
                    frames_opt = Some(frames);
                    drop(guard);
                    break;
                }
                Err(e) => {
                    last_err = format!("{e}");
                    state.push_log("ERR", &act.ble_mac, format!("Tentativa {pass} falhou: {e}"));
                    if pass == 1 {
                        if let Some(dead) = guard.take() {
                            dead.session.close();
                        }
                        drop(guard);
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                }
            }
        }

        let Some(frames) = frames_opt else {
            return Err(last_err);
        };

        let new_role = extract_role_from_frames(&frames, link_mode);
        if link_mode == LinkMode::PartyBoost && new_role == DeviceRole::Master {
            try_auto_resync_conflicting_master(&state, &canon_key).await;
        }

        let _ = app.emit("speakers-updated", ());
        return Ok(format_frames_hex(&frames));
    }

    // Caixa SECUNDARIA / PROXIMA ("Adicionar colunas"):
    // Espelha PartyBoostViewModel.kt: abre BLE temporario -> settle -> AA 6A 01 <mode> (com ACK+retry) -> AA 17 00 -> flush -> fecha BLE!
    let addr =
        parse_mac_str(&resolved_mac).ok_or_else(|| format!("MAC invalido: {}", resolved_mac))?;

    state.push_log(
        "TX",
        &resolved_mac,
        format!(
            "Adicionando caixa proxima em {:?} (BLE temporario -> AA 6A 01 {:02x} -> fechar)",
            link_mode,
            link_mode.wire_byte()
        ),
    );

    let mut temp_session = JblSpeakerSession::connect(addr, is_random, known_pid)
        .await
        .map_err(|e| {
            state.push_log("ERR", &resolved_mac, format!("Falha BLE secundaria: {e}"));
            format!("{e}")
        })?;

    let res = temp_session.set_link_mode(link_mode).await;
    // Aguarda flush completo no adaptador BLE do Windows antes de fechar handles COM
    tokio::time::sleep(Duration::from_millis(300)).await;
    temp_session.close();

    let frames = res.map_err(|e| {
        state.push_log("ERR", &resolved_mac, format!("Erro SetLinkMode secundaria: {e}"));
        format!("{e}")
    })?;

    let new_role = match link_mode {
        LinkMode::Off => DeviceRole::Normal,
        LinkMode::PartyBoost | LinkMode::Auracast => {
            let parsed = extract_role_from_frames(&frames, link_mode);
            if parsed == DeviceRole::Normal {
                DeviceRole::Slave
            } else {
                parsed
            }
        }
    };
    state.record_group_state(&canon_key, new_role, link_mode == LinkMode::Auracast, true);

    let rx_str = format_frames_hex(&frames);
    state.push_log(
        "RX",
        &resolved_mac,
        format!("Secundaria sincronizada (Role={:?}) e BLE liberado: {}", new_role, rx_str),
    );

    if link_mode == LinkMode::PartyBoost && new_role == DeviceRole::Master {
        try_auto_resync_conflicting_master(&state, &canon_key).await;
    }

    let _ = app.emit("speakers-updated", ());
    Ok(rx_str)
}

/// Reinicia o enlace de uma caixa (OFF -> pausa 900ms -> PartyBoost/Auracast) com 1 clique.
/// Resolve diretamente o caso em que Boombox 3 + Xtreme 4 estão ambas em PartyBoost mas não se conectam.
#[tauri::command]
async fn resync_partyboost_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    mode: String,
) -> Result<String, String> {
    let link_mode = match mode.to_lowercase().as_str() {
        "auracast" | "ac" => LinkMode::Auracast,
        _ => LinkMode::PartyBoost,
    };

    let (resolved_mac, is_random, known_pid, _, known_classic, known_crc) =
        find_known_meta(&state, &ble_mac);
    let canon_key = canonical_dismiss_key(
        known_pid.unwrap_or(0),
        known_crc,
        known_classic.as_deref(),
        &resolved_mac,
    );

    state.push_log(
        "TX",
        &resolved_mac,
        format!("Reiniciando {:?} (OFF -> 900ms -> ON) para resincronizar grupo...", link_mode),
    );

    // Se a caixa ja esta na sessao ativa conectada, usa ela; senao abre sessao ativa limpa
    let frames = {
        let mut guard = ensure_active_session(&state, &resolved_mac).await;
        match guard {
            Ok(ref mut g) => {
                let act = g.as_mut().unwrap();
                let rf = act
                    .session
                    .resync_link_mode(link_mode)
                    .await
                    .map_err(|e| format!("{e}"))?;
                let new_role = extract_role_from_frames(&rf, link_mode);
                act.last_info.role = Some(new_role);
                state.record_group_state(&canon_key, new_role, link_mode == LinkMode::Auracast, true);
                rf
            }
            Err(_) => {
                // Fallback temporario direto
                let addr = parse_mac_str(&resolved_mac)
                    .ok_or_else(|| format!("MAC invalido: {}", resolved_mac))?;
                let mut tmp = JblSpeakerSession::connect(addr, is_random, known_pid)
                    .await
                    .map_err(|e| format!("{e}"))?;
                let rf = tmp
                    .resync_link_mode(link_mode)
                    .await
                    .map_err(|e| format!("{e}"));
                tokio::time::sleep(Duration::from_millis(250)).await;
                tmp.close();
                let rf = rf?;
                let new_role = extract_role_from_frames(&rf, link_mode);
                state.record_group_state(&canon_key, new_role, link_mode == LinkMode::Auracast, true);
                rf
            }
        }
    };

    let rx_str = format_frames_hex(&frames);
    state.push_log("RX", &resolved_mac, format!("Resync concluido: {}", rx_str));
    let _ = app.emit("speakers-updated", ());
    Ok(rx_str)
}

#[tauri::command]
async fn set_simple_eq(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    bass: i8,
    mid: i8,
    treble: i8,
) -> Result<SpeakerDetailDto, String> {
    let mut guard = ensure_active_session(&state, &ble_mac).await?;
    let act = guard.as_mut().unwrap();
    state.push_log(
        "TX",
        &act.ble_mac,
        format!("AA 6E (SimpleEQ 3B: Bass={bass}, Mid={mid}, Treble={treble})"),
    );
    let frames = act
        .session
        .set_simple_eq(bass, mid, treble)
        .await
        .map_err(|e| {
            state.push_log("ERR", &act.ble_mac, format!("{e}"));
            format!("{e}")
        })?;
    state.push_log("RX", &act.ble_mac, format_frames_hex(&frames));
    act.last_simple_eq = Some(SimpleEqState {
        scope: 2,
        active_category: 0xC1,
        bass: bass.clamp(-2, 2),
        mid: mid.clamp(-2, 2),
        treble: treble.clamp(-2, 2),
    });
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        act.last_info.classic_mac.as_deref(),
        None,
        act.last_simple_eq.as_ref(),
        None,
        None,
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn set_5band_eq(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    bands: [i8; 5],
) -> Result<SpeakerDetailDto, String> {
    let mut guard = ensure_active_session(&state, &ble_mac).await?;
    let act = guard.as_mut().unwrap();
    state.push_log("TX", &act.ble_mac, format!("AA 97 (5-Band Custom: {:?})", bands));
    let frames = act
        .session
        .set_xtreme4_custom_eq(bands)
        .await
        .map_err(|e| {
            state.push_log("ERR", &act.ble_mac, format!("{e}"));
            format!("{e}")
        })?;
    state.push_log("RX", &act.ble_mac, format_frames_hex(&frames));
    act.last_adv_eq = Some(Advanced5BandEqState {
        active_category: 0xC1,
        active_name: "Custom".to_string(),
        scope: 6,
        custom_bands: bands.to_vec(),
    });
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        act.last_info.classic_mac.as_deref(),
        None,
        None,
        act.last_adv_eq.as_ref(),
        None,
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn set_7band_eq(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    gains: [f32; 7],
) -> Result<SpeakerDetailDto, String> {
    let mut guard = ensure_active_session(&state, &ble_mac).await?;
    let act = guard.as_mut().unwrap();
    state.push_log("TX", &act.ble_mac, format!("AA 97 (7-Band Flip7: {:?})", gains));
    let frames = act
        .session
        .set_flip7_custom_eq(gains)
        .await
        .map_err(|e| {
            state.push_log("ERR", &act.ble_mac, format!("{e}"));
            format!("{e}")
        })?;
    state.push_log("RX", &act.ble_mac, format_frames_hex(&frames));
    act.last_adv7_eq = Some(Advanced7BandEqState {
        active_category: 0xC2,
        active_name: "CustomC2".to_string(),
        sample_rate: 48000,
        custom_gains: gains.to_vec(),
        frequencies: vec![125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0],
    });
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        act.last_info.classic_mac.as_deref(),
        None,
        None,
        None,
        act.last_adv7_eq.as_ref(),
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn set_preset_eq(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    preset: String,
) -> Result<SpeakerDetailDto, String> {
    let mut guard = ensure_active_session(&state, &ble_mac).await?;
    let act = guard.as_mut().unwrap();
    state.push_log("TX", &act.ble_mac, format!("Preset EQ '{}'", preset));
    let frames = act
        .session
        .set_preset_eq(&preset)
        .await
        .map_err(|e| {
            state.push_log("ERR", &act.ble_mac, format!("{e}"));
            format!("{e}")
        })?;
    state.push_log("RX", &act.ble_mac, format_frames_hex(&frames));
    let eq_engine = lookup_product(act.pid)
        .map(|s| s.eq_engine)
        .unwrap_or(EqEngine::None);
    match eq_engine {
        EqEngine::Advanced5BandBiquad => {
            if let Ok((st, _)) = act.session.read_advanced_eq().await {
                if st.is_some() {
                    act.last_adv_eq = st;
                }
            }
        }
        EqEngine::Advanced7BandFloat => {
            if let Ok((st, _)) = act.session.read_flip7_eq().await {
                if st.is_some() {
                    act.last_adv7_eq = st;
                }
            }
        }
        _ => {}
    }
    state.persist_eq_and_tone(
        &act.ble_mac,
        act.pid,
        act.last_info.classic_mac.as_deref(),
        None,
        act.last_simple_eq.as_ref(),
        act.last_adv_eq.as_ref(),
        act.last_adv7_eq.as_ref(),
    );
    let dto = build_detail_dto(&state, act);
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn remove_saved_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
    classic_mac: Option<String>,
    pid: Option<u16>,
    classic_mac_crc: Option<u16>,
) -> Result<(), String> {
    let target_pid = pid.unwrap_or(0);
    let target_crc = classic_mac_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(classic_mac.as_deref()));

    // 1) Fecha sessao GATT se for a caixa removida
    {
        let mut active_guard = state.active.lock().await;
        if let Some(ref act) = *active_guard {
            let matches_active = same_identity(
                act.pid,
                compute_crc_from_classic(act.last_info.classic_mac.as_deref()),
                act.last_info.classic_mac.as_deref(),
                &act.ble_mac,
                target_pid,
                target_crc,
                classic_mac.as_deref(),
                &ble_mac,
            );
            if matches_active {
                if let Some(old) = active_guard.take() {
                    state.push_log("INFO", &old.ble_mac, "Sessao BLE encerrada ao excluir caixa");
                    old.session.close();
                }
            }
        }
    }

    // 2) Remove de saved_devices.json (todas as entradas que batam com a mesma caixa fisica)
    let mut resolved_pid = target_pid;
    let mut resolved_crc = target_crc;
    let mut resolved_classic = classic_mac.clone();
    if let Ok(mut list) = state.saved.lock() {
        for s in list.iter() {
            if same_identity(
                s.pid,
                s.classic_mac_crc,
                s.classic_mac.as_deref(),
                &s.ble_mac,
                target_pid,
                target_crc,
                classic_mac.as_deref(),
                &ble_mac,
            ) {
                if resolved_pid == 0 {
                    resolved_pid = s.pid;
                }
                if resolved_crc.is_none() {
                    resolved_crc = s.classic_mac_crc;
                }
                if resolved_classic.is_none() {
                    resolved_classic = s.classic_mac.clone();
                }
            }
        }
        list.retain(|s| {
            !same_identity(
                s.pid,
                s.classic_mac_crc,
                s.classic_mac.as_deref(),
                &s.ble_mac,
                resolved_pid,
                resolved_crc,
                resolved_classic.as_deref(),
                &ble_mac,
            )
        });
        state.persist_saved_locked(&list);
    }

    // 3) Remove do cache em memoria do scanner BLE continuo
    if let Ok(guard) = state.scanner.lock() {
        if let Some(ref sc) = *guard {
            sc.remove_speaker(
                &ble_mac,
                resolved_classic.as_deref(),
                if resolved_pid != 0 {
                    Some(resolved_pid)
                } else {
                    None
                },
                resolved_crc,
            );
        }
    }

    // 4) Oculta na sessao atual para nao reaparecer imediatamente no proximo beacon BLE (limpo ao clicar em Restaurar / Atualizar)
    if let Ok(mut dismissed) = state.dismissed.lock() {
        let key = canonical_dismiss_key(
            resolved_pid,
            resolved_crc,
            resolved_classic.as_deref(),
            &ble_mac,
        );
        dismissed.insert(key);
    }

    state.push_log("INFO", &ble_mac, "Caixa removida de Meus produtos");
    let _ = app.emit("speakers-updated", ());
    Ok(())
}

#[tauri::command]
async fn restore_dismissed_speakers(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut dismissed) = state.dismissed.lock() {
        dismissed.clear();
    }
    state.push_log("INFO", "BLE", "Lista de caixas ocultadas limpa — redescobrindo via BLE");
    let _ = app.emit("speakers-updated", ());
    Ok(())
}

#[tauri::command]
fn get_app_version() -> updater::AppVersionInfo {
    updater::get_app_version_info()
}

#[tauri::command]
async fn check_for_updates(state: State<'_, AppState>) -> Result<updater::UpdateCheckResult, String> {
    let res = updater::check_latest_release().await;
    match &res {
        Ok(r) if r.update_available => {
            state.push_log(
                "INFO",
                "UPDATE",
                format!(
                    "Nova versão disponível no GitHub: v{} (atual v{})",
                    r.latest_version, r.current_version
                ),
            );
        }
        Ok(r) => {
            state.push_log(
                "INFO",
                "UPDATE",
                format!("Auralis v{} já está atualizado", r.current_version),
            );
        }
        Err(e) => {
            state.push_log("ERR", "UPDATE", format!("Falha ao verificar atualizações: {e}"));
        }
    }
    res
}

#[tauri::command]
async fn download_update(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
    download_url: String,
    sha256_url: Option<String>,
) -> Result<String, String> {
    state.push_log(
        "INFO",
        "UPDATE",
        format!("Baixando instalador oficial Auralis v{version} via GitHub Releases..."),
    );
    let app_emit = app.clone();
    let (installer_path, sha) = updater::download_installer_update(
        &version,
        &download_url,
        sha256_url.as_deref(),
        move |ev| {
            let _ = app_emit.emit("update-progress", ev);
        },
    )
    .await
    .map_err(|e| {
        state.push_log("ERR", "UPDATE", &e);
        e
    })?;

    if let Ok(mut guard) = state.staged_update.lock() {
        *guard = Some(installer_path);
    }
    state.push_log(
        "INFO",
        "UPDATE",
        format!(
            "Instalador baixado em %TEMP% e verificado via SHA-256 ({}...)",
            &sha[..12]
        ),
    );
    Ok(sha)
}

#[tauri::command]
async fn apply_update_and_restart(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let installer_path = state
        .staged_update
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .ok_or_else(|| "Nenhum instalador de atualização pronto em %TEMP%.".to_string())?;

    // Fecha scanner e sessão BLE com segurança antes de disparar o instalador (/UPDATE /AUTO_RESTART)
    if let Ok(mut sc) = state.scanner.lock() {
        if let Some(s) = sc.take() {
            s.stop();
        }
    }
    {
        let mut active_guard = state.active.lock().await;
        if let Some(old_sess) = active_guard.take() {
            old_sess.session.close();
        }
    }

    state.push_log(
        "INFO",
        "UPDATE",
        "Disparando instalador silencioso (/UPDATE /AUTO_RESTART) e encerrando Auralis...",
    );
    updater::spawn_installer_update(&installer_path)?;
    state.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn get_app_settings(state: State<'_, AppState>) -> AppSettings {
    let mut cfg = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    cfg.start_with_windows = notifier::is_autostart_enabled();
    cfg
}

#[tauri::command]
fn update_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.battery_alert_threshold = settings.battery_alert_threshold.clamp(5, 50);
    notifier::set_autostart_enabled(settings.start_with_windows)?;
    if let Ok(mut guard) = state.settings.lock() {
        *guard = settings.clone();
        state.persist_settings_locked(&guard);
    }
    // Reseta histerese caso o usuario mude o limite para que avalie o novo patamar imediatamente
    if let Ok(mut alerted) = state.alerted_batteries.lock() {
        alerted.clear();
    }
    state.push_log(
        "INFO",
        "CONFIG",
        format!(
            "Configurações salvas (Bandeja={}, AutoStart={}, Alerta={} em {}%, OutrosBT={})",
            settings.minimize_to_tray,
            settings.start_with_windows,
            settings.battery_alert_enabled,
            settings.battery_alert_threshold,
            settings.monitor_other_bt_peripherals
        ),
    );
    let _ = app.emit("speakers-updated", ());
    Ok(settings)
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn pick_sample_device_name(state: &AppState) -> String {
    state
        .other_peripherals
        .lock()
        .ok()
        .and_then(|v| v.first().map(|p| p.name.clone()))
        .or_else(|| {
            state
                .saved
                .lock()
                .ok()
                .and_then(|v| v.first().map(|s| s.name.clone()))
        })
        .unwrap_or_else(|| "JBL Boombox 3".to_string())
}

/// Exibe o popup flutuante próprio do Auralis no canto inferior direito (estilo notificação Windows),
/// acima da barra de tarefas, sem roubar foco e com som discreto (`MessageBeep`).
/// Destrói seu WebView2 automaticamente após fechar para devolver a RAM ao modo bandeja (~6 MB).
async fn show_app_toast(
    app: &AppHandle,
    device_name: &str,
    percent: u8,
    is_test: bool,
) -> Result<(), String> {
    let st = app.state::<AppState>();
    let seq = st.toast_seq.fetch_add(1, Ordering::SeqCst) + 1;

    if let Some(old) = app.get_webview_window("toast") {
        let _ = old.destroy();
        for _ in 0..25 {
            if app.get_webview_window("toast").is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }

    const TOAST_W: f64 = 396.0;
    const TOAST_H: f64 = 132.0;
    const MARGIN_R: f64 = 6.0;
    const MARGIN_B: f64 = 4.0;

    let pos_calc = app.primary_monitor().ok().flatten().map(|mon| {
        let wa = mon.work_area();
        let scale = mon.scale_factor().max(1.0);
        let w_phys = (TOAST_W * scale).round() as i32;
        let h_phys = (TOAST_H * scale).round() as i32;
        let mr_phys = (MARGIN_R * scale).round() as i32;
        let mb_phys = (MARGIN_B * scale).round() as i32;
        let x_phys = wa.position.x + wa.size.width as i32 - w_phys - mr_phys;
        let y_phys = wa.position.y + wa.size.height as i32 - h_phys - mb_phys;
        (x_phys, y_phys, (x_phys as f64) / scale, (y_phys as f64) / scale)
    });

    let url = format!(
        "toast.html?name={}&pct={percent}&test={}",
        url_encode_query(device_name),
        if is_test { 1 } else { 0 }
    );

    let mut builder = WebviewWindowBuilder::new(app, "toast", WebviewUrl::App(url.into()))
        .title("Auralis Alerta")
        .inner_size(TOAST_W, TOAST_H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .resizable(false)
        .visible(true);

    if let Some((_, _, x_log, y_log)) = pos_calc {
        builder = builder.position(x_log, y_log);
    }

    let win = builder
        .build()
        .map_err(|e| format!("Falha ao criar popup de notificação do Auralis: {e}"))?;

    if let Some((x_phys, y_phys, _, _)) = pos_calc {
        let _ = win.set_position(tauri::PhysicalPosition::new(x_phys, y_phys));
    }

    notifier::play_alert_chime();

    // Failsafe em Rust: garante limpeza de memória mesmo se o hover ficar preso ou o JS não fechar
    let app_close = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let st2 = app_close.state::<AppState>();
        if st2.toast_seq.load(Ordering::SeqCst) == seq {
            if let Some(w) = app_close.get_webview_window("toast") {
                let _ = w.destroy();
            }
        }
    });

    Ok(())
}

#[tauri::command]
async fn dismiss_toast(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        if let Some(win) = app_clone.get_webview_window("toast") {
            let _ = win.destroy();
        }
    });
    Ok(())
}

#[tauri::command]
async fn open_from_toast(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        if let Some(win) = app_clone.get_webview_window("toast") {
            let _ = win.destroy();
        }
        open_or_focus_main_window(&app_clone);
    });
    Ok(())
}

#[tauri::command]
async fn test_battery_notification(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let threshold = state
        .settings
        .lock()
        .map(|s| s.battery_alert_threshold)
        .unwrap_or(20);
    let sample_name = pick_sample_device_name(&state);
    show_app_toast(&app, &sample_name, threshold, true).await?;
    state.push_log(
        "INFO",
        "ALERTA",
        format!("Popup de teste exibido no canto inferior direito ({sample_name} em {threshold}%)"),
    );
    Ok(())
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        // Fecha o WebView2 por completo para liberar ~45 MB de RAM e manter apenas o daemon Rust (~6 MB)
        let _ = win.close();
    }
    Ok(())
}

/// Cria (ou traz para frente) a janela principal do Auralis sob demanda.
/// Quando fechada para a bandeja, o WebView2 é destruído e o processo fica em ~6-10 MB de RAM.
fn open_or_focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    match WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Auralis")
        .inner_size(1160.0, 760.0)
        .min_inner_size(940.0, 640.0)
        .resizable(true)
        .center()
        .background_color(tauri::window::Color(0x10, 0x11, 0x13, 0xFF))
        .build()
    {
        Ok(win) => {
            let app_on_close = app.clone();
            win.on_window_event(move |ev| {
                if let tauri::WindowEvent::CloseRequested { .. } = ev {
                    let st = app_on_close.state::<AppState>();
                    let min_to_tray = st
                        .settings
                        .lock()
                        .map(|s| s.minimize_to_tray)
                        .unwrap_or(true);
                    if !min_to_tray {
                        st.quitting.store(true, Ordering::SeqCst);
                    } else {
                        info!("Janela fechada para a bandeja — WebView2 encerrado para economia máxima de RAM");
                    }
                }
            });
            let _ = win.set_focus();
        }
        Err(e) => warn!("Falha ao abrir janela principal: {e}"),
    }
}

async fn evaluate_battery_alert(
    app: &AppHandle,
    state: &AppState,
    key: &str,
    device_name: &str,
    percent: u8,
    charging: bool,
    threshold: u8,
) {
    if charging {
        if let Ok(mut map) = state.alerted_batteries.lock() {
            map.remove(key);
        }
        return;
    }

    if percent >= threshold.saturating_add(5) {
        if let Ok(mut map) = state.alerted_batteries.lock() {
            map.remove(key);
        }
        return;
    }

    if percent <= threshold {
        let should_fire = if let Ok(mut map) = state.alerted_batteries.lock() {
            match map.get(key).copied() {
                None => {
                    map.insert(key.to_string(), percent);
                    true
                }
                // Re-alerta apenas se cair para nível crítico (<= 10%) após alerta inicial > 10%
                Some(prev) if percent <= 10 && prev > 10 => {
                    map.insert(key.to_string(), percent);
                    true
                }
                _ => false,
            }
        } else {
            false
        };

        if should_fire {
            if let Err(e) = show_app_toast(app, device_name, percent, false).await {
                warn!("Falha ao exibir popup de bateria baixa: {e}");
                state.push_log("ERR", "ALERTA", format!("Falha popup: {e}"));
            } else {
                state.push_log(
                    "INFO",
                    "ALERTA",
                    format!("Popup de bateria baixa exibido: {device_name} ({percent}%)"),
                );
            }
        }
    }
}

pub fn run() {
    updater::cleanup_old_binary();

    let start_minimized = std::env::args().any(|a| a == "--minimized");

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let state = AppState::new();
    let scanner_ref = Arc::clone(&state.scanner);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_or_focus_main_window(app);
        }))
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let handle_bg = handle.clone();
            let handle_upd = handle.clone();
            let handle_bat = handle.clone();
            let scanner_bg = Arc::clone(&scanner_ref);

            // 1) Ícone na Bandeja do Windows (System Tray)
            let open_item = MenuItemBuilder::with_id("open", "Abrir Auralis").build(app)?;
            let test_item =
                MenuItemBuilder::with_id("test_alert", "Testar alerta de bateria").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Sair completamente").build(app)?;
            let tray_menu = MenuBuilder::new(app)
                .items(&[&open_item, &test_item, &quit_item])
                .build()?;

            let tray_icon = tauri::image::Image::from_bytes(notifier::EMBEDDED_ICON_PNG)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;

            TrayIconBuilder::with_id("auralis-tray")
                .icon(tray_icon)
                .tooltip("Auralis — Monitor Bluetooth em segundo plano")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app_h, ev| match ev.id().as_ref() {
                    "open" => open_or_focus_main_window(app_h),
                    "test_alert" => {
                        let app_t = app_h.clone();
                        tauri::async_runtime::spawn(async move {
                            let st = app_t.state::<AppState>();
                            let threshold = st
                                .settings
                                .lock()
                                .map(|s| s.battery_alert_threshold)
                                .unwrap_or(20);
                            let sample_name = pick_sample_device_name(&st);
                            let _ = show_app_toast(&app_t, &sample_name, threshold, true).await;
                        });
                    }
                    "quit" => {
                        let st = app_h.state::<AppState>();
                        st.quitting.store(true, Ordering::SeqCst);
                        app_h.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        open_or_focus_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            // Abre a janela normalmente, exceto se iniciado com --minimized pelo Windows Startup
            if !start_minimized {
                open_or_focus_main_window(&handle);
            } else {
                info!("Auralis iniciado minimizado na bandeja (modo economia máxima de RAM)");
            }

            // 2) Scanner WinRT BLE em thread MTA dedicada
            std::thread::spawn(move || {
                let emit_handle = handle_bg.clone();
                match ContinuousBleScanner::start(move || {
                    if emit_handle.get_webview_window("main").is_some() {
                        let _ = emit_handle.emit("speakers-updated", ());
                    }
                }) {
                    Ok(scanner) => {
                        if let Ok(mut g) = scanner_bg.lock() {
                            *g = Some(scanner);
                        }
                        let st = handle_bg.state::<AppState>();
                        st.push_log(
                            "INFO",
                            "BLE",
                            "Scanner BLE continuo (0x0057, TTL 180s) iniciado no adaptador Windows",
                        );
                        info!("Scanner BLE continuo iniciado");
                        if handle_bg.get_webview_window("main").is_some() {
                            let _ = handle_bg.emit("speakers-updated", ());
                        }
                    }
                    Err(e) => {
                        warn!("Falha ao iniciar scanner BLE continuo: {e}");
                        let st = handle_bg.state::<AppState>();
                        st.push_log("ERR", "BLE", format!("Falha ao iniciar scanner BLE: {e}"));
                    }
                }
            });

            // 3) Monitor ultraleve de bateria em segundo plano (Caixas JBL + Fones/Periféricos BT do Windows)
            tauri::async_runtime::spawn(async move {
                // Carrega periféricos BT imediatamente para exibir na UI sem atraso
                {
                    let st = handle_bat.state::<AppState>();
                    let initial = tokio::task::spawn_blocking(list_windows_bt_batteries)
                        .await
                        .unwrap_or_default();
                    if let Ok(mut guard) = st.other_peripherals.lock() {
                        *guard = initial;
                    }
                    if handle_bat.get_webview_window("main").is_some() {
                        let _ = handle_bat.emit("speakers-updated", ());
                    }
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
                let mut tick = tokio::time::interval(Duration::from_secs(20));
                loop {
                    tick.tick().await;
                    let st = handle_bat.state::<AppState>();
                    let cfg = st.settings.lock().map(|s| s.clone()).unwrap_or_default();

                    // Lê baterias SOMENTE de periféricos Bluetooth realmente conectados no Windows (< 2 ms)
                    let bt_others = if cfg.monitor_other_bt_peripherals {
                        tokio::task::spawn_blocking(list_windows_bt_batteries)
                            .await
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };

                    if let Ok(mut guard) = st.other_peripherals.lock() {
                        *guard = bt_others.clone();
                    }

                    // Limpa histerese de periféricos BT que desconectaram (para re-alertar quando voltarem)
                    {
                        let active_bt_keys: HashSet<String> = bt_others
                            .iter()
                            .map(|p| {
                                format!(
                                    "bt:{}",
                                    p.mac
                                        .as_deref()
                                        .unwrap_or(&p.name)
                                        .to_ascii_uppercase()
                                )
                            })
                            .collect();
                        if let Ok(mut alerted) = st.alerted_batteries.lock() {
                            alerted.retain(|k, _| !k.starts_with("bt:") || active_bt_keys.contains(k));
                        }
                    }

                    // Poll leve de bateria real na sessao GATT aberta (a cada 60s, apenas 5 bytes AA 13 02 00 44)
                    let should_poll_active = st
                        .last_active_batt_poll
                        .lock()
                        .ok()
                        .and_then(|g| *g)
                        .map(|t| t.elapsed() >= ACTIVE_BATT_POLL_INTERVAL)
                        .unwrap_or(true);
                    if should_poll_active {
                        if let Ok(mut ag) = st.active.try_lock() {
                            if let Some(ref mut act) = *ag {
                                if act.session.is_connected() {
                                    if let Ok(bat) = act.session.read_battery().await {
                                        act.last_info.battery = Some(bat);
                                        st.update_saved_battery(
                                            &act.ble_mac,
                                            act.pid,
                                            None,
                                            act.last_info.classic_mac.as_deref(),
                                            bat,
                                        );
                                    }
                                }
                                if let Ok(mut lp) = st.last_active_batt_poll.lock() {
                                    *lp = Some(Instant::now());
                                }
                            }
                        }
                    }

                    // Leitura automatica ultraleve da bateria direta da caixa via BLE GATT (1 caixa/ciclo, a cada 3 min)
                    // Nunca toca em caixas em grupo ou com BLE ocupado, evitando qualquer engasgo no audio!
                    let live_jbl: Vec<DiscoveredSpeaker> = st
                        .scanner
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|s| s.snapshot(BLE_TTL)))
                        .unwrap_or_default();

                    let active_snap = {
                        let ag = st.active.lock().await;
                        ag.as_ref().map(|a| {
                            (
                                a.ble_mac.clone(),
                                a.pid,
                                a.last_info.classic_mac.clone(),
                                a.last_info.name.clone(),
                                a.last_info.battery,
                            )
                        })
                    };

                    let probe_candidate = live_jbl.iter().find(|sp| {
                        let live_classic = sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
                        let is_active = active_snap
                            .as_ref()
                            .map(|(amac, apid, aclassic, _, _)| {
                                same_identity(
                                    *apid,
                                    compute_crc_from_classic(aclassic.as_deref()),
                                    aclassic.as_deref(),
                                    amac,
                                    sp.adv.pid,
                                    sp.adv.classic_mac_crc,
                                    live_classic,
                                    &sp.ble_mac,
                                )
                            })
                            .unwrap_or(false);
                        let in_group = matches!(sp.adv.role, DeviceRole::Master | DeviceRole::Slave)
                            || sp.adv.adv_auracast_active;
                        if is_active || in_group || !sp.is_ble_connectable {
                            return false;
                        }
                        let ckey = canonical_dismiss_key(
                            sp.adv.pid,
                            sp.adv.classic_mac_crc,
                            live_classic,
                            &sp.ble_mac,
                        );
                        st.last_batt_probe
                            .lock()
                            .ok()
                            .and_then(|m| m.get(&ckey).copied())
                            .map(|t| t.elapsed() >= PASSIVE_BATT_PROBE_INTERVAL)
                            .unwrap_or(true)
                    }).cloned();

                    if let Some(cand) = probe_candidate {
                        let live_classic = cand.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
                        let ckey = canonical_dismiss_key(
                            cand.adv.pid,
                            cand.adv.classic_mac_crc,
                            live_classic,
                            &cand.ble_mac,
                        );
                        if let Ok(mut m) = st.last_batt_probe.lock() {
                            m.insert(ckey, Instant::now());
                        }
                        if let Ok(_no_user_op) = st.active.try_lock() {
                            drop(_no_user_op);
                            if let Ok(mut tmp) = JblSpeakerSession::connect(
                                cand.ble_address,
                                cand.ble_address_is_random,
                                Some(cand.adv.pid),
                            )
                            .await
                            {
                                if let Ok(bat) = tmp.read_battery().await {
                                    st.update_saved_battery(
                                        &cand.ble_mac,
                                        cand.adv.pid,
                                        cand.adv.classic_mac_crc,
                                        live_classic,
                                        bat,
                                    );
                                    st.push_log(
                                        "RX",
                                        &cand.ble_mac,
                                        format!(
                                            "Bateria lida direto da caixa: {}%{}",
                                            bat.percent,
                                            if bat.charging { " ⚡" } else { "" }
                                        ),
                                    );
                                }
                                tmp.close();
                            }
                        }
                    }

                    if cfg.battery_alert_enabled {
                        // A) Verifica caixas JBL detectadas no BLE / sessão GATT aberta
                        let saved_list = st.saved.lock().map(|g| g.clone()).unwrap_or_default();

                        let mut known_jbl_macs: Vec<String> = Vec::new();
                        for sp in &live_jbl {
                            let live_classic =
                                sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
                            if let Some(cm) = live_classic {
                                known_jbl_macs.push(cm.to_uppercase());
                            }
                            let saved_match = saved_list.iter().find(|s| {
                                same_identity(
                                    s.pid,
                                    s.classic_mac_crc,
                                    s.classic_mac.as_deref(),
                                    &s.ble_mac,
                                    sp.adv.pid,
                                    sp.adv.classic_mac_crc,
                                    live_classic,
                                    &sp.ble_mac,
                                )
                            });
                            let disp_name = saved_match
                                .map(|s| s.name.clone())
                                .filter(|n| !n.is_empty())
                                .or_else(|| sp.paired_classic.as_ref().map(|p| p.name.clone()))
                                .unwrap_or_else(|| sp.model_name.clone());

                            let (pct, charging) = if let Some((ref amac, apid, ref aclassic, _, Some(ab))) =
                                active_snap
                            {
                                if same_identity(
                                    apid,
                                    compute_crc_from_classic(aclassic.as_deref()),
                                    aclassic.as_deref(),
                                    amac,
                                    sp.adv.pid,
                                    sp.adv.classic_mac_crc,
                                    live_classic,
                                    &sp.ble_mac,
                                ) {
                                    (ab.percent, ab.charging)
                                } else if let Some(s) = saved_match.filter(|s| {
                                    s.last_battery_percent.is_some()
                                        && s.last_battery_ts_ms
                                            .map(|ts| now_epoch_ms().saturating_sub(ts) <= BATT_CACHE_FRESH_MS)
                                            .unwrap_or(false)
                                }) {
                                    (s.last_battery_percent.unwrap(), s.last_charging.unwrap_or(false))
                                } else {
                                    (coarse_3bit_to_percent(sp.adv.battery_coarse_3bit), false)
                                }
                            } else if let Some(s) = saved_match.filter(|s| {
                                s.last_battery_percent.is_some()
                                    && s.last_battery_ts_ms
                                        .map(|ts| now_epoch_ms().saturating_sub(ts) <= BATT_CACHE_FRESH_MS)
                                        .unwrap_or(false)
                            }) {
                                (s.last_battery_percent.unwrap(), s.last_charging.unwrap_or(false))
                            } else {
                                (coarse_3bit_to_percent(sp.adv.battery_coarse_3bit), false)
                            };

                            let key = canonical_dismiss_key(
                                sp.adv.pid,
                                sp.adv.classic_mac_crc,
                                live_classic,
                                &sp.ble_mac,
                            );
                            evaluate_battery_alert(
                                &handle_bat,
                                &st,
                                &key,
                                &disp_name,
                                pct,
                                charging,
                                cfg.battery_alert_threshold,
                            )
                            .await;
                        }

                        // B) Verifica outros periféricos Bluetooth REALMENTE CONECTADOS no Windows (fones, headsets, etc.)
                        for p in &bt_others {
                            if let Some(ref pmac) = p.mac {
                                if known_jbl_macs.iter().any(|m| m.eq_ignore_ascii_case(pmac)) {
                                    continue;
                                }
                            }
                            let key = format!(
                                "bt:{}",
                                p.mac
                                    .as_deref()
                                    .unwrap_or(&p.name)
                                    .to_ascii_uppercase()
                            );
                            evaluate_battery_alert(
                                &handle_bat,
                                &st,
                                &key,
                                &p.name,
                                p.percent,
                                false,
                                cfg.battery_alert_threshold,
                            )
                            .await;
                        }
                    }

                    if handle_bat.get_webview_window("main").is_some() {
                        let _ = handle_bat.emit("speakers-updated", ());
                    }
                }
            });

            // 4) Consulta silenciosa de atualizações no GitHub 4s após abrir
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(4)).await;
                if let Ok(res) = updater::check_latest_release().await {
                    if res.update_available {
                        let st = handle_upd.state::<AppState>();
                        st.push_log(
                            "INFO",
                            "UPDATE",
                            format!("Atualização v{} detectada no GitHub Releases", res.latest_version),
                        );
                        if handle_upd.get_webview_window("main").is_some() {
                            let _ = handle_upd.emit("update-available", res);
                        }
                    }
                }
            });

            // 5) Heartbeat leve a cada 3s APENAS enquanto a janela estiver aberta (0% CPU na bandeja!)
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(3));
                loop {
                    tick.tick().await;
                    if handle.get_webview_window("main").is_some() {
                        let _ = handle.emit("speakers-updated", ());
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_speakers_snapshot,
            connect_speaker,
            open_speaker_panel,
            refresh_active_speaker,
            disconnect_active_speaker,
            set_feedback_tone,
            set_link_mode,
            resync_partyboost_speaker,
            set_simple_eq,
            set_5band_eq,
            set_7band_eq,
            set_preset_eq,
            remove_saved_speaker,
            restore_dismissed_speakers,
            get_app_version,
            check_for_updates,
            download_update,
            apply_update_and_restart,
            get_app_settings,
            update_app_settings,
            test_battery_notification,
            dismiss_toast,
            open_from_toast,
            hide_to_tray,
        ])
        .build(tauri::generate_context!())
        .expect("Falha ao inicializar aplicacao Tauri v2");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            let st = app_handle.state::<AppState>();
            if !st.quitting.load(Ordering::SeqCst) {
                let min_to_tray = st
                    .settings
                    .lock()
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(true);
                if min_to_tray {
                    // Mantém o daemon Rust rodando silenciosamente na bandeja (~6 MB RAM)
                    api.prevent_exit();
                }
            }
        }
        RunEvent::Exit => {
            let st = app_handle.state::<AppState>();
            if let Ok(mut sc) = st.scanner.lock() {
                if let Some(s) = sc.take() {
                    s.stop();
                }
            }
            if let Ok(mut act) = st.active.try_lock() {
                if let Some(a) = act.take() {
                    a.session.close();
                }
            };
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_flip7_saved(ble_mac: &str, name: &str, bat: Option<u8>) -> SavedSpeaker {
        SavedSpeaker {
            ble_mac: ble_mac.to_string(),
            classic_mac: Some("50:1B:6A:FC:55:8D".to_string()),
            classic_mac_crc: None,
            pid: 0x2107,
            mid: 0x01,
            name: name.to_string(),
            model_name: "JBL Flip 7".to_string(),
            slug: "flip7".to_string(),
            color: "Black".to_string(),
            image_path: "assets/speakers/flip7/01_black.png".to_string(),
            supports_partyboost: false,
            supports_auracast: true,
            eq_engine: EqEngine::Advanced7BandFloat,
            last_battery_percent: bat,
            last_charging: Some(false),
            last_firmware: Some("0.7.6.0".to_string()),
            last_feedback_tone: Some(true),
            last_simple_eq: None,
            last_adv_eq: None,
            last_adv7_eq: None,
            last_battery_ts_ms: None,
        }
    }

    #[test]
    fn deduplicates_legacy_flip7_saved_entries_with_rotated_ble_macs() {
        let mut list = vec![
            mk_flip7_saved("68:62:B0:EB:3E:FC", "JBL Flip 7", None),
            mk_flip7_saved("55:B9:AC:C0:2D:37", "JBL Flip 7 de Arthur.", Some(100)),
        ];
        assert!(deduplicate_saved(&mut list));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].ble_mac, "55:B9:AC:C0:2D:37");
        assert_eq!(list[0].name, "JBL Flip 7 de Arthur.");
        assert_eq!(list[0].last_battery_percent, Some(100));
        assert_eq!(list[0].classic_mac_crc, Some(0x8F4A));
    }

    #[test]
    fn url_encodes_utf8_device_names_cleanly() {
        assert_eq!(
            url_encode_query("Buds Core de Arthur"),
            "Buds%20Core%20de%20Arthur"
        );
        assert_eq!(url_encode_query("Caixa #1 & João"), "Caixa%20%231%20%26%20Jo%C3%A3o");
    }

    #[test]
    fn group_memory_preserves_state_during_post_command_grace_and_clears_on_off() {
        let st = AppState::new();
        let key = "pid:20DC:crc:4DD2";
        st.record_group_state(key, DeviceRole::Slave, false, true);
        let m1 = st.fresh_group_memory(key).expect("grupo deve estar ativo");
        assert_eq!(m1.role, DeviceRole::Slave);

        // Beacon atrasado reportando Normal dentro dos 12s pos-comando nao pode apagar o grupo
        st.record_group_state(key, DeviceRole::Normal, false, false);
        assert!(st.fresh_group_memory(key).is_some());

        // Comando explicito OFF limpa imediatamente
        st.record_group_state(key, DeviceRole::Normal, false, true);
        assert!(st.fresh_group_memory(key).is_none());
    }
}
