//! `jbl-core` — Engine nativa em Rust para comunicacao real (BLE + WinRT GATT) com caixas JBL Portable no Windows.

pub mod ble_adv;
pub mod catalog;
pub mod catalog_assets;
pub mod controller;
pub mod crc16;
pub mod protocol;
pub mod transport;

pub use ble_adv::{AudioChannel, DeviceRole, HarmanAdvData};
pub use catalog::{
    color_name, lookup_product, speaker_image_path, EqEngine, EqPresetProfile, ProductSpec,
    WireProtocol,
};
pub use controller::{ControlError, JblSpeakerSession, LinkMode};
pub use crc16::{crc16_ibm, crc16_mac_u64, format_mac, parse_mac_str};
pub use protocol::aa::{AaFrame, BatteryReading, SpeakerDevInfo};
pub use protocol::eq::{Advanced5BandEqState, Advanced7BandEqState, SimpleEqState};
pub use transport::bt_battery::{list_windows_bt_batteries, BtPeripheralBattery};
pub use transport::gatt::{GattError, JblGattConnection};
pub use transport::scanner::{
    find_jbl_speaker, list_paired_classic_devices, scan_jbl_speakers, speaker_identity_key,
    ContinuousBleScanner, DiscoveredSpeaker, PairedClassicDevice, ScanError,
};
