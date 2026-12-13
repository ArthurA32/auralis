//! Backend Tauri v2 do Auralis Audio Control para Windows (100% Bluetooth real via `jbl-core`).

mod audio_sync;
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
const ACTIVE_BATT_POLL_INTERVAL: Duration = Duration::from_secs(90);
const BATT_CACHE_FRESH_MS: u64 = 15 * 60 * 1000;
const MAX_WIRE_LOGS: usize = 120;
const MAX_LOG_FILE_BYTES: u64 = 512 * 1024;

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
    pub partyboost_firmware_locked: bool,
    pub online: bool,
    pub is_a2dp_connected: bool,
    pub is_ble_connectable: bool,
    pub auracast_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiGroupResult {
    pub protocol: String,
    pub succeeded: Vec<String>,
    pub firmware_locked: Vec<String>,
    pub failed: Vec<String>,
    pub message: String,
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
pub struct NearbySpeakerDto {
    pub ble_mac: String,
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
    pub is_ble_connectable: bool,
    pub is_paired_in_windows: bool,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub battery_percent: Option<u8>,
    pub battery_coarse_3bit: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDto {
    pub speakers: Vec<SpeakerCardDto>,
    pub nearby_speakers: Vec<NearbySpeakerDto>,
    pub other_peripherals: Vec<BtPeripheralBattery>,
    pub active_ble_mac: Option<String>,
    pub open_session_macs: Vec<String>,
    pub dismissed_count: usize,
    pub logs: Vec<WireLogEntry>,
}

struct ActiveSession {
    ble_mac: String,
    pid: u16,
    mid: u8,
    auracast_active: bool,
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
    /// Multi-sessao BLE simultanea indexada pela chave canonica da caixa (validado em bancada:
    /// Boombox 3 + Xtreme 4 e Xtreme 4 + Flip 7 suportam 2+ tuneis BLE abertos ao mesmo tempo).
    sessions: TokioMutex<HashMap<String, ActiveSession>>,
    /// Espelho ultraleve (lock de microssegundos) para `build_snapshot()` e monitor de bateria
    /// NUNCA bloquearem esperando I/O BLE em `sessions` (fim definitivo de carregamento infinito no Ctrl+R).
    sessions_ui_cache: StdMutex<HashMap<String, (String, u16, bool, SpeakerDevInfo)>>,
    /// Chave canonica da ultima caixa em foco no painel Controle & EQ.
    focused_key: StdMutex<Option<String>>,
    saved: StdMutex<Vec<SavedSpeaker>>,
    saved_path: PathBuf,
    settings: StdMutex<AppSettings>,
    settings_path: PathBuf,
    log_path: PathBuf,
    toast_seq: AtomicU64,
    other_peripherals: StdMutex<Vec<BtPeripheralBattery>>,
    /// Memoria de caixas atualmente em grupo PartyBoost/Auracast para nao sumirem quando o BLE silencia.
    group_members: StdMutex<HashMap<String, GroupMemberMemory>>,
    /// Ultima leitura de bateria nas sessoes GATT abertas.
    last_active_batt_poll: StdMutex<Option<Instant>>,
    /// Mapa dispositivo -> ultimo % alertado (histerese anti-spam para notificacoes de bateria baixa).
    alerted_batteries: StdMutex<HashMap<String, u8>>,
    /// Identidades ocultadas manualmente pelo usuario na sessao atual (limpas ao clicar em Restaurar / Atualizar).
    dismissed: StdMutex<HashSet<String>>,
    /// Caminho do binario ja baixado e verificado via SHA-256 aguardando reinicio.
    staged_update: StdMutex<Option<PathBuf>>,
    /// True somente quando o usuario pede "Sair completamente" ou durante reinicio de auto-update.
    quitting: AtomicBool,
    /// Motor nativo WASAPI Audio Sync (Loopback + Delay 1ms + Anti-Drift + AVRCP Dual Volume).
    pub(crate) audio_sync: Arc<StdMutex<audio_sync::AudioSyncManager>>,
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
    // Remove fantasmas legados (ex.: beacon auxiliar Auracast da Xtreme 4 com PID 0x0000)
    list.retain(|sv| sv.pid != 0 && lookup_product(sv.pid).is_some());
    if list.len() != orig_len {
        changed = true;
    }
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

const MAX_NEARBY_SPEAKERS: usize = 10;

/// Regra anti-poluicao (predios, ruas, lojas):
/// Uma caixa detectada no ar via BLE so entra automaticamente em "Minhas Caixas"
/// (e em `saved_devices.json` / alertas de bateria) se:
/// 1) Estiver EFETIVAMENTE CONECTADA no Bluetooth do Windows (`paired_classic.is_connected == true`), OU
/// 2) Ja pertencer ao dono em `saved_devices.json` (conectada antes neste PC ou adicionada manualmente —
///    preserva a 2a caixa Slave no PartyBoost/Auracast mesmo quando so a Master esta no A2DP), OU
/// 3) Tiver uma sessao GATT aberta no aplicativo.
fn is_owned_or_connected_speaker(
    sp: &DiscoveredSpeaker,
    saved_list: &[SavedSpeaker],
    open_sessions: &[(String, String, u16, bool, SpeakerDevInfo)],
) -> bool {
    if sp
        .paired_classic
        .as_ref()
        .map(|p| p.is_connected)
        .unwrap_or(false)
    {
        return true;
    }

    let live_classic = sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
    let live_crc = sp
        .adv
        .classic_mac_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(live_classic));

    if saved_list.iter().any(|s| {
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
    }) {
        return true;
    }

    let canon_key = canonical_dismiss_key(sp.adv.pid, live_crc, live_classic, &sp.ble_mac);
    open_sessions.iter().any(|(sk, amac, apid, _, ainfo)| {
        sk == &canon_key
            || same_identity(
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
}

fn is_owned_or_connected_for_alert(
    sp: &DiscoveredSpeaker,
    saved_list: &[SavedSpeaker],
    open_snaps: &[(String, u16, Option<String>, Option<BatteryReading>)],
) -> bool {
    if sp
        .paired_classic
        .as_ref()
        .map(|p| p.is_connected)
        .unwrap_or(false)
    {
        return true;
    }
    let live_classic = sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
    let live_crc = sp
        .adv
        .classic_mac_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(live_classic));
    if saved_list.iter().any(|s| {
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
    }) {
        return true;
    }
    open_snaps.iter().any(|(amac, apid, aclassic, _)| {
        same_identity(
            *apid,
            compute_crc_from_classic(aclassic.as_deref()),
            aclassic.as_deref(),
            amac,
            sp.adv.pid,
            live_crc,
            live_classic,
            &sp.ble_mac,
        )
    })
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
        let log_path = dir.join("auralis.log");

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
            sessions: TokioMutex::new(HashMap::new()),
            sessions_ui_cache: StdMutex::new(HashMap::new()),
            focused_key: StdMutex::new(None),
            saved: StdMutex::new(saved),
            saved_path,
            settings: StdMutex::new(settings),
            settings_path,
            log_path,
            toast_seq: AtomicU64::new(0),
            other_peripherals: StdMutex::new(Vec::new()),
            group_members: StdMutex::new(HashMap::new()),
            last_active_batt_poll: StdMutex::new(None),
            alerted_batteries: StdMutex::new(HashMap::new()),
            dismissed: StdMutex::new(HashSet::new()),
            staged_update: StdMutex::new(None),
            quitting: AtomicBool::new(false),
            audio_sync: Arc::new(StdMutex::new(audio_sync::AudioSyncManager::new())),
            logs: StdMutex::new(VecDeque::with_capacity(MAX_WIRE_LOGS)),
        }
    }

    fn sync_sessions_ui_cache(&self, map: &HashMap<String, ActiveSession>) {
        if let Ok(mut cache) = self.sessions_ui_cache.lock() {
            cache.clear();
            for (k, a) in map {
                cache.insert(
                    k.clone(),
                    (
                        a.ble_mac.clone(),
                        a.pid,
                        a.auracast_active,
                        a.last_info.clone(),
                    ),
                );
            }
        }
    }

    fn snapshot_sessions_nonblocking(&self) -> Vec<(String, String, u16, bool, SpeakerDevInfo)> {
        if let Ok(sg) = self.sessions.try_lock() {
            self.sync_sessions_ui_cache(&sg);
            sg.iter()
                .map(|(k, a)| {
                    (
                        k.clone(),
                        a.ble_mac.clone(),
                        a.pid,
                        a.auracast_active,
                        a.last_info.clone(),
                    )
                })
                .collect()
        } else {
            self.sessions_ui_cache
                .lock()
                .map(|m| {
                    m.iter()
                        .map(|(k, (mac, pid, ac, info))| {
                            (k.clone(), mac.clone(), *pid, *ac, info.clone())
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
    }

    fn persist_settings_locked(&self, cfg: &AppSettings) {
        if let Ok(json) = serde_json::to_string_pretty(cfg) {
            let _ = std::fs::write(&self.settings_path, json);
        }
    }

    fn push_log(&self, direction: &str, target: &str, message: impl Into<String>) {
        let ts_ms = now_epoch_ms();
        let msg_str = message.into();
        let entry = WireLogEntry {
            ts_ms,
            direction: direction.to_string(),
            target: target.to_string(),
            message: msg_str.clone(),
        };
        if let Ok(mut q) = self.logs.lock() {
            if q.len() >= MAX_WIRE_LOGS {
                q.pop_front();
            }
            q.push_back(entry);
        }
        // Grava em disco (%APPDATA%\Auralis\auralis.log) para diagnostico forense sem pesar na RAM
        if let Ok(meta) = std::fs::metadata(&self.log_path) {
            if meta.len() > MAX_LOG_FILE_BYTES {
                let _ = std::fs::write(&self.log_path, "");
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            use std::io::Write;
            let _ = writeln!(f, "[{ts_ms}] [{direction}] [{target}] {msg_str}");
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

        let paired_classic = self
            .scanner
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.paired_jbl_classic()))
            .unwrap_or_default();

        let now_ms = now_epoch_ms();
        let focused_key = self.focused_key.lock().ok().and_then(|g| g.clone());
        // NUNCA trava esperando I/O BLE em `self.sessions.lock().await`:
        // usa `try_lock()` com espelho instantaneo (`sessions_ui_cache`), garantindo Ctrl+R < 5 ms!
        let open_sessions_meta = self.snapshot_sessions_nonblocking();
        let open_session_macs: Vec<String> = open_sessions_meta
            .iter()
            .map(|(_, mac, _, _, _)| mac.clone())
            .collect();
        let active_ble_mac = focused_key
            .as_deref()
            .and_then(|fk| {
                open_sessions_meta
                    .iter()
                    .find(|(k, _, _, _, _)| k == fk)
                    .map(|(_, mac, _, _, _)| mac.clone())
            })
            .or_else(|| open_session_macs.first().cloned());

        let saved_before = self.saved.lock().map(|g| g.clone()).unwrap_or_default();

        // Filtra caixas ocultadas manualmente e separa estritamente:
        // - `owned_live`: caixas conectadas no Bluetooth do Windows, ja salvas pelo dono ou com sessao GATT aberta
        // - `nearby_raw`: caixas JBL de terceiros / desconectadas ao redor (NUNCA entram sozinhas em Minhas Caixas!)
        let mut owned_live: Vec<DiscoveredSpeaker> = Vec::new();
        let mut nearby_speakers: Vec<NearbySpeakerDto> = Vec::new();
        for sp in live_raw {
            let live_classic = sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
            let k = canonical_dismiss_key(
                sp.adv.pid,
                sp.adv.classic_mac_crc,
                live_classic,
                &sp.ble_mac,
            );
            let is_dismissed = dismissed_set.contains(&k)
                || dismissed_set.contains(&format!("ble:{}", sp.ble_mac.to_uppercase()));
            if is_dismissed {
                continue;
            }
            if is_owned_or_connected_speaker(&sp, &saved_before, &open_sessions_meta) {
                owned_live.push(sp);
            } else if nearby_speakers.len() < MAX_NEARBY_SPEAKERS {
                let display_name = sp
                    .paired_classic
                    .as_ref()
                    .map(|p| p.name.clone())
                    .filter(|n| !n.is_empty())
                    .or_else(|| {
                        if !sp.adv_name.is_empty() {
                            Some(sp.adv_name.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| sp.model_name.clone());
                nearby_speakers.push(NearbySpeakerDto {
                    ble_mac: sp.ble_mac.clone(),
                    classic_mac: sp.paired_classic.as_ref().map(|p| p.classic_mac.clone()),
                    classic_mac_crc: sp.adv.classic_mac_crc,
                    pid: sp.adv.pid,
                    mid: sp.adv.mid,
                    display_name,
                    model_name: sp.model_name.clone(),
                    slug: sp.slug.clone(),
                    color: sp.color.clone(),
                    image_path: resolve_speaker_image(&sp.slug, sp.adv.mid),
                    rssi_dbm: sp.rssi_dbm,
                    is_ble_connectable: sp.is_ble_connectable,
                    is_paired_in_windows: sp.paired_classic.is_some(),
                    supports_partyboost: sp.supports_partyboost,
                    supports_auracast: sp.supports_auracast,
                    battery_percent: sp.adv.exact_battery_percent,
                    battery_coarse_3bit: sp.adv.battery_coarse_3bit,
                });
            }
        }

        // Apenas caixas conectadas no Bluetooth (ou ja pertencentes ao dono) sao persistidas em saved_devices.json!
        for sp in &owned_live {
            self.upsert_from_discovered(sp);
        }

        let live_list = owned_live;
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

            let open_match = open_sessions_meta.iter().find(|(sk, amac, apid, _, ainfo)| {
                sk == &canon_key
                    || same_identity(
                        *apid,
                        compute_crc_from_classic(ainfo.classic_mac.as_deref()),
                        ainfo.classic_mac.as_deref(),
                        amac,
                        sp.adv.pid,
                        live_crc,
                        live_classic,
                        &sp.ble_mac,
                    )
            });
            let is_open = open_match.is_some();
            let active_batt: Option<BatteryReading> = open_match.and_then(|(_, _, _, _, i)| i.battery);
            let active_role = open_match.and_then(|(_, _, _, _, i)| i.role);
            let active_ac = open_match.map(|(_, _, _, ac, _)| *ac).unwrap_or(false);

            // Sincroniza memoria de grupo com o anuncio BLE / sessao ativa
            let raw_role = active_role.unwrap_or(sp.adv.role);
            let raw_ac = sp.adv.adv_auracast_active || active_ac;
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

            // Evita exibir bateria antiga congelada de dias atras quando o beacon BLE mostra outro patamar.
            // No Protocolo 4 (Format 6 0xFDDF bit 10), o proprio beacon ja traz bateria exata (0..100%) e charging!
            let coarse_pct = sp
                .adv
                .exact_battery_percent
                .unwrap_or_else(|| coarse_3bit_to_percent(sp.adv.battery_coarse_3bit));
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
                    .or(sp.adv.exact_battery_percent)
                    .or_else(|| saved_batt_fresh.map(|(p, _)| p)),
                battery_charging: active_batt
                    .map(|b| b.charging)
                    .or(sp.adv.exact_charging)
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
            let open_match = open_sessions_meta.iter().find(|(sk, amac, apid, _, ainfo)| {
                sk == &canon_key
                    || same_identity(
                        *apid,
                        compute_crc_from_classic(ainfo.classic_mac.as_deref()),
                        ainfo.classic_mac.as_deref(),
                        amac,
                        sv.pid,
                        sv.classic_mac_crc,
                        sv.classic_mac.as_deref(),
                        &sv.ble_mac,
                    )
            });
            let is_open = open_match.is_some();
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
            let active_role = if let Some((_, _, _, _, ref ainfo)) = open_match {
                ainfo.role.unwrap_or(DeviceRole::Normal)
            } else if let Some(ref gm) = group_mem {
                gm.role
            } else {
                DeviceRole::Normal
            };
            let eff_ac = open_match.map(|(_, _, _, ac, _)| *ac).unwrap_or(false)
                || group_mem
                    .as_ref()
                    .map(|g| g.auracast_active)
                    .unwrap_or(false);
            let open_batt = open_match.and_then(|(_, _, _, _, i)| i.battery);

            cards.push(SpeakerCardDto {
                ble_mac: open_match
                    .map(|(_, amac, _, _, _)| amac.clone())
                    .unwrap_or_else(|| sv.ble_mac.clone()),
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
                rssi_dbm: if is_open || in_mem_group || is_a2dp { -65 } else { -100 },
                online: is_open || is_a2dp || in_mem_group,
                is_ble_connectable: is_open,
                is_a2dp_connected: is_a2dp,
                is_gatt_session_open: is_open,
                role: active_role,
                auracast_active: eff_ac,
                supports_partyboost: sv.supports_partyboost,
                supports_auracast: sv.supports_auracast,
                eq_engine: sv.eq_engine,
                battery_percent: open_batt.map(|b| b.percent).or(sv.last_battery_percent),
                battery_charging: open_batt.map(|b| b.charging).or(sv.last_charging),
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
            nearby_speakers,
            other_peripherals,
            active_ble_mac,
            open_session_macs,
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
    jbl_core::speaker_image_path(slug, mid).to_string()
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

fn partyboost_firmware_lock_message(speaker_name: &str) -> String {
    format!(
        "O firmware PartyBoost da JBL em {speaker_name} encerrou o canal BLE ao iniciar o áudio em grupo (ADV_NONCONN / RO_E_CLOSED). Isso é uma limitação do software da própria JBL no Windows — não é falha do Auralis. Para encerrar o PartyBoost com áudio tocando, pressione o botão físico PartyBoost na caixa (no modo Auracast o controle segue 100% pelo PC)."
    )
}

fn should_poll_session_battery(role: Option<DeviceRole>, auracast_active: bool) -> bool {
    if auracast_active {
        // Validado no Teste #7B: no Auracast os túneis BLE sobrevivem 100% durante áudio!
        return true;
    }
    !matches!(role, Some(DeviceRole::Master) | Some(DeviceRole::Slave))
}

fn find_session_key_in_map(
    map: &HashMap<String, ActiveSession>,
    ble_mac: &str,
    known_pid: Option<u16>,
    known_crc: Option<u16>,
    known_classic: Option<&str>,
) -> Option<String> {
    if let Some(pid) = known_pid {
        let ck = canonical_dismiss_key(pid, known_crc, known_classic, ble_mac);
        if map.contains_key(&ck) {
            return Some(ck);
        }
    }
    map.iter()
        .find(|(_, act)| {
            act.ble_mac.eq_ignore_ascii_case(ble_mac)
                || same_identity(
                    act.pid,
                    compute_crc_from_classic(act.last_info.classic_mac.as_deref()),
                    act.last_info.classic_mac.as_deref(),
                    &act.ble_mac,
                    known_pid.unwrap_or(0),
                    known_crc,
                    known_classic,
                    ble_mac,
                )
        })
        .map(|(k, _)| k.clone())
}

fn handle_session_error_locked(
    state: &AppState,
    map: &mut HashMap<String, ActiveSession>,
    key: &str,
    err: &jbl_core::ControlError,
) -> String {
    let (ble_mac, speaker_name, is_auracast, in_group) = map
        .get(key)
        .map(|a| {
            let name = a
                .last_info
                .name
                .clone()
                .or_else(|| lookup_product(a.pid).map(|s| s.model_name.to_string()))
                .unwrap_or_else(|| a.ble_mac.clone());
            let grp = matches!(
                a.last_info.role,
                Some(DeviceRole::Master) | Some(DeviceRole::Slave)
            ) || a.auracast_active;
            (a.ble_mac.clone(), name, a.auracast_active, grp)
        })
        .unwrap_or_else(|| (key.to_string(), key.to_string(), false, false));

    if err.is_session_dead() {
        if let Some(dead) = map.remove(key) {
            dead.session.close();
        }
        state.sync_sessions_ui_cache(map);
        if in_group && !is_auracast {
            let msg = partyboost_firmware_lock_message(&speaker_name);
            state.push_log(
                "INFO",
                &ble_mac,
                format!("Túnel BLE fechado pelo firmware PartyBoost da JBL ({err}) — handle limpo, caixa preservada no grupo"),
            );
            return msg;
        }
        let msg = format!(
            "{speaker_name} encerrou a conexão BLE ({err}). Clique novamente para reconectar."
        );
        state.push_log("ERR", &ble_mac, &msg);
        return msg;
    }

    let msg = format!("{err}");
    state.push_log("ERR", &ble_mac, &msg);
    msg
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

    let (is_a2dp, scan_auracast) = state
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

    let auracast_active = active.auracast_active || scan_auracast;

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
        partyboost_firmware_locked: false,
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
    let locked = in_group && !card.is_ble_connectable;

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
        group_locked: locked,
        partyboost_firmware_locked: locked && !card.auracast_active && card.supports_partyboost,
        online: card.online,
        is_a2dp_connected: card.is_a2dp_connected,
        is_ble_connectable: card.is_ble_connectable,
        auracast_active: card.auracast_active,
    })
}

/// Garante uma sessão BLE GATT aberta para `ble_mac` dentro da `HashMap` multi-sessão.
/// NUNCA fecha as sessões abertas de outras caixas E NUNCA segura `state.sessions` durante
/// `JblSpeakerSession::connect()` / `read_full_info()` — evitando qualquer travamento da UI ou Ctrl+R!
async fn ensure_session<'a>(
    state: &'a AppState,
    ble_mac: &str,
) -> Result<(tokio::sync::MutexGuard<'a, HashMap<String, ActiveSession>>, String), String> {
    let (resolved_mac, is_random, known_pid, mid, known_classic, known_crc) =
        find_known_meta(state, ble_mac);

    // Fase 1 (lock de microssegundos): reutiliza sessão viva ou descarta handle zumbi antes de soltar o lock
    let open_count = {
        let mut guard = state.sessions.lock().await;
        if let Some(existing_key) = find_session_key_in_map(
            &guard,
            &resolved_mac,
            known_pid,
            known_crc,
            known_classic.as_deref(),
        ) {
            let still_alive = guard
                .get(&existing_key)
                .map(|a| a.session.is_connected())
                .unwrap_or(false);
            if still_alive {
                if let Ok(mut fk) = state.focused_key.lock() {
                    *fk = Some(existing_key.clone());
                }
                return Ok((guard, existing_key));
            }
            if let Some(stale) = guard.remove(&existing_key) {
                state.push_log(
                    "INFO",
                    &stale.ble_mac,
                    "Sessao BLE zumbi/desconectada removida antes de reconectar",
                );
                stale.session.close();
                state.sync_sessions_ui_cache(&guard);
            }
        }
        guard.len()
    };

    let addr =
        parse_mac_str(&resolved_mac).ok_or_else(|| format!("MAC BLE invalido: {}", resolved_mac))?;

    state.push_log(
        "INFO",
        &resolved_mac,
        format!(
            "Abrindo sessao BLE GATT (PID={:?}, {} outra(s) ativa(s))...",
            known_pid.map(|p| format!("0x{:04X}", p)),
            open_count
        ),
    );

    // Fase 2 (100% FORA do mutex `state.sessions` + teto global de 14s!):
    // Se uma caixa estiver com BLE silencioso/travado, a UI, Ctrl+R e outras caixas continuam 100% livres!
    let connect_result = tokio::time::timeout(Duration::from_secs(14), async {
        let mut session = JblSpeakerSession::connect(addr, is_random, known_pid)
            .await
            .map_err(|e| format!("{e}"))?;

        let info = match session.read_full_info().await {
            Ok(i) => i,
            Err(e) => {
                session.close();
                return Err(format!("Falha read_full_info: {e}"));
            }
        };

        let resolved_pid = info.pid.or(known_pid).unwrap_or(0);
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

        Ok((session, info, simple_eq, adv_eq, adv7_eq))
    })
    .await;

    let (session, info, simple_eq, adv_eq, adv7_eq) = match connect_result {
        Ok(Ok(tuple)) => tuple,
        Ok(Err(msg)) => {
            state.push_log("ERR", &resolved_mac, format!("Falha GATT: {msg}"));
            return Err(msg);
        }
        Err(_) => {
            let msg = "Timeout ao conectar BLE GATT (caixa silenciosa no BLE — aperte qualquer botão na caixa ou religue para acordar o BLE)".to_string();
            state.push_log("ERR", &resolved_mac, &msg);
            return Err(msg);
        }
    };

    let resolved_pid = info.pid.or(known_pid).unwrap_or(0);
    let resolved_mid = info.mid.unwrap_or(mid);

    let eff_classic = info.classic_mac.as_deref().or(known_classic.as_deref());
    let eff_crc = known_crc
        .filter(|&c| c != 0)
        .or_else(|| compute_crc_from_classic(eff_classic));
    let canon_key = canonical_dismiss_key(resolved_pid, eff_crc, eff_classic, &resolved_mac);

    let scan_auracast = state
        .scanner
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.snapshot(BLE_TTL)))
        .and_then(|list| {
            list.into_iter().find(|sp| {
                same_identity(
                    resolved_pid,
                    eff_crc,
                    eff_classic,
                    &resolved_mac,
                    sp.adv.pid,
                    sp.adv.classic_mac_crc,
                    sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str()),
                    &sp.ble_mac,
                )
            })
        })
        .map(|sp| sp.adv.adv_auracast_active)
        .unwrap_or(false);

    state.upsert_from_gatt_info(&resolved_mac, resolved_pid, resolved_mid, &info);
    state.persist_eq_and_tone(
        &resolved_mac,
        resolved_pid,
        eff_classic,
        info.feedback_tone,
        simple_eq.as_ref(),
        adv_eq.as_ref(),
        adv7_eq.as_ref(),
    );
    if let Some(role) = info.role {
        state.record_group_state(&canon_key, role, scan_auracast, false);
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

    // Fase 3 (lock de microssegundos): registra a sessão pronta no HashMap e atualiza o cache de UI
    let mut guard = state.sessions.lock().await;
    if let Some(old) = guard.insert(
        canon_key.clone(),
        ActiveSession {
            ble_mac: resolved_mac.to_uppercase(),
            pid: resolved_pid,
            mid: resolved_mid,
            auracast_active: scan_auracast,
            session,
            last_info: info,
            last_simple_eq: simple_eq,
            last_adv_eq: adv_eq,
            last_adv7_eq: adv7_eq,
        },
    ) {
        old.session.close();
    }
    state.sync_sessions_ui_cache(&guard);

    if let Ok(mut fk) = state.focused_key.lock() {
        *fk = Some(canon_key.clone());
    }

    Ok((guard, canon_key))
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
    let (guard, key) = ensure_session(&state, &ble_mac).await?;
    let dto = build_detail_dto(&state, guard.get(&key).unwrap());
    drop(guard);
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

fn should_attempt_gatt_on_panel_open(card: &SpeakerCardDto) -> bool {
    // 1) Se já há sessão BLE aberta para esta caixa -> usa/valida sempre.
    // 2) Em Auracast conectável -> abre GATT normalmente (validado no Teste #7B: sobrevive ao vivo!).
    // 3) Em PartyBoost Master conectável -> tenta GATT; em PartyBoost Slave/ADV_NONCONN -> modo visualização instantâneo.
    if card.is_gatt_session_open {
        return true;
    }
    if !card.online || !card.is_ble_connectable {
        return false;
    }
    card.auracast_active || card.role != DeviceRole::Slave
}

/// Abre o painel da caixa a partir de "Minhas Caixas" ou "Multi-Caixas" MESMO quando ela está em grupo:
/// - Se já houver sessão aberta e estiver em PartyBoost, valida rapidamente se o firmware não fechou o túnel (`RO_E_CLOSED`);
/// - Em Auracast, atualiza bateria e role ao vivo (túnel BLE sobrevive 100% durante áudio!);
/// - Se o firmware PartyBoost da JBL fechou o BLE (`ADV_NONCONN` / `0x80000013`), abre instantaneamente em modo visualização com o EQ real salvo.
#[tauri::command]
async fn open_speaker_panel(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
) -> Result<SpeakerDetailDto, String> {
    let (resolved_mac, _, known_pid, _, known_classic, known_crc) =
        find_known_meta(&state, &ble_mac);

    // 1) Verifica primeiro se já existe sessão aberta na HashMap multi-sessão
    {
        let mut guard = state.sessions.lock().await;
        if let Some(key) = find_session_key_in_map(
            &guard,
            &resolved_mac,
            known_pid,
            known_crc,
            known_classic.as_deref(),
        ) {
            let (in_group, is_auracast) = guard
                .get(&key)
                .map(|a| {
                    let grp = matches!(
                        a.last_info.role,
                        Some(DeviceRole::Master) | Some(DeviceRole::Slave)
                    ) || a.auracast_active;
                    (grp, a.auracast_active)
                })
                .unwrap_or((false, false));

            let mut died = false;
            if in_group {
                if let Some(act) = guard.get_mut(&key) {
                    match act.session.read_role().await {
                        Ok(r) => {
                            act.last_info.role = Some(r);
                            if is_auracast {
                                if let Ok(bat) = act.session.read_battery().await {
                                    act.last_info.battery = Some(bat);
                                    state.update_saved_battery(
                                        &act.ble_mac,
                                        act.pid,
                                        known_crc,
                                        act.last_info.classic_mac.as_deref(),
                                        bat,
                                    );
                                }
                            }
                        }
                        Err(e) if e.is_session_dead() => {
                            let _ = handle_session_error_locked(&state, &mut guard, &key, &e);
                            died = true;
                        }
                        Err(_) => {}
                    }
                }
            }

            if !died {
                if let Some(act) = guard.get(&key) {
                    if let Ok(mut fk) = state.focused_key.lock() {
                        *fk = Some(key.clone());
                    }
                    let dto = build_detail_dto(&state, act);
                    drop(guard);
                    let _ = app.emit("speakers-updated", ());
                    return Ok(dto);
                }
            }
        }
    }

    // 2) Se não havia sessão viva, decide se abre nova sessão BLE (sem fechar nenhuma outra!)
    let snap = state.build_snapshot().await;
    let card_opt = snap
        .speakers
        .iter()
        .find(|c| c.ble_mac.eq_ignore_ascii_case(&ble_mac) || c.ble_mac.eq_ignore_ascii_case(&resolved_mac))
        .cloned();

    let should_try_gatt = card_opt
        .as_ref()
        .map(should_attempt_gatt_on_panel_open)
        .unwrap_or(false);

    if should_try_gatt {
        match ensure_session(&state, &resolved_mac).await {
            Ok((guard, key)) => {
                let dto = build_detail_dto(&state, guard.get(&key).unwrap());
                drop(guard);
                let _ = app.emit("speakers-updated", ());
                return Ok(dto);
            }
            Err(e) => {
                state.push_log(
                    "INFO",
                    &resolved_mac,
                    format!("Abrindo em modo visualizacao (BLE indisponivel no momento: {e})"),
                );
            }
        }
    }

    let dto = build_readonly_detail_dto(&state, &resolved_mac).await?;
    let _ = app.emit("speakers-updated", ());
    Ok(dto)
}

#[tauri::command]
async fn refresh_active_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: Option<String>,
) -> Result<Option<SpeakerDetailDto>, String> {
    let target_key_opt = {
        let guard = state.sessions.lock().await;
        if let Some(ref mac) = ble_mac {
            let (rmac, _, kpid, _, kclassic, kcrc) = find_known_meta(&state, mac);
            find_session_key_in_map(&guard, &rmac, kpid, kcrc, kclassic.as_deref())
        } else {
            state
                .focused_key
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .filter(|k| guard.contains_key(k))
                .or_else(|| guard.keys().next().cloned())
        }
    };

    let Some(key) = target_key_opt else {
        if let Some(ref mac) = ble_mac {
            let dto = build_readonly_detail_dto(&state, mac).await?;
            return Ok(Some(dto));
        }
        return Ok(None);
    };

    let mut guard = state.sessions.lock().await;
    let fallback_mac = guard.get(&key).map(|a| a.ble_mac.clone()).unwrap_or_default();
    let info = {
        let Some(act) = guard.get_mut(&key) else {
            return Ok(None);
        };
        match act.session.read_full_info().await {
            Ok(i) => i,
            Err(e) => {
                let died = e.is_session_dead();
                let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
                drop(guard);
                let _ = app.emit("speakers-updated", ());
                if died && !fallback_mac.is_empty() {
                    if let Ok(dto) = build_readonly_detail_dto(&state, &fallback_mac).await {
                        return Ok(Some(dto));
                    }
                }
                return Err(msg);
            }
        }
    };

    let act = guard.get_mut(&key).unwrap();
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
    ble_mac: Option<String>,
) -> Result<(), String> {
    let mut guard = state.sessions.lock().await;
    if let Some(ref mac) = ble_mac {
        let (rmac, _, kpid, _, kclassic, kcrc) = find_known_meta(&state, mac);
        if let Some(key) = find_session_key_in_map(&guard, &rmac, kpid, kcrc, kclassic.as_deref()) {
            if let Some(old) = guard.remove(&key) {
                state.push_log("INFO", &old.ble_mac, "Sessao BLE GATT fechada pelo usuario");
                old.session.close();
            }
        }
    } else {
        let fk = state.focused_key.lock().ok().and_then(|g| g.clone());
        let key_to_close = fk
            .filter(|k| guard.contains_key(k))
            .or_else(|| guard.keys().next().cloned());
        if let Some(key) = key_to_close {
            if let Some(old) = guard.remove(&key) {
                state.push_log("INFO", &old.ble_mac, "Sessao BLE GATT fechada pelo usuario");
                old.session.close();
            }
        }
    }
    let next_focus = guard.keys().next().cloned();
    state.sync_sessions_ui_cache(&guard);
    if let Ok(mut fk) = state.focused_key.lock() {
        if fk.as_ref().map(|k| !guard.contains_key(k)).unwrap_or(true) {
            *fk = next_focus;
        }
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
    let (mut guard, key) = ensure_session(&state, &ble_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log(
        "TX",
        &tx_mac,
        format!(
            "AA 67 01 {:02x} (Sons de aviso {})",
            if enabled { 1 } else { 0 },
            if enabled { "ON" } else { "OFF" }
        ),
    );
    let frames = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_feedback_tone(enabled).await
    };
    let frames = match frames {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let act = guard.get_mut(&key).unwrap();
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
    // Prioridade 1: frame oficial CMD_ROLE_INFO (0x16: 0=Normal, 1=Master, 2=Slave).
    // Nunca deixar 0x6B (CMD_RET_LINK_MODE: 0=Off, 1=PartyBoost, 2=Auracast) sobrescrever um 0x16 real!
    for f in frames.iter().rev() {
        if f.cmd == 0x16 && !f.payload.is_empty() {
            return DeviceRole::from_byte(f.payload[0]);
        }
    }
    // Prioridade 2: se não veio nenhum 0x16, usa 0x6B apenas para distinguir Off vs ativo
    for f in frames.iter().rev() {
        if f.cmd == 0x6B && !f.payload.is_empty() {
            return match f.payload[0] {
                0 => DeviceRole::Normal,
                _ => match fallback_mode {
                    LinkMode::Off => DeviceRole::Normal,
                    LinkMode::PartyBoost | LinkMode::Auracast => DeviceRole::Master,
                },
            };
        }
    }
    match fallback_mode {
        LinkMode::Off => DeviceRole::Normal,
        LinkMode::PartyBoost | LinkMode::Auracast => DeviceRole::Master,
    }
}

/// Ordena caixas para desligar grupo na ordem validada no Teste #7B:
/// Slave primeiro (para não derrubar o Master antes), depois Master; sessões abertas primeiro.
fn sort_cards_for_stop(cards: &mut Vec<SpeakerCardDto>) {
    cards.sort_by(|a, b| {
        let a_slave = a.role == DeviceRole::Slave;
        let b_slave = b.role == DeviceRole::Slave;
        b_slave
            .cmp(&a_slave)
            .then(b.is_gatt_session_open.cmp(&a.is_gatt_session_open))
            .then(a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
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

    if let Ok((mut guard, key)) = ensure_session(state, &target.ble_mac).await {
        let res = {
            let act = guard.get_mut(&key).unwrap();
            act.session.resync_link_mode(LinkMode::PartyBoost).await
        };
        match res {
            Ok(rf) => {
                let new_role = extract_role_from_frames(&rf, LinkMode::PartyBoost);
                if let Some(act) = guard.get_mut(&key) {
                    act.last_info.role = Some(new_role);
                    act.auracast_active = false;
                }
                state.record_group_state(&key, new_role, false, true);
                state.push_log(
                    "RX",
                    &target.ble_mac,
                    format!(
                        "Auto-resync concluido (Role={:?}): {}",
                        new_role,
                        format_frames_hex(&rf)
                    ),
                );
            }
            Err(e) => {
                let _ = handle_session_error_locked(state, &mut guard, &key, &e);
            }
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

    let (resolved_mac, _, known_pid, _, known_classic, known_crc) =
        find_known_meta(&state, &ble_mac);

    // Se a caixa não tem sessão aberta e já travou em ADV_NONCONN no PartyBoost, falha rápido com mensagem transparente!
    let snap = state.build_snapshot().await;
    if let Some(card) = snap
        .speakers
        .iter()
        .find(|c| c.ble_mac.eq_ignore_ascii_case(&resolved_mac))
    {
        let in_group =
            matches!(card.role, DeviceRole::Master | DeviceRole::Slave) || card.auracast_active;
        if in_group && !card.is_gatt_session_open && !card.is_ble_connectable {
            let msg = if !card.auracast_active && card.supports_partyboost {
                partyboost_firmware_lock_message(&card.display_name)
            } else {
                format!(
                    "{} está inacessível no BLE (ADV_NONCONN). Desligue uma vez pelo botão físico da caixa e reconecte pelo Auralis.",
                    card.display_name
                )
            };
            state.push_log("INFO", &resolved_mac, &msg);
            return Err(msg);
        }
    }

    // Motor multi-sessão v1.1.6: abre/reusa sessão na HashMap SEM fechar outras caixas!
    // Validado nos Testes #5, #6 e #7B: manter múltiplos túneis BLE abertos permite controle total
    // no Auracast (mesmo com áudio) e pareamento confiável sem cliques extras no PartyBoost.
    let (mut guard, key) = ensure_session(&state, &resolved_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log(
        "TX",
        &tx_mac,
        format!(
            "AA 6A 01 {:02x} ({:?}{})",
            link_mode.wire_byte(),
            link_mode,
            if is_secondary { " na parceira" } else { "" }
        ),
    );
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_link_mode(link_mode).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };

    let rx_str = format_frames_hex(&frames);
    let new_role = match link_mode {
        LinkMode::Off => DeviceRole::Normal,
        LinkMode::PartyBoost | LinkMode::Auracast => {
            let parsed = extract_role_from_frames(&frames, link_mode);
            if is_secondary && parsed == DeviceRole::Normal {
                DeviceRole::Slave
            } else {
                parsed
            }
        }
    };
    if let Some(act) = guard.get_mut(&key) {
        act.last_info.role = Some(new_role);
        act.auracast_active = link_mode == LinkMode::Auracast;
    }
    let canon_key = if known_pid.is_some() {
        key.clone()
    } else {
        canonical_dismiss_key(
            known_pid.unwrap_or(0),
            known_crc,
            known_classic.as_deref(),
            &resolved_mac,
        )
    };
    state.record_group_state(
        &canon_key,
        new_role,
        link_mode == LinkMode::Auracast,
        true,
    );
    state.push_log(
        "RX",
        &tx_mac,
        format!("Confirmado (Role={:?}): {}", new_role, rx_str),
    );
    drop(guard);

    if link_mode == LinkMode::PartyBoost && new_role == DeviceRole::Master {
        try_auto_resync_conflicting_master(&state, &canon_key).await;
    }

    let _ = app.emit("speakers-updated", ());
    Ok(rx_str)
}

/// Conecta múltiplas caixas em grupo (PartyBoost ou Auracast) em 1 clique usando a sequência exata
/// comprovada nos Testes #5, #6 e #7B:
/// 1) Abre TODOS os túneis BLE simultaneamente na `HashMap` antes de disparar qualquer comando;
/// 2) Envia `AA 6A 01 <mode>` sequencialmente com 600 ms de intervalo (evita Master+Master e cliques extras).
#[tauri::command]
async fn start_multi_group(
    app: AppHandle,
    state: State<'_, AppState>,
    protocol: String,
    ble_macs: Vec<String>,
) -> Result<MultiGroupResult, String> {
    let link_mode = match protocol.to_lowercase().as_str() {
        "partyboost" | "pb" => LinkMode::PartyBoost,
        "auracast" | "ac" => LinkMode::Auracast,
        other => return Err(format!("Protocolo invalido: {other}")),
    };
    let proto_label = if link_mode == LinkMode::Auracast {
        "Auracast"
    } else {
        "PartyBoost"
    };

    let snap = state.build_snapshot().await;
    let mut unique_macs: Vec<String> = Vec::new();
    for m in ble_macs {
        if !unique_macs.iter().any(|x| x.eq_ignore_ascii_case(&m)) {
            unique_macs.push(m);
        }
    }
    if unique_macs.is_empty() {
        return Err("Nenhuma caixa selecionada para conectar em grupo.".to_string());
    }

    state.push_log(
        "INFO",
        "GRUPO",
        format!(
            "Iniciando pareamento {proto_label} simultaneo em {} caixa(s)...",
            unique_macs.len()
        ),
    );

    let mut opened: Vec<(String, String)> = Vec::new(); // (canon_key, display_name)
    let mut firmware_locked: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();

    // Fase 1: abre todos os túneis BLE simultâneos ANTES de disparar o comando de grupo
    for mac in &unique_macs {
        let card_opt = snap
            .speakers
            .iter()
            .find(|c| c.ble_mac.eq_ignore_ascii_case(mac));
        let name = card_opt
            .map(|c| c.display_name.clone())
            .unwrap_or_else(|| mac.clone());

        if let Some(card) = card_opt {
            let in_group =
                matches!(card.role, DeviceRole::Master | DeviceRole::Slave) || card.auracast_active;
            if in_group && !card.is_gatt_session_open && !card.is_ble_connectable {
                firmware_locked.push(name);
                continue;
            }
            if !card.is_gatt_session_open && !card.is_ble_connectable {
                let reason = "BLE silencioso/indisponível agora (aperte um botão na caixa ou religue para acordar o BLE)";
                state.push_log("INFO", mac, format!("Pulando {name} no grupo: {reason}"));
                failed.push(format!("{name} ({reason})"));
                continue;
            }
        }

        match ensure_session(&state, mac).await {
            Ok((_guard, key)) => {
                opened.push((key, name));
            }
            Err(e) => {
                state.push_log("ERR", mac, format!("Falha ao abrir sessão para grupo: {e}"));
                failed.push(format!("{name} ({e})"));
            }
        }
    }

    // Fase 2: dispara AA 6A 01 <mode> com espaçamento de 600ms (evita colisão Master+Master)
    let mut succeeded: Vec<String> = Vec::new();
    for (idx, (key, name)) in opened.iter().enumerate() {
        if idx > 0 {
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
        let mut guard = state.sessions.lock().await;
        let tx_mac = match guard.get(key) {
            Some(a) => a.ble_mac.clone(),
            None => continue,
        };
        state.push_log(
            "TX",
            &tx_mac,
            format!(
                "Grupo [{}/{}] AA 6A 01 {:02x} ({proto_label})",
                idx + 1,
                opened.len(),
                link_mode.wire_byte()
            ),
        );
        let res = {
            let act = guard.get_mut(key).unwrap();
            act.session.set_link_mode(link_mode).await
        };
        match res {
            Ok(frames) => {
                let mut role = extract_role_from_frames(&frames, link_mode);
                if idx > 0 && role == DeviceRole::Normal {
                    role = DeviceRole::Slave;
                }
                if let Some(act) = guard.get_mut(key) {
                    act.last_info.role = Some(role);
                    act.auracast_active = link_mode == LinkMode::Auracast;
                }
                state.record_group_state(key, role, link_mode == LinkMode::Auracast, true);
                state.push_log(
                    "RX",
                    &tx_mac,
                    format!("Grupo OK (Role={:?}): {}", role, format_frames_hex(&frames)),
                );
                succeeded.push(name.clone());
            }
            Err(e) => {
                let dead = e.is_session_dead();
                let msg = handle_session_error_locked(&state, &mut guard, key, &e);
                if dead && link_mode == LinkMode::PartyBoost {
                    firmware_locked.push(name.clone());
                } else {
                    failed.push(format!("{name}: {msg}"));
                }
            }
        }
    }

    let _ = app.emit("speakers-updated", ());

    if succeeded.is_empty() && !firmware_locked.is_empty() && link_mode == LinkMode::PartyBoost {
        return Err(partyboost_firmware_lock_message(&firmware_locked.join(", ")));
    }
    if succeeded.is_empty() {
        return Err(format!(
            "Não foi possível ativar {proto_label}: {}",
            failed.join("; ")
        ));
    }

    let message = if link_mode == LinkMode::Auracast {
        format!(
            "Auracast ativado em {} ({} caixa(s)) — túneis BLE mantidos ativos para controle ao vivo!",
            succeeded.join(" + "),
            succeeded.len()
        )
    } else {
        format!(
            "PartyBoost ativado em {} ({} caixa(s))!",
            succeeded.join(" + "),
            succeeded.len()
        )
    };

    Ok(MultiGroupResult {
        protocol: protocol.to_lowercase(),
        succeeded,
        firmware_locked,
        failed,
        message,
    })
}

/// Desliga o grupo em todas as caixas acessíveis na ordem correta (Slave -> Master, validado no Teste #7B).
/// No Auracast: desliga 100% via software mesmo com áudio tocando.
/// No PartyBoost com áudio ativo: limpa handles mortos (`RO_E_CLOSED`) e explica a limitação do firmware da JBL.
#[tauri::command]
async fn stop_multi_group(
    app: AppHandle,
    state: State<'_, AppState>,
    protocol: String,
    ble_macs: Vec<String>,
) -> Result<MultiGroupResult, String> {
    let is_pb = matches!(protocol.to_lowercase().as_str(), "partyboost" | "pb");
    let proto_label = if is_pb { "PartyBoost" } else { "Auracast" };

    let snap = state.build_snapshot().await;
    let mut targets: Vec<SpeakerCardDto> = snap
        .speakers
        .into_iter()
        .filter(|c| ble_macs.iter().any(|m| m.eq_ignore_ascii_case(&c.ble_mac)))
        .collect();
    sort_cards_for_stop(&mut targets);

    let mut succeeded: Vec<String> = Vec::new();
    let mut firmware_locked: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();

    for card in &targets {
        if !card.is_gatt_session_open && !card.is_ble_connectable {
            firmware_locked.push(card.display_name.clone());
            continue;
        }

        let session_res = ensure_session(&state, &card.ble_mac).await;
        match session_res {
            Ok((mut guard, key)) => {
                let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
                state.push_log("TX", &tx_mac, format!("Grupo OFF: AA 6A 01 00 ({proto_label})"));
                let res = {
                    let act = guard.get_mut(&key).unwrap();
                    act.session.set_link_mode(LinkMode::Off).await
                };
                match res {
                    Ok(frames) => {
                        if let Some(act) = guard.get_mut(&key) {
                            act.last_info.role = Some(DeviceRole::Normal);
                            act.auracast_active = false;
                        }
                        state.record_group_state(&key, DeviceRole::Normal, false, true);
                        state.push_log(
                            "RX",
                            &tx_mac,
                            format!("Grupo desligado OK: {}", format_frames_hex(&frames)),
                        );
                        succeeded.push(card.display_name.clone());
                    }
                    Err(e) => {
                        let dead = e.is_session_dead();
                        let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
                        if dead && is_pb {
                            firmware_locked.push(card.display_name.clone());
                        } else {
                            failed.push(format!("{}: {msg}", card.display_name));
                        }
                    }
                }
            }
            Err(e) => {
                if is_pb {
                    firmware_locked.push(card.display_name.clone());
                } else {
                    failed.push(format!("{}: {e}", card.display_name));
                }
            }
        }
    }

    let _ = app.emit("speakers-updated", ());

    if succeeded.is_empty() && !firmware_locked.is_empty() && is_pb {
        return Err(partyboost_firmware_lock_message(&firmware_locked.join(" e ")));
    }
    if succeeded.is_empty() && !failed.is_empty() {
        return Err(format!("Falha ao desligar {proto_label}: {}", failed.join("; ")));
    }

    let message = if !firmware_locked.is_empty() && is_pb {
        format!(
            "{proto_label} desligado em {}. Em {}, o firmware PartyBoost da JBL travou o BLE durante o áudio — pressione o botão físico se necessário.",
            succeeded.join(" + "),
            firmware_locked.join(" e ")
        )
    } else {
        format!("{proto_label} desligado com sucesso em {}!", succeeded.join(" + "))
    };

    Ok(MultiGroupResult {
        protocol: protocol.to_lowercase(),
        succeeded,
        firmware_locked,
        failed,
        message,
    })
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

    let (resolved_mac, _, _, _, _, _) = find_known_meta(&state, &ble_mac);

    let snap = state.build_snapshot().await;
    if let Some(card) = snap
        .speakers
        .iter()
        .find(|c| c.ble_mac.eq_ignore_ascii_case(&resolved_mac))
    {
        if !card.is_gatt_session_open && !card.is_ble_connectable {
            let msg = if link_mode == LinkMode::PartyBoost {
                partyboost_firmware_lock_message(&card.display_name)
            } else {
                format!(
                    "{} está inacessível no BLE (ADV_NONCONN). Desligue uma vez pelo botão físico da caixa.",
                    card.display_name
                )
            };
            state.push_log("INFO", &resolved_mac, &msg);
            return Err(msg);
        }
    }

    state.push_log(
        "TX",
        &resolved_mac,
        format!("Reiniciando {:?} (OFF -> 900ms -> ON) para resincronizar grupo...", link_mode),
    );

    let (mut guard, key) = ensure_session(&state, &resolved_mac).await?;
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.resync_link_mode(link_mode).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let new_role = extract_role_from_frames(&frames, link_mode);
    if let Some(act) = guard.get_mut(&key) {
        act.last_info.role = Some(new_role);
        act.auracast_active = link_mode == LinkMode::Auracast;
    }
    state.record_group_state(&key, new_role, link_mode == LinkMode::Auracast, true);
    drop(guard);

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
    let (mut guard, key) = ensure_session(&state, &ble_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log(
        "TX",
        &tx_mac,
        format!("AA 6E (SimpleEQ 3B: Bass={bass}, Mid={mid}, Treble={treble})"),
    );
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_simple_eq(bass, mid, treble).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let act = guard.get_mut(&key).unwrap();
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
    let (mut guard, key) = ensure_session(&state, &ble_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log("TX", &tx_mac, format!("AA 97 (5-Band Custom: {:?})", bands));
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_xtreme4_custom_eq(bands).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let act = guard.get_mut(&key).unwrap();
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
    let (mut guard, key) = ensure_session(&state, &ble_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log("TX", &tx_mac, format!("AA 97 (7-Band Flip7: {:?})", gains));
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_flip7_custom_eq(gains).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let act = guard.get_mut(&key).unwrap();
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
    let (mut guard, key) = ensure_session(&state, &ble_mac).await?;
    let tx_mac = guard.get(&key).unwrap().ble_mac.clone();
    state.push_log("TX", &tx_mac, format!("Preset EQ '{}'", preset));
    let frames_res = {
        let act = guard.get_mut(&key).unwrap();
        act.session.set_preset_eq(&preset).await
    };
    let frames = match frames_res {
        Ok(f) => f,
        Err(e) => {
            let msg = handle_session_error_locked(&state, &mut guard, &key, &e);
            drop(guard);
            let _ = app.emit("speakers-updated", ());
            return Err(msg);
        }
    };
    let act = guard.get_mut(&key).unwrap();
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

    // 1) Fecha sessao GATT se a caixa removida estiver na HashMap multi-sessao
    {
        let mut sessions_guard = state.sessions.lock().await;
        let matching_keys: Vec<String> = sessions_guard
            .iter()
            .filter(|(_, act)| {
                same_identity(
                    act.pid,
                    compute_crc_from_classic(act.last_info.classic_mac.as_deref()),
                    act.last_info.classic_mac.as_deref(),
                    &act.ble_mac,
                    target_pid,
                    target_crc,
                    classic_mac.as_deref(),
                    &ble_mac,
                )
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in matching_keys {
            if let Some(old) = sessions_guard.remove(&k) {
                state.push_log("INFO", &old.ble_mac, "Sessao BLE encerrada ao excluir caixa");
                old.session.close();
            }
        }
        state.sync_sessions_ui_cache(&sessions_guard);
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

/// Adiciona manualmente uma caixa proxima (ex.: 2a caixa escrava de PartyBoost/Auracast
/// ou caixa em teste que ainda nao foi conectada no Bluetooth Classic do Windows).
#[tauri::command]
async fn add_nearby_speaker(
    app: AppHandle,
    state: State<'_, AppState>,
    ble_mac: String,
) -> Result<String, String> {
    let found = state
        .scanner
        .lock()
        .ok()
        .and_then(|g| {
            g.as_ref().and_then(|sc| {
                sc.snapshot(BLE_TTL)
                    .into_iter()
                    .find(|sp| sp.ble_mac.eq_ignore_ascii_case(&ble_mac))
            })
        })
        .ok_or_else(|| "Caixa não encontrada no alcance BLE atual. Aproxime ou ligue a caixa.".to_string())?;

    let live_classic = found.paired_classic.as_ref().map(|p| p.classic_mac.as_str());
    let key = canonical_dismiss_key(
        found.adv.pid,
        found.adv.classic_mac_crc,
        live_classic,
        &found.ble_mac,
    );
    if let Ok(mut dismissed) = state.dismissed.lock() {
        dismissed.remove(&key);
        dismissed.remove(&format!("ble:{}", found.ble_mac.to_uppercase()));
    }

    state.upsert_from_discovered(&found);
    let label = found
        .paired_classic
        .as_ref()
        .map(|p| p.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| found.model_name.clone());
    state.push_log(
        "INFO",
        &found.ble_mac,
        format!("Caixa adicionada manualmente às Minhas Caixas: {label}"),
    );
    let _ = app.emit("speakers-updated", ());
    Ok(label)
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

    // Fecha scanner e todas as sessões BLE com segurança antes de disparar o instalador (/UPDATE /AUTO_RESTART)
    if let Ok(mut sc) = state.scanner.lock() {
        if let Some(s) = sc.take() {
            s.stop();
        }
    }
    {
        let mut sessions_guard = state.sessions.lock().await;
        for (_, old_sess) in sessions_guard.drain() {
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
        .inner_size(472.0, 740.0)
        .min_inner_size(420.0, 580.0)
        .resizable(true)
        .center()
        .background_color(tauri::window::Color(0x08, 0x09, 0x0B, 0xFF))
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
                            "Scanner BLE continuo (0x0057 + 0xFDDF, TTL 180s) iniciado no adaptador Windows",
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

                    // Poll leve de bateria real SOMENTE nas sessoes GATT ja abertas (fora de grupo OU em Auracast,
                    // onde o Teste #7B comprovou sobrevivencia 100% do BLE durante audio). Pula PartyBoost ativo.
                    // NUNCA abre conexoes BLE extras em segundo plano para nao competir com comandos do usuario!
                    let should_poll_active = st
                        .last_active_batt_poll
                        .lock()
                        .ok()
                        .and_then(|g| *g)
                        .map(|t| t.elapsed() >= ACTIVE_BATT_POLL_INTERVAL)
                        .unwrap_or(true);
                    if should_poll_active {
                        if let Ok(mut sg) = st.sessions.try_lock() {
                            let mut dead_keys: Vec<String> = Vec::new();
                            let keys: Vec<String> = sg.keys().cloned().collect();
                            for k in keys {
                                if let Some(act) = sg.get_mut(&k) {
                                    if should_poll_session_battery(
                                        act.last_info.role,
                                        act.auracast_active,
                                    ) {
                                        match tokio::time::timeout(
                                            Duration::from_secs(4),
                                            act.session.read_battery(),
                                        )
                                        .await
                                        {
                                            Ok(Ok(bat)) => {
                                                act.last_info.battery = Some(bat);
                                                st.update_saved_battery(
                                                    &act.ble_mac,
                                                    act.pid,
                                                    None,
                                                    act.last_info.classic_mac.as_deref(),
                                                    bat,
                                                );
                                            }
                                            Ok(Err(e)) if e.is_session_dead() => {
                                                st.push_log(
                                                    "INFO",
                                                    &act.ble_mac,
                                                    format!("Sessao BLE encerrada pelo firmware detectada no monitor ({e})"),
                                                );
                                                dead_keys.push(k);
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            for dk in dead_keys {
                                if let Some(dead) = sg.remove(&dk) {
                                    dead.session.close();
                                }
                            }
                            st.sync_sessions_ui_cache(&sg);
                            if let Ok(mut lp) = st.last_active_batt_poll.lock() {
                                *lp = Some(Instant::now());
                            }
                        }
                    }

                    let live_jbl: Vec<DiscoveredSpeaker> = st
                        .scanner
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|s| s.snapshot(BLE_TTL)))
                        .unwrap_or_default();

                    let open_snaps: Vec<(String, u16, Option<String>, Option<BatteryReading>)> = st
                        .snapshot_sessions_nonblocking()
                        .into_iter()
                        .map(|(_, mac, pid, _, info)| (mac, pid, info.classic_mac, info.battery))
                        .collect();

                    if cfg.battery_alert_enabled {
                        // A) Verifica caixas JBL detectadas no BLE / sessões GATT abertas
                        let saved_list = st.saved.lock().map(|g| g.clone()).unwrap_or_default();

                        let mut known_jbl_macs: Vec<String> = Vec::new();
                        for sp in &live_jbl {
                            // Anti-poluicao: NUNCA dispara alerta de bateria para caixa de vizinho/nao conectada!
                            if !is_owned_or_connected_for_alert(sp, &saved_list, &open_snaps) {
                                continue;
                            }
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

                            let live_open_batt = open_snaps.iter().find_map(|(amac, apid, aclassic, ab)| {
                                let b = (*ab)?;
                                if same_identity(
                                    *apid,
                                    compute_crc_from_classic(aclassic.as_deref()),
                                    aclassic.as_deref(),
                                    amac,
                                    sp.adv.pid,
                                    sp.adv.classic_mac_crc,
                                    live_classic,
                                    &sp.ble_mac,
                                ) {
                                    Some(b)
                                } else {
                                    None
                                }
                            });

                            let (pct, charging) = if let Some(ab) = live_open_batt {
                                (ab.percent, ab.charging)
                            } else if let Some(exact) = sp.adv.exact_battery_percent {
                                (exact, sp.adv.exact_charging.unwrap_or(false))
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
            start_multi_group,
            stop_multi_group,
            resync_partyboost_speaker,
            set_simple_eq,
            set_5band_eq,
            set_7band_eq,
            set_preset_eq,
            remove_saved_speaker,
            restore_dismissed_speakers,
            add_nearby_speaker,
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
            audio_sync::audio_sync_get_state,
            audio_sync::audio_sync_refresh_devices,
            audio_sync::audio_sync_get_telemetry,
            audio_sync::audio_sync_select_devices,
            audio_sync::audio_sync_toggle_routing,
            audio_sync::audio_sync_enable_bridge,
            audio_sync::audio_sync_open_fxsound,
            audio_sync::audio_sync_set_offset,
            audio_sync::audio_sync_set_pulse,
            audio_sync::audio_sync_set_hw_volume,
            audio_sync::audio_sync_set_master_volume,
            audio_sync::audio_sync_equalize_volumes,
            audio_sync::audio_sync_set_channel_dsp,
            audio_sync::audio_sync_save_preset,
            audio_sync::audio_sync_load_preset,
            audio_sync::audio_sync_delete_preset,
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
            if let Ok(mut am) = st.audio_sync.lock() {
                am.stop_on_exit();
            }
            if let Ok(mut sc) = st.scanner.lock() {
                if let Some(s) = sc.take() {
                    s.stop();
                }
            }
            if let Ok(mut sg) = st.sessions.try_lock() {
                for (_, a) in sg.drain() {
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
            image_path: resolve_speaker_image("flip7", 0x01),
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
    fn purges_phantom_pid_0000_entries_from_saved_devices() {
        let mut phantom = mk_flip7_saved("20:18:5B:7B:C9:F9", "JBL Unknown (0x0000)", None);
        phantom.pid = 0;
        phantom.classic_mac = None;
        phantom.slug = "pid_0000".to_string();

        let mut list = vec![
            mk_flip7_saved("55:B9:AC:C0:2D:37", "JBL Flip 7 de Arthur.", Some(100)),
            phantom,
        ];
        assert!(deduplicate_saved(&mut list));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].pid, 0x2107);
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

    #[test]
    fn panel_open_never_tries_gatt_on_group_speaker_without_open_session() {
        let mut card = SpeakerCardDto {
            ble_mac: "55:18:5B:7B:C9:F9".to_string(),
            ble_address_is_random: true,
            classic_mac: Some("20:18:5B:7B:C9:F9".to_string()),
            classic_mac_crc: Some(0x4DD2),
            pid: 0x20DC,
            mid: 0x01,
            display_name: "JBL Xtreme 4A".to_string(),
            model_name: "JBL Xtreme 4".to_string(),
            slug: "xtreme4".to_string(),
            color: "Black".to_string(),
            image_path: resolve_speaker_image("xtreme4", 0x01),
            rssi_dbm: -55,
            online: true,
            is_ble_connectable: true, // mesmo se 1 beacon ainda marcar connectable em grupo
            is_a2dp_connected: true,
            is_gatt_session_open: false,
            role: DeviceRole::Slave,
            auracast_active: false,
            supports_partyboost: true,
            supports_auracast: true,
            eq_engine: EqEngine::Advanced5BandBiquad,
            battery_percent: Some(70),
            battery_charging: Some(false),
            battery_coarse_3bit: Some(5),
            firmware: Some("0.6.5.0".to_string()),
        };
        // Em grupo como Slave sem sessao aberta -> nao tenta GATT (protege a sessao aberta da Boombox 3!)
        assert!(!should_attempt_gatt_on_panel_open(&card));

        // Em grupo como Master conectavel (ex.: Boombox 3 Master!) -> tenta GATT normalmente
        card.role = DeviceRole::Master;
        assert!(should_attempt_gatt_on_panel_open(&card));

        // Master mas BLE bloqueado (ADV_NONCONN) -> modo visualizacao sem travar
        card.is_ble_connectable = false;
        assert!(!should_attempt_gatt_on_panel_open(&card));

        // Se a propria caixa ja tem sessao aberta -> permite abrir/reusar sessao viva
        card.is_gatt_session_open = true;
        assert!(should_attempt_gatt_on_panel_open(&card));

        // Fora de grupo e conectavel -> abre GATT normalmente
        card.is_gatt_session_open = false;
        card.is_ble_connectable = true;
        card.role = DeviceRole::Normal;
        assert!(should_attempt_gatt_on_panel_open(&card));

        // Em Auracast Slave mas BLE conectavel (Teste #7B: Flip 7 sobrevive 100%!) -> permite abrir GATT
        card.role = DeviceRole::Slave;
        card.auracast_active = true;
        assert!(should_attempt_gatt_on_panel_open(&card));
    }

    #[test]
    fn battery_poller_allows_idle_and_auracast_but_skips_active_partyboost() {
        assert!(should_poll_session_battery(None, false));
        assert!(should_poll_session_battery(Some(DeviceRole::Normal), false));
        // PartyBoost ativo: nao incomoda o tunel
        assert!(!should_poll_session_battery(Some(DeviceRole::Master), false));
        assert!(!should_poll_session_battery(Some(DeviceRole::Slave), false));
        // Auracast ativo (Teste #7B): BLE sobrevive 100% durante audio
        assert!(should_poll_session_battery(Some(DeviceRole::Master), true));
        assert!(should_poll_session_battery(Some(DeviceRole::Slave), true));
    }

    #[test]
    fn stop_order_puts_slaves_before_masters_and_open_sessions_first() {
        let mk = |name: &str, role: DeviceRole, open: bool| SpeakerCardDto {
            ble_mac: format!("AA:BB:CC:DD:EE:{:02X}", name.len()),
            ble_address_is_random: true,
            classic_mac: None,
            classic_mac_crc: None,
            pid: 0x20DC,
            mid: 1,
            display_name: name.to_string(),
            model_name: name.to_string(),
            slug: "xtreme4".to_string(),
            color: "Black".to_string(),
            image_path: String::new(),
            rssi_dbm: -50,
            online: true,
            is_ble_connectable: true,
            is_a2dp_connected: false,
            is_gatt_session_open: open,
            role,
            auracast_active: true,
            supports_partyboost: true,
            supports_auracast: true,
            eq_engine: EqEngine::Advanced5BandBiquad,
            battery_percent: None,
            battery_charging: None,
            battery_coarse_3bit: None,
            firmware: None,
        };
        let mut cards = vec![
            mk("Xtreme 4 Master", DeviceRole::Master, true),
            mk("Flip 7 Slave", DeviceRole::Slave, true),
        ];
        sort_cards_for_stop(&mut cards);
        assert_eq!(cards[0].display_name, "Flip 7 Slave");
        assert_eq!(cards[1].display_name, "Xtreme 4 Master");
    }

    #[test]
    fn partyboost_lock_message_is_clear_about_jbl_firmware_limitation() {
        let msg = partyboost_firmware_lock_message("JBL Boombox 3 de Arthur.");
        assert!(msg.contains("PartyBoost"));
        assert!(msg.contains("JBL"));
        assert!(msg.contains("não é falha do Auralis"));
        assert!(msg.contains("Auracast"));
    }

    #[test]
    fn canonical_keys_keep_boombox3_xtreme4_and_flip7_distinct_in_multi_session_map() {
        let k_bb3 = canonical_dismiss_key(0x206D, Some(0xE423), Some("E8:26:CF:D5:38:74"), "55:26:CF:D5:38:74");
        let k_x4 = canonical_dismiss_key(0x20DC, Some(0x4DD2), Some("20:18:5B:7B:C9:F9"), "55:18:5B:7B:C9:F9");
        let k_f7_a = canonical_dismiss_key(0x2107, Some(0x8F4A), Some("50:1B:6A:FC:55:8D"), "6F:4D:D1:10:93:A0");
        let k_f7_b = canonical_dismiss_key(0x2107, Some(0x8F4A), Some("50:1B:6A:FC:55:8D"), "6E:7C:99:EC:7E:F0");
        assert_ne!(k_bb3, k_x4);
        assert_ne!(k_x4, k_f7_a);
        assert_eq!(k_f7_a, k_f7_b, "Flip 7 com MAC BLE rotacionado deve mapear para a mesma chave canonica");
    }

    #[test]
    fn extracts_roles_from_0x16_and_0x6b_responses() {
        let off_frames = vec![AaFrame {
            cmd: 0x6B,
            payload: vec![0x00],
            raw: vec![0xAA, 0x6B, 0x01, 0x00],
            complete: true,
        }];
        assert_eq!(
            extract_role_from_frames(&off_frames, LinkMode::Off),
            DeviceRole::Normal
        );

        let slave_frames = vec![AaFrame {
            cmd: 0x16,
            payload: vec![0x02],
            raw: vec![0xAA, 0x16, 0x01, 0x02],
            complete: true,
        }];
        assert_eq!(
            extract_role_from_frames(&slave_frames, LinkMode::PartyBoost),
            DeviceRole::Slave
        );

        // Regressao real da Xtreme 4: 0x16 (Slave=0x02) seguido de 0x6B (PartyBoost=0x01)
        // NAO pode confundir 0x6B=0x01 (LinkMode) com Master!
        let mixed_frames = vec![
            AaFrame {
                cmd: 0x16,
                payload: vec![0x02],
                raw: vec![0xAA, 0x16, 0x01, 0x02],
                complete: true,
            },
            AaFrame {
                cmd: 0x6B,
                payload: vec![0x01],
                raw: vec![0xAA, 0x6B, 0x01, 0x01],
                complete: true,
            },
        ];
        assert_eq!(
            extract_role_from_frames(&mixed_frames, LinkMode::PartyBoost),
            DeviceRole::Slave
        );

        let empty: Vec<AaFrame> = Vec::new();
        assert_eq!(extract_role_from_frames(&empty, LinkMode::Off), DeviceRole::Normal);
        assert_eq!(
            extract_role_from_frames(&empty, LinkMode::PartyBoost),
            DeviceRole::Master
        );
    }

    #[test]
    fn push_log_persists_to_auralis_log_file() {
        let st = AppState::new();
        let marker = format!("diag-test-{}", now_epoch_ms());
        st.push_log("INFO", "TEST", &marker);
        let content = std::fs::read_to_string(&st.log_path).expect("auralis.log deve existir");
        assert!(content.contains(&marker));
    }

    #[test]
    fn neighbor_ble_speaker_is_ignored_unless_bt_connected_or_saved() {
        use jbl_core::ble_adv::{AudioChannel, HarmanAdvData};
        use jbl_core::transport::scanner::PairedClassicDevice;

        let mk_disc = |pid: u16, crc: u16, ble: &str, paired: Option<(&str, bool)>| DiscoveredSpeaker {
            ble_address: 0x1122_3344_5566,
            ble_mac: ble.to_string(),
            ble_address_is_random: true,
            rssi_dbm: -52,
            is_ble_connectable: true,
            adv_name: "JBL Vizinho".to_string(),
            model_name: "JBL Charge 5".to_string(),
            slug: "charge5".to_string(),
            color: "Black".to_string(),
            supports_partyboost: true,
            supports_auracast: false,
            adv: HarmanAdvData {
                pid,
                mid: 0x01,
                harman_connectable: true,
                channel: AudioChannel::Party,
                battery_coarse_3bit: 1,
                exact_battery_percent: None,
                exact_charging: None,
                role: DeviceRole::Normal,
                host_name_crc: 0,
                classic_mac_crc: Some(crc),
                adv_auracast_supported: false,
                adv_auracast_active: false,
                allow_party: true,
                streaming: false,
                stereo_group_id: None,
                is_format6_fddf: false,
                raw_hex: String::new(),
            },
            paired_classic: paired.map(|(cm, conn)| PairedClassicDevice {
                classic_mac: cm.to_string(),
                classic_mac_u64: parse_mac_str(cm).unwrap_or(0),
                classic_mac_crc: crc,
                name: "JBL Teste".to_string(),
                is_connected: conn,
            }),
            last_seen: Some(Instant::now()),
        };

        let empty_saved: Vec<SavedSpeaker> = Vec::new();
        let empty_open: Vec<(String, String, u16, bool, SpeakerDevInfo)> = Vec::new();
        let empty_snaps: Vec<(String, u16, Option<String>, Option<BatteryReading>)> = Vec::new();

        // 1) Caixa de vizinho (nao pareada, nao conectada, nao salva) -> IGNORADA!
        let neighbor = mk_disc(0x2040, 0x1234, "AA:BB:CC:DD:EE:01", None);
        assert!(!is_owned_or_connected_speaker(&neighbor, &empty_saved, &empty_open));
        assert!(!is_owned_or_connected_for_alert(&neighbor, &empty_saved, &empty_snaps));

        // 2) Caixa pareada no Windows, mas DESCONECTADA (ex.: Book Go vendo caixas da casa) -> IGNORADA!
        let paired_disconnected = mk_disc(
            0x206D,
            0xE423,
            "55:26:CF:D5:38:74",
            Some(("E8:26:CF:D5:38:74", false)),
        );
        assert!(!is_owned_or_connected_speaker(&paired_disconnected, &empty_saved, &empty_open));
        assert!(!is_owned_or_connected_for_alert(&paired_disconnected, &empty_saved, &empty_snaps));

        // 3) Caixa CONECTADA no Bluetooth do Windows -> ACEITA automaticamente!
        let bt_connected = mk_disc(
            0x20DC,
            0x4DD2,
            "55:18:5B:7B:C9:F9",
            Some(("20:18:5B:7B:C9:F9", true)),
        );
        assert!(is_owned_or_connected_speaker(&bt_connected, &empty_saved, &empty_open));
        assert!(is_owned_or_connected_for_alert(&bt_connected, &empty_saved, &empty_snaps));

        // 4) Caixa ja salva pelo dono (ex.: Flip 7 Slave no Auracast com A2DP desconectado) -> PRESERVADA!
        let mut flip_saved = mk_flip7_saved("46:5B:D7:8B:62:0A", "JBL Flip 7 de Arthur.", Some(80));
        flip_saved.classic_mac_crc = Some(0x8F4A);
        let flip_slave = mk_disc(
            0x2107,
            0x8F4A,
            "6E:7C:99:EC:7E:F0", // mesmo com MAC BLE rotacionado!
            Some(("50:1B:6A:FC:55:8D", false)),
        );
        assert!(is_owned_or_connected_speaker(&flip_slave, &[flip_saved.clone()], &empty_open));
        assert!(is_owned_or_connected_for_alert(&flip_slave, &[flip_saved], &empty_snaps));
    }

    #[tokio::test]
    async fn build_snapshot_never_blocks_when_sessions_mutex_is_locked() {
        let st = AppState::new();
        // Simula outra task segurando `st.sessions` durante uma operacao BLE lenta
        let _held_guard = st.sessions.lock().await;
        let res = tokio::time::timeout(Duration::from_millis(250), st.build_snapshot()).await;
        assert!(
            res.is_ok(),
            "build_snapshot() (Ctrl+R / UI refresh) NUNCA pode travar quando sessions estiver em uso!"
        );
    }
}
