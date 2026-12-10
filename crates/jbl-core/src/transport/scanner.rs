//! Scanner BLE continuo usando WinRT nativo (`BluetoothLEAdvertisementWatcher`)
//! + correlacao com dispositivos pareados no Windows Classic via CRC-16/IBM.

use crate::ble_adv::{
    parse_harman_mfg_0057, parse_harman_service_data_fddf, HarmanAdvData,
    BLE_AD_TYPE_SERVICE_DATA_16, HARMAN_COMPANY_ID, HARMAN_SERVICE_DATA_P4,
};
use crate::catalog::{color_name, lookup_product};
use crate::crc16::{crc16_mac_u64, format_mac};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisement, BluetoothLEAdvertisementReceivedEventArgs,
    BluetoothLEAdvertisementType, BluetoothLEAdvertisementWatcher, BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::{BluetoothAddressType, BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("Erro WinRT ao operar scanner Bluetooth: {0}")]
    WinRt(#[from] windows::core::Error),
    #[error("Falha na thread de scan: {0}")]
    Join(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedClassicDevice {
    pub classic_mac: String,
    pub classic_mac_u64: u64,
    pub classic_mac_crc: u16,
    pub name: String,
    pub is_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredSpeaker {
    pub ble_address: u64,
    pub ble_mac: String,
    pub ble_address_is_random: bool,
    pub rssi_dbm: i16,
    pub is_ble_connectable: bool,
    pub adv_name: String,
    pub model_name: String,
    pub slug: String,
    pub color: String,
    pub supports_partyboost: bool,
    pub supports_auracast: bool,
    pub adv: HarmanAdvData,
    /// Preenchido se correlacionado com dispositivo pareado no Windows Classic.
    pub paired_classic: Option<PairedClassicDevice>,
    #[serde(skip)]
    pub last_seen: Option<Instant>,
}

/// Chave canonica estavel de identidade de uma caixa JBL.
/// Modelos como a Flip 7 rotacionam o MAC BLE aleatorio a cada reinicio ou modo de pareamento,
/// mas mantem `pid` + `classic_mac_crc` (CRC-16/IBM do MAC Classic) constantes no anuncio `0x0057`.
pub fn speaker_identity_key(pid: u16, classic_mac_crc: Option<u16>, ble_addr: u64) -> u64 {
    match classic_mac_crc {
        Some(crc) if crc != 0 => (1u64 << 63) | ((pid as u64) << 16) | (crc as u64),
        _ => ble_addr & !(1u64 << 63),
    }
}

fn upsert_discovered(
    map: &mut HashMap<u64, DiscoveredSpeaker>,
    speaker: DiscoveredSpeaker,
    is_scan_response: bool,
    sticky_connectable: bool,
) {
    let key = speaker_identity_key(
        speaker.adv.pid,
        speaker.adv.classic_mac_crc,
        speaker.ble_address,
    );
    let fallback_key = speaker.ble_address & !(1u64 << 63);
    if key != fallback_key {
        map.remove(&fallback_key);
    }

    match map.get_mut(&key) {
        Some(existing) => {
            let keep_name = if speaker.adv_name.is_empty() {
                existing.adv_name.clone()
            } else {
                speaker.adv_name.clone()
            };
            // Em scan continuo (`sticky_connectable == false`), `paired_classic` vem do cache atualizado do Windows:
            // se o dispositivo tem `classic_mac_crc` e o Windows nao reporta mais pareamento, nao reter dado obsoleto.
            let keep_paired = if !sticky_connectable && speaker.adv.classic_mac_crc.is_some() {
                speaker.paired_classic.clone()
            } else {
                speaker
                    .paired_classic
                    .clone()
                    .or_else(|| existing.paired_classic.clone())
            };
            let keep_connectable = if sticky_connectable {
                existing.is_ble_connectable || speaker.is_ble_connectable
            } else if is_scan_response {
                // ScanResponse (adv_type=4) nao deve sobrescrever is_ble_connectable para false
                existing.is_ble_connectable || speaker.is_ble_connectable
            } else {
                speaker.is_ble_connectable
            };
            *existing = speaker;
            existing.adv_name = keep_name;
            existing.paired_classic = keep_paired;
            existing.is_ble_connectable = keep_connectable;
        }
        None => {
            map.insert(key, speaker);
        }
    }
}

/// Lista todos os dispositivos Bluetooth Classic pareados no Windows (incluindo status A2DP/conectado).
pub fn list_paired_classic_devices() -> Result<Vec<PairedClassicDevice>, ScanError> {
    let selector = BluetoothDevice::GetDeviceSelector()?;
    let infos = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()?;
    let mut out = Vec::new();

    for i in 0..infos.Size()? {
        let info = infos.GetAt(i)?;
        let id = info.Id()?;
        if let Ok(dev) = BluetoothDevice::FromIdAsync(&id)?.get() {
            let mac_u64 = dev.BluetoothAddress().unwrap_or(0);
            if mac_u64 != 0 {
                let name = dev.Name().map(|h| h.to_string()).unwrap_or_default();
                let is_connected = dev
                    .ConnectionStatus()
                    .map(|s| s == BluetoothConnectionStatus::Connected)
                    .unwrap_or(false);
                out.push(PairedClassicDevice {
                    classic_mac: format_mac(mac_u64),
                    classic_mac_u64: mac_u64,
                    classic_mac_crc: crc16_mac_u64(mac_u64),
                    name,
                    is_connected,
                });
            }
            let _ = dev.Close();
        }
    }

    Ok(out)
}

/// Faz uma varredura BLE ativa por `duration`, retornando todas as caixas JBL (`0x0057`) detectadas.
pub async fn scan_jbl_speakers(duration: Duration) -> Result<Vec<DiscoveredSpeaker>, ScanError> {
    tokio::task::spawn_blocking(move || scan_jbl_speakers_blocking(duration, None))
        .await
        .map_err(|e| ScanError::Join(e.to_string()))?
}

/// Procura uma caixa JBL especifica por MAC BLE ou trecho do nome/modelo,
/// retornando assim que um anuncio conectavel aparecer (ate `max_duration`).
pub async fn find_jbl_speaker(
    query: String,
    max_duration: Duration,
) -> Result<Option<DiscoveredSpeaker>, ScanError> {
    tokio::task::spawn_blocking(move || {
        let list = scan_jbl_speakers_blocking(max_duration, Some(query.clone()))?;
        let q = query.to_lowercase();
        let target_mac = crate::crc16::parse_mac_str(&query);
        let found = list.into_iter().find(|s| matches_query(s, &q, target_mac));
        Ok(found)
    })
    .await
    .map_err(|e| ScanError::Join(e.to_string()))?
}

fn matches_query(s: &DiscoveredSpeaker, q_lower: &str, target_mac: Option<u64>) -> bool {
    if let Some(m) = target_mac {
        return s.ble_address == m;
    }
    s.model_name.to_lowercase().contains(q_lower)
        || s.adv_name.to_lowercase().contains(q_lower)
        || s.slug.to_lowercase().contains(q_lower)
        || s.ble_mac.to_lowercase() == q_lower
        || s.paired_classic
            .as_ref()
            .map(|p| {
                p.name.to_lowercase().contains(q_lower)
                    || p.classic_mac.to_lowercase() == q_lower
            })
            .unwrap_or(false)
}

/// Extrai anuncio Harman de um pacote BLE recebido pelo Windows:
/// 1) Prioridade para Manufacturer Data `0x0057` (Format 2/4 — todas as caixas Vimicro `0xAA`).
/// 2) Fallback para Service Data `0xFDDF` (Format 6 — geracao 2025/2026+ Protocolo 4).
fn extract_harman_adv(adv: &BluetoothLEAdvertisement) -> Option<HarmanAdvData> {
    if let Ok(mfgs) = adv.ManufacturerData() {
        if let Ok(count) = mfgs.Size() {
            for i in 0..count {
                if let Ok(item) = mfgs.GetAt(i) {
                    if item.CompanyId().ok() == Some(HARMAN_COMPANY_ID) {
                        if let Ok(buf) = item.Data() {
                            if let Ok(len) = buf.Length() {
                                if len > 0 {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let mut bytes = vec![0u8; len as usize];
                                        if reader.ReadBytes(&mut bytes).is_ok() {
                                            if let Some(parsed) = parse_harman_mfg_0057(&bytes) {
                                                return Some(parsed);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(sections) = adv.DataSections() {
        if let Ok(count) = sections.Size() {
            let uuid_le = HARMAN_SERVICE_DATA_P4.to_le_bytes();
            for i in 0..count {
                if let Ok(sec) = sections.GetAt(i) {
                    if sec.DataType().ok() == Some(BLE_AD_TYPE_SERVICE_DATA_16) {
                        if let Ok(buf) = sec.Data() {
                            if let Ok(len) = buf.Length() {
                                if len >= 6 {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let mut bytes = vec![0u8; len as usize];
                                        if reader.ReadBytes(&mut bytes).is_ok()
                                            && bytes[0] == uuid_le[0]
                                            && bytes[1] == uuid_le[1]
                                        {
                                            if let Some(parsed) =
                                                parse_harman_service_data_fddf(&bytes[2..])
                                            {
                                                return Some(parsed);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

fn scan_jbl_speakers_blocking(
    duration: Duration,
    early_stop_query: Option<String>,
) -> Result<Vec<DiscoveredSpeaker>, ScanError> {
    let paired = list_paired_classic_devices().unwrap_or_default();
    let paired_by_crc: HashMap<u16, PairedClassicDevice> = paired
        .into_iter()
        .map(|d| (d.classic_mac_crc, d))
        .collect();

    let found: Arc<Mutex<HashMap<u64, DiscoveredSpeaker>>> = Arc::new(Mutex::new(HashMap::new()));
    let found_cb = Arc::clone(&found);
    let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_cb = Arc::clone(&stop_flag);
    let query_lower = early_stop_query.as_ref().map(|q| q.to_lowercase());
    let query_mac = early_stop_query.as_deref().and_then(crate::crc16::parse_mac_str);

    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    let _ = watcher.SetAllowExtendedAdvertisements(true);

    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_sender, args| {
        let Some(args) = args.as_ref() else {
            return Ok(());
        };
        let adv = args.Advertisement()?;
        let Some(harman) = extract_harman_adv(&adv) else {
            return Ok(());
        };

        let ble_addr = args.BluetoothAddress()?;
        let is_random = args
            .BluetoothAddressType()
            .map(|t| t == BluetoothAddressType::Random)
            .unwrap_or(true);
        let adv_type = args.AdvertisementType().ok();
        let is_scan_response = adv_type == Some(BluetoothLEAdvertisementType::ScanResponse);
        let is_connectable = args.IsConnectable().unwrap_or(false)
            || matches!(
                adv_type,
                Some(BluetoothLEAdvertisementType::ConnectableUndirected)
                    | Some(BluetoothLEAdvertisementType::ConnectableDirected)
            );
        let rssi = args.RawSignalStrengthInDBm().unwrap_or(-127);
        let local_name = adv.LocalName().map(|h| h.to_string()).unwrap_or_default();

        let spec = lookup_product(harman.pid);
        let model_name = spec
            .map(|s| s.model_name.to_string())
            .unwrap_or_else(|| format!("JBL Unknown (0x{:04X})", harman.pid));
        let slug = spec
            .map(|s| s.slug.to_string())
            .unwrap_or_else(|| format!("pid_{:04x}", harman.pid));

        // Isolamento rigoroso de protocolo baseado no catalogo corrigido (Boombox 3 NUNCA Auracast!)
        let (supports_partyboost, supports_auracast) = if let Some(s) = spec {
            (s.supports_partyboost, s.supports_auracast)
        } else if harman.is_format6_fddf {
            (false, true)
        } else {
            (true, harman.adv_auracast_supported)
        };

        let paired_classic = harman
            .classic_mac_crc
            .and_then(|crc| paired_by_crc.get(&crc).cloned());

        let speaker = DiscoveredSpeaker {
            ble_address: ble_addr,
            ble_mac: format_mac(ble_addr),
            ble_address_is_random: is_random,
            rssi_dbm: rssi,
            is_ble_connectable: is_connectable,
            adv_name: local_name,
            model_name,
            slug,
            color: color_name(harman.pid, harman.mid).to_string(),
            supports_partyboost,
            supports_auracast,
            adv: harman,
            paired_classic,
            last_seen: Some(Instant::now()),
        };

        let should_stop = if let Some(ref ql) = query_lower {
            speaker.is_ble_connectable && matches_query(&speaker, ql, query_mac)
        } else {
            false
        };

        if let Ok(mut map) = found_cb.lock() {
            upsert_discovered(&mut map, speaker, is_scan_response, true);
        }

        if should_stop {
            stop_cb.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(())
    });

    let token = watcher.Received(&handler)?;
    watcher.Start()?;
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if stop_flag.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    watcher.Stop()?;
    let _ = watcher.RemoveReceived(token);

    let mut list: Vec<DiscoveredSpeaker> = found
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();
    list.sort_by(|a, b| b.rssi_dbm.cmp(&a.rssi_dbm));
    Ok(list)
}

/// Scanner BLE continuo em background com TTL de 120s (espelhando `AppConfig.json` do Android)
/// e correlacao periodica com os dispositivos Bluetooth Classic pareados no Windows.
pub struct ContinuousBleScanner {
    watcher: BluetoothLEAdvertisementWatcher,
    token: windows::Foundation::EventRegistrationToken,
    devices: Arc<Mutex<HashMap<u64, DiscoveredSpeaker>>>,
    paired_cache: Arc<Mutex<HashMap<u16, PairedClassicDevice>>>,
    stop_refresh: Arc<std::sync::atomic::AtomicBool>,
}

unsafe impl Send for ContinuousBleScanner {}
unsafe impl Sync for ContinuousBleScanner {}

impl ContinuousBleScanner {
    /// Inicia o watcher BLE continuo imediatamente.
    /// `on_change` e chamado sempre que um anuncio Harman 0x0057 atualiza a lista.
    pub fn start<F>(on_change: F) -> Result<Self, ScanError>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let initial_paired: HashMap<u16, PairedClassicDevice> =
            list_paired_classic_devices()
                .unwrap_or_default()
                .into_iter()
                .map(|d| (d.classic_mac_crc, d))
                .collect();

        let paired_cache = Arc::new(Mutex::new(initial_paired));
        let devices: Arc<Mutex<HashMap<u64, DiscoveredSpeaker>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let stop_refresh = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let notify = Arc::new(on_change);

        // Thread leve atualiza status A2DP do Windows Classic a cada 4 segundos e notifica UI ao conectar/desconectar
        {
            let paired_bg = Arc::clone(&paired_cache);
            let devices_bg = Arc::clone(&devices);
            let stop_bg = Arc::clone(&stop_refresh);
            let notify_bg = Arc::clone(&notify);
            std::thread::spawn(move || {
                while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(4));
                    if stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(list) = list_paired_classic_devices() {
                        let map: HashMap<u16, PairedClassicDevice> =
                            list.into_iter().map(|d| (d.classic_mac_crc, d)).collect();
                        let mut changed = false;
                        if let Ok(mut pc) = paired_bg.lock() {
                            if pc.len() != map.len()
                                || map.iter().any(|(k, v)| {
                                    pc.get(k)
                                        .map(|old| old.is_connected != v.is_connected)
                                        .unwrap_or(true)
                                })
                            {
                                changed = true;
                            }
                            *pc = map.clone();
                        }
                        if let Ok(mut devs) = devices_bg.lock() {
                            for sp in devs.values_mut() {
                                let next_paired = sp
                                    .adv
                                    .classic_mac_crc
                                    .and_then(|crc| map.get(&crc).cloned());
                                let prev_conn = sp
                                    .paired_classic
                                    .as_ref()
                                    .map(|p| p.is_connected)
                                    .unwrap_or(false);
                                let next_conn = next_paired
                                    .as_ref()
                                    .map(|p| p.is_connected)
                                    .unwrap_or(false);
                                if prev_conn != next_conn {
                                    changed = true;
                                }
                                sp.paired_classic = next_paired;
                            }
                        }
                        if changed {
                            notify_bg();
                        }
                    }
                }
            });
        }

        let devices_cb = Arc::clone(&devices);
        let paired_cb = Arc::clone(&paired_cache);

        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
        let _ = watcher.SetAllowExtendedAdvertisements(true);

        let handler = TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let adv = args.Advertisement()?;
            let Some(harman) = extract_harman_adv(&adv) else {
                return Ok(());
            };

            let ble_addr = args.BluetoothAddress()?;
            let is_random = args
                .BluetoothAddressType()
                .map(|t| t == BluetoothAddressType::Random)
                .unwrap_or(true);
            let adv_type = args.AdvertisementType().ok();
            let is_scan_response = adv_type == Some(BluetoothLEAdvertisementType::ScanResponse);
            let is_connectable = args.IsConnectable().unwrap_or(false)
                || matches!(
                    adv_type,
                    Some(BluetoothLEAdvertisementType::ConnectableUndirected)
                        | Some(BluetoothLEAdvertisementType::ConnectableDirected)
                );
            let rssi = args.RawSignalStrengthInDBm().unwrap_or(-127);
            let local_name = adv.LocalName().map(|h| h.to_string()).unwrap_or_default();

            let spec = lookup_product(harman.pid);
            let model_name = spec
                .map(|s| s.model_name.to_string())
                .unwrap_or_else(|| format!("JBL Unknown (0x{:04X})", harman.pid));
            let slug = spec
                .map(|s| s.slug.to_string())
                .unwrap_or_else(|| format!("pid_{:04x}", harman.pid));
            let (supports_partyboost, supports_auracast) = if let Some(s) = spec {
                (s.supports_partyboost, s.supports_auracast)
            } else if harman.is_format6_fddf {
                (false, true)
            } else {
                (true, harman.adv_auracast_supported)
            };

            let paired_classic = harman.classic_mac_crc.and_then(|crc| {
                paired_cb
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&crc).cloned())
            });

            let speaker = DiscoveredSpeaker {
                ble_address: ble_addr,
                ble_mac: format_mac(ble_addr),
                ble_address_is_random: is_random,
                rssi_dbm: rssi,
                is_ble_connectable: is_connectable,
                adv_name: local_name,
                model_name,
                slug,
                color: color_name(harman.pid, harman.mid).to_string(),
                supports_partyboost,
                supports_auracast,
                adv: harman,
                paired_classic,
                last_seen: Some(Instant::now()),
            };

            if let Ok(mut map) = devices_cb.lock() {
                upsert_discovered(&mut map, speaker, is_scan_response, false);
            }
            notify();
            Ok(())
        });

        let token = watcher.Received(&handler)?;
        watcher.Start()?;

        Ok(Self {
            watcher,
            token,
            devices,
            paired_cache,
            stop_refresh,
        })
    }

    /// Retorna snapshot atual das caixas vistas dentro do TTL (padrao 120s).
    pub fn snapshot(&self, ttl: Duration) -> Vec<DiscoveredSpeaker> {
        let now = Instant::now();
        let mut list: Vec<DiscoveredSpeaker> = self
            .devices
            .lock()
            .map(|mut map| {
                map.retain(|_, sp| {
                    sp.last_seen
                        .map(|t| now.saturating_duration_since(t) <= ttl)
                        .unwrap_or(false)
                });
                map.values().cloned().collect()
            })
            .unwrap_or_default();
        list.sort_by(|a, b| b.rssi_dbm.cmp(&a.rssi_dbm));
        list
    }

    pub fn paired_jbl_classic(&self) -> Vec<PairedClassicDevice> {
        self.paired_cache
            .lock()
            .map(|m| {
                m.values()
                    .filter(|d| d.name.to_lowercase().contains("jbl"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Remove uma caixa especifica do cache em memoria do scanner BLE.
    pub fn remove_speaker(
        &self,
        ble_mac: &str,
        classic_mac: Option<&str>,
        pid: Option<u16>,
        classic_mac_crc: Option<u16>,
    ) {
        if let Ok(mut map) = self.devices.lock() {
            map.retain(|_, sp| {
                let same_ble = sp.ble_mac.eq_ignore_ascii_case(ble_mac);
                let same_classic = classic_mac
                    .zip(sp.paired_classic.as_ref().map(|p| p.classic_mac.as_str()))
                    .map(|(a, b)| a.eq_ignore_ascii_case(b))
                    .unwrap_or(false);
                let same_pid_crc = pid
                    .zip(classic_mac_crc)
                    .filter(|(_, crc)| *crc != 0)
                    .map(|(p, crc)| sp.adv.pid == p && sp.adv.classic_mac_crc == Some(crc))
                    .unwrap_or(false);
                !(same_ble || same_classic || same_pid_crc)
            });
        }
    }

    pub fn stop(&self) {
        self.stop_refresh
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.watcher.Stop();
        let _ = self.watcher.RemoveReceived(self.token);
    }
}

impl Drop for ContinuousBleScanner {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ble_adv::{AudioChannel, DeviceRole};

    fn fake_flip7(ble_addr: u64, connectable: bool, rssi: i16) -> DiscoveredSpeaker {
        DiscoveredSpeaker {
            ble_address: ble_addr,
            ble_mac: format_mac(ble_addr),
            ble_address_is_random: true,
            rssi_dbm: rssi,
            is_ble_connectable: connectable,
            adv_name: "JBL Flip 7".to_string(),
            model_name: "JBL Flip 7".to_string(),
            slug: "flip7".to_string(),
            color: "Black".to_string(),
            supports_partyboost: false,
            supports_auracast: true,
            adv: HarmanAdvData {
                pid: 0x2107,
                mid: 0x01,
                harman_connectable: true,
                channel: AudioChannel::Unknown,
                battery_coarse_3bit: 7,
                exact_battery_percent: None,
                exact_charging: None,
                role: DeviceRole::Normal,
                host_name_crc: 0,
                classic_mac_crc: Some(0x8F4A),
                adv_auracast_supported: true,
                adv_auracast_active: false,
                allow_party: true,
                streaming: false,
                stereo_group_id: None,
                is_format6_fddf: false,
                raw_hex: String::new(),
            },
            paired_classic: None,
            last_seen: Some(Instant::now()),
        }
    }

    #[test]
    fn rotating_ble_mac_deduplicates_by_pid_and_classic_crc() {
        let mut map = HashMap::new();
        let mac1 = 0x6862_B0EB_3EFCu64;
        let mac2 = 0x55B9_ACC0_2D37u64;

        upsert_discovered(&mut map, fake_flip7(mac1, true, -58), false, false);
        assert_eq!(map.len(), 1);

        // Flip 7 reinicia / entra em modo pareamento e gira MAC BLE mantendo PID + classic_mac_crc
        upsert_discovered(&mut map, fake_flip7(mac2, true, -50), false, false);
        assert_eq!(map.len(), 1);
        let entry = map.values().next().unwrap();
        assert_eq!(entry.ble_address, mac2);
        assert_eq!(entry.ble_mac, "55:B9:AC:C0:2D:37");

        // ScanResponse (adv_type=4) com IsConnectable=false nao pode derrubar is_ble_connectable
        upsert_discovered(&mut map, fake_flip7(mac2, false, -51), true, false);
        let entry2 = map.values().next().unwrap();
        assert!(entry2.is_ble_connectable);
    }
}
