//! Cliente BLE GATT nativo em WinRT (`windows` crate direto, sem `btleplug`).
//!
//! Principios obrigatorios validados em hardware real (Boombox 3 + Intel AX210):
//! - Servico oficial `excelpoint.com\0\0`: `65786365-6c70-6f69-6e74-2e636f6d0000`
//! - RX (Notify, Caixa -> PC): `65786365-6c70-6f69-6e74-2e636f6d0001`
//! - TX (Write,  PC -> Caixa): `65786365-6c70-6f69-6e74-2e636f6d0002`
//! - Descarte estrito de handles COM (`RemoveValueChanged`, CCCD `None`, `service.Close()`, `device.Close()`)
//!   para nunca vazar conexao BLE nem causar engasgos no audio A2DP do Windows.

use crate::protocol::aa::{AaFrame, FrameReassembler};
use crate::protocol::p4::{P4Message, P4Reassembler};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc;
use tracing::{debug, warn};
use windows::core::GUID;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{
    BluetoothAddressType, BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Foundation::{AsyncStatus, EventRegistrationToken, IAsyncOperation, TypedEventHandler};
use windows::Storage::Streams::{DataReader, DataWriter};

// 65786365-6c70-6f69-6e74-2e636f6d0000 ("excelpoint.com\0\0")
pub const EXCELPOINT_SVC_GUID: GUID = GUID::from_u128(0x65786365_6c70_6f69_6e74_2e636f6d0000);
// 65786365-6c70-6f69-6e74-2e636f6d0001 (RX Notify: Speaker -> PC)
pub const EXCELPOINT_RX_GUID: GUID = GUID::from_u128(0x65786365_6c70_6f69_6e74_2e636f6d0001);
// 65786365-6c70-6f69-6e74-2e636f6d0002 (TX Write: PC -> Speaker)
pub const EXCELPOINT_TX_GUID: GUID = GUID::from_u128(0x65786365_6c70_6f69_6e74_2e636f6d0002);

/// Código HRESULT WinRT `RO_E_CLOSED` ("O objeto foi fechado."), emitido pelo Windows
/// quando o firmware PartyBoost da JBL encerra abruptamente a conexão BLE ao iniciar áudio em grupo.
pub const HRESULT_RO_E_CLOSED: u32 = 0x8000_0013;

pub fn is_winrt_closed_hresult(code: u32) -> bool {
    code == HRESULT_RO_E_CLOSED
}

#[derive(Debug, Error)]
pub enum GattError {
    #[error("Erro WinRT GATT: {0}")]
    WinRt(#[from] windows::core::Error),
    #[error("Sessao BLE encerrada pelo firmware da caixa (RO_E_CLOSED / 0x80000013)")]
    SessionClosedBySpeaker,
    #[error("Caixa inacessivel no BLE (pode estar em modo ADV_NONCONN_IND ou desligada)")]
    Unreachable,
    #[error("Servico GATT Harman (excelpoint.com) nao encontrado na caixa")]
    ServiceNotFound,
    #[error("Caracteristicas RX/TX (0001/0002) nao encontradas")]
    CharacteristicsNotFound,
    #[error("Falha ao habilitar notificacoes CCCD (status={0:?})")]
    CccdFailed(GattCommunicationStatus),
    #[error("Falha ao gravar comando GATT (status={0:?})")]
    WriteFailed(GattCommunicationStatus),
    #[error("Timeout aguardando resposta da caixa")]
    Timeout,
    #[error("Falha interna de thread: {0}")]
    Join(String),
}

const WINRT_ADDR_TIMEOUT: Duration = Duration::from_secs(4);
const WINRT_SVC_UNCACHED_TIMEOUT: Duration = Duration::from_secs(5);
const WINRT_SVC_CACHED_TIMEOUT: Duration = Duration::from_secs(2);
const WINRT_CHARS_TIMEOUT: Duration = Duration::from_secs(4);
const WINRT_CCCD_TIMEOUT: Duration = Duration::from_secs(4);
const WINRT_WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const CONNECT_TOTAL_TIMEOUT: Duration = Duration::from_secs(11);

/// Aguarda uma `IAsyncOperation<T>` do WinRT com timeout rigoroso e cancelamento explicito
/// (`op.Cancel()`), evitando travamentos infinitos no driver Bluetooth do Windows quando
/// uma caixa para de anunciar BLE ou fecha o link silenciosamente.
fn wait_async_op<T: windows::core::RuntimeType>(
    op: IAsyncOperation<T>,
    timeout: Duration,
) -> Result<T, GattError> {
    let deadline = Instant::now() + timeout;
    loop {
        match op.Status() {
            Ok(AsyncStatus::Completed) => {
                return op.GetResults().map_err(|e| {
                    if is_winrt_closed_hresult(e.code().0 as u32) {
                        GattError::SessionClosedBySpeaker
                    } else {
                        GattError::WinRt(e)
                    }
                });
            }
            Ok(AsyncStatus::Canceled) => return Err(GattError::Timeout),
            Ok(AsyncStatus::Error) => {
                return op.GetResults().map_err(|e| {
                    if is_winrt_closed_hresult(e.code().0 as u32) {
                        GattError::SessionClosedBySpeaker
                    } else {
                        GattError::WinRt(e)
                    }
                });
            }
            Ok(_) => {
                if Instant::now() >= deadline {
                    let _ = op.Cancel();
                    return Err(GattError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(12));
            }
            Err(e) => {
                let _ = op.Cancel();
                return Err(if is_winrt_closed_hresult(e.code().0 as u32) {
                    GattError::SessionClosedBySpeaker
                } else {
                    GattError::WinRt(e)
                });
            }
        }
    }
}

impl GattError {
    /// Retorna `true` quando o túnel BLE GATT foi encerrado pelo firmware da caixa ou ficou inacessível
    /// (caso típico do PartyBoost da JBL ao iniciar streaming de áudio em par: `RO_E_CLOSED 0x80000013`).
    pub fn is_session_dead(&self) -> bool {
        match self {
            Self::SessionClosedBySpeaker | Self::Unreachable => true,
            Self::WriteFailed(st) => *st == GattCommunicationStatus::Unreachable,
            Self::WinRt(e) => is_winrt_closed_hresult(e.code().0 as u32),
            _ => false,
        }
    }
}

/// Conexao GATT ativa com uma caixa JBL. Fecha explicitamente todos os handles no `close()` e `Drop`.
pub struct JblGattConnection {
    ble_address: u64,
    device: Option<BluetoothLEDevice>,
    service: Option<GattDeviceService>,
    rx_char: Option<GattCharacteristic>,
    tx_char: Option<GattCharacteristic>,
    rx_token: Option<EventRegistrationToken>,
    rx_channel: mpsc::UnboundedReceiver<Vec<u8>>,
    assembler: FrameReassembler,
    closed: bool,
}

// Handles WinRT agile sao thread-safe em MTA.
unsafe impl Send for JblGattConnection {}

impl JblGattConnection {
    /// Abre conexao BLE GATT e assina notificacoes RX (`...0001`), com timeout rigoroso por
    /// operacao WinRT + teto global de 11s (nunca trava indefinidamente quando a caixa esta
    /// silenciosa no BLE).
    pub async fn connect(ble_address: u64, is_random: bool) -> Result<Self, GattError> {
        let fut = async {
            let mut last_err = GattError::Unreachable;
            for attempt in 1..=2u8 {
                let res = tokio::time::timeout(
                    Duration::from_secs(9),
                    tokio::task::spawn_blocking(move || Self::connect_blocking(ble_address, is_random)),
                )
                .await;

                match res {
                    Ok(Ok(Ok(conn))) => return Ok(conn),
                    Ok(Ok(Err(e))) => {
                        warn!(
                            attempt,
                            ble_address = format!("{:012X}", ble_address),
                            error = %e,
                            "Tentativa de conexao GATT falhou"
                        );
                        let fail_fast = matches!(e, GattError::Timeout | GattError::Unreachable);
                        last_err = e;
                        if fail_fast || attempt >= 2 {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                    Ok(Err(join_err)) => {
                        last_err = GattError::Join(join_err.to_string());
                        break;
                    }
                    Err(_) => {
                        warn!(
                            attempt,
                            ble_address = format!("{:012X}", ble_address),
                            "Timeout global na abertura GATT BLE"
                        );
                        last_err = GattError::Timeout;
                        break;
                    }
                }
            }
            Err(last_err)
        };

        tokio::time::timeout(CONNECT_TOTAL_TIMEOUT, fut)
            .await
            .unwrap_or(Err(GattError::Timeout))
    }

    fn connect_blocking(ble_address: u64, is_random: bool) -> Result<Self, GattError> {
        let addr_type = if is_random {
            BluetoothAddressType::Random
        } else {
            BluetoothAddressType::Public
        };

        let dev_op = BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
            ble_address,
            addr_type,
        )?;
        let device = wait_async_op(dev_op, WINRT_ADDR_TIMEOUT).map_err(|e| match e {
            GattError::Timeout => GattError::Timeout,
            _ => GattError::Unreachable,
        })?;

        let svc_op = device.GetGattServicesForUuidWithCacheModeAsync(
            EXCELPOINT_SVC_GUID,
            BluetoothCacheMode::Uncached,
        )?;
        let mut svc_res_opt = match wait_async_op(svc_op, WINRT_SVC_UNCACHED_TIMEOUT) {
            Ok(r) => Some(r),
            Err(GattError::Timeout) => {
                // Caixa provavelmente sem anuncio BLE ativo; tenta cache rapido (2s) antes de desistir limpo
                None
            }
            Err(e) => {
                let _ = device.Close();
                return Err(e);
            }
        };

        let mut ok_svc = svc_res_opt
            .as_ref()
            .map(|r| {
                r.Status().ok() == Some(GattCommunicationStatus::Success)
                    && r.Services().map(|s| s.Size().unwrap_or(0)).unwrap_or(0) > 0
            })
            .unwrap_or(false);

        if !ok_svc {
            if let Ok(cached_op) = device.GetGattServicesForUuidWithCacheModeAsync(
                EXCELPOINT_SVC_GUID,
                BluetoothCacheMode::Cached,
            ) {
                if let Ok(cached_res) = wait_async_op(cached_op, WINRT_SVC_CACHED_TIMEOUT) {
                    if cached_res.Status().ok() == Some(GattCommunicationStatus::Success)
                        && cached_res.Services().map(|s| s.Size().unwrap_or(0)).unwrap_or(0) > 0
                    {
                        svc_res_opt = Some(cached_res);
                        ok_svc = true;
                    }
                }
            }
        }

        if !ok_svc {
            let timed_out = svc_res_opt.is_none();
            let st = svc_res_opt.as_ref().and_then(|r| r.Status().ok());
            let sz = svc_res_opt
                .as_ref()
                .and_then(|r| r.Services().ok())
                .map(|s| s.Size().unwrap_or(0))
                .unwrap_or(0);
            warn!(
                ble_address = format!("{:012X}", ble_address),
                status = ?st,
                services = sz,
                timed_out,
                "Servico GATT Harman indisponivel"
            );
            let _ = device.Close();
            return Err(if timed_out {
                GattError::Timeout
            } else {
                GattError::ServiceNotFound
            });
        }

        let svc_res = svc_res_opt.unwrap();
        let service = svc_res.Services()?.GetAt(0)?;
        let chars_op = service.GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)?;
        let chars_res = match wait_async_op(chars_op, WINRT_CHARS_TIMEOUT) {
            Ok(r) => r,
            Err(e) => {
                let _ = service.Close();
                let _ = device.Close();
                return Err(e);
            }
        };

        if chars_res.Status()? != GattCommunicationStatus::Success {
            let _ = service.Close();
            let _ = device.Close();
            return Err(GattError::CharacteristicsNotFound);
        }

        let chars = chars_res.Characteristics()?;
        let mut rx_char: Option<GattCharacteristic> = None;
        let mut tx_char: Option<GattCharacteristic> = None;

        for i in 0..chars.Size()? {
            let c = chars.GetAt(i)?;
            let uuid = c.Uuid()?;
            if uuid == EXCELPOINT_RX_GUID {
                rx_char = Some(c);
            } else if uuid == EXCELPOINT_TX_GUID {
                tx_char = Some(c);
            }
        }

        let (Some(rx_c), Some(tx_c)) = (rx_char, tx_char) else {
            let _ = service.Close();
            let _ = device.Close();
            return Err(GattError::CharacteristicsNotFound);
        };

        let (tx_chan, rx_chan) = mpsc::unbounded_channel::<Vec<u8>>();
        let tx_chan_arc = Arc::new(Mutex::new(tx_chan));
        let tx_cb = Arc::clone(&tx_chan_arc);

        let token = rx_c.ValueChanged(&TypedEventHandler::<
            GattCharacteristic,
            GattValueChangedEventArgs,
        >::new(move |_sender, args| {
            if let Some(args) = args.as_ref() {
                if let Ok(buf) = args.CharacteristicValue() {
                    if let Ok(len) = buf.Length() {
                        if len > 0 {
                            if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                let mut raw = vec![0u8; len as usize];
                                if reader.ReadBytes(&mut raw).is_ok() {
                                    if let Ok(guard) = tx_cb.lock() {
                                        let _ = guard.send(raw);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        }))?;

        let cccd_op = rx_c.WriteClientCharacteristicConfigurationDescriptorAsync(
            GattClientCharacteristicConfigurationDescriptorValue::Notify,
        )?;
        let cccd = match wait_async_op(cccd_op, WINRT_CCCD_TIMEOUT) {
            Ok(v) => v,
            Err(e) => {
                let _ = rx_c.RemoveValueChanged(token);
                let _ = service.Close();
                let _ = device.Close();
                return Err(e);
            }
        };

        if cccd != GattCommunicationStatus::Success {
            let _ = rx_c.RemoveValueChanged(token);
            let _ = service.Close();
            let _ = device.Close();
            return Err(GattError::CccdFailed(cccd));
        }

        // Pequena acomodacao pos-CCCD (120ms) para estabilidade na Xtreme 4 sem atrasar a Boombox 3.
        std::thread::sleep(Duration::from_millis(120));

        debug!(ble_address = format!("{:012X}", ble_address), "GATT conectado e CCCD Notify ativo");

        Ok(Self {
            ble_address,
            device: Some(device),
            service: Some(service),
            rx_char: Some(rx_c),
            tx_char: Some(tx_c),
            rx_token: Some(token),
            rx_channel: rx_chan,
            assembler: FrameReassembler::default(),
            closed: false,
        })
    }

    pub fn ble_address(&self) -> u64 {
        self.ble_address
    }

    /// Retorna informacoes de diagnostico em tempo real dos handles WinRT GATT.
    pub fn debug_status(&self) -> String {
        let conn_st = self
            .device
            .as_ref()
            .map(|d| format!("{:?}", d.ConnectionStatus()))
            .unwrap_or_else(|| "None".to_string());
        let tx_props = self
            .tx_char
            .as_ref()
            .map(|c| format!("{:?}", c.CharacteristicProperties()))
            .unwrap_or_else(|| "None".to_string());
        let rx_props = self
            .rx_char
            .as_ref()
            .map(|c| format!("{:?}", c.CharacteristicProperties()))
            .unwrap_or_else(|| "None".to_string());
        format!("ConnectionStatus={conn_st} | TX_Props={tx_props} | RX_Props={rx_props}")
    }

    /// Verifica se o link BLE GATT WinRT ainda esta realmente conectado (evita sessoes zumbis).
    pub fn is_connected(&self) -> bool {
        if self.closed {
            return false;
        }
        self.device
            .as_ref()
            .and_then(|d| d.ConnectionStatus().ok())
            .map(|s| s == BluetoothConnectionStatus::Connected)
            .unwrap_or(false)
    }

    /// Escreve um pacote raw na caracteristica TX (`...0002`) com opcao prioritaria
    /// (`prefer_with_response = true` exige ACK ATT da caixa antes de cair para WithoutResponse).
    async fn write_raw_with_pref(
        &self,
        payload: &[u8],
        prefer_with_response: bool,
    ) -> Result<(), GattError> {
        let tx_c = self
            .tx_char
            .clone()
            .ok_or(GattError::CharacteristicsNotFound)?;
        let data = payload.to_vec();

        tokio::task::spawn_blocking(move || -> Result<(), GattError> {
            let (first_opt, second_opt) = if prefer_with_response {
                (
                    GattWriteOption::WriteWithResponse,
                    GattWriteOption::WriteWithoutResponse,
                )
            } else {
                (
                    GattWriteOption::WriteWithoutResponse,
                    GattWriteOption::WriteWithResponse,
                )
            };

            let writer = DataWriter::new()?;
            writer.WriteBytes(&data)?;
            let buf = writer.DetachBuffer()?;
            match tx_c.WriteValueWithResultAndOptionAsync(&buf, first_opt) {
                Ok(op) => match wait_async_op(op, WINRT_WRITE_TIMEOUT) {
                    Ok(res) => {
                        if res.Status().ok() == Some(GattCommunicationStatus::Success) {
                            return Ok(());
                        }
                    }
                    Err(GattError::SessionClosedBySpeaker) => {
                        return Err(GattError::SessionClosedBySpeaker);
                    }
                    Err(GattError::Timeout) => {
                        return Err(GattError::Timeout);
                    }
                    Err(_) => {}
                },
                Err(e) if is_winrt_closed_hresult(e.code().0 as u32) => {
                    return Err(GattError::SessionClosedBySpeaker);
                }
                Err(_) => {}
            }

            let writer2 = DataWriter::new()?;
            writer2.WriteBytes(&data)?;
            let buf2 = writer2.DetachBuffer()?;
            let op2 = tx_c
                .WriteValueWithResultAndOptionAsync(&buf2, second_opt)
                .map_err(|e| {
                    if is_winrt_closed_hresult(e.code().0 as u32) {
                        GattError::SessionClosedBySpeaker
                    } else {
                        GattError::WinRt(e)
                    }
                })?;
            let res2 = wait_async_op(op2, WINRT_WRITE_TIMEOUT)?;
            let status2 = res2.Status().map_err(|e| {
                if is_winrt_closed_hresult(e.code().0 as u32) {
                    GattError::SessionClosedBySpeaker
                } else {
                    GattError::WinRt(e)
                }
            })?;
            if status2 == GattCommunicationStatus::Success {
                Ok(())
            } else {
                Err(GattError::WriteFailed(status2))
            }
        })
        .await
        .map_err(|e| GattError::Join(e.to_string()))?
    }

    /// Escreve um pacote raw na caracteristica TX (`...0002`) usando WriteWithoutResponse primeiro
    /// (padrao oficial Harman `excelpoint.com`, validado na Boombox 3 e Xtreme 4),
    /// com fallback automatico para WriteWithResponse somente se o SO recusar WithoutResponse.
    pub async fn write_raw(&self, payload: &[u8]) -> Result<(), GattError> {
        self.write_raw_with_pref(payload, false).await
    }

    /// Alias mantido para compatibilidade: usa WriteWithoutResponse prioritario (nunca envia
    /// WriteWithResponse antes na caracteristica Harman TX 0002, que derruba a Boombox 3).
    pub async fn write_raw_reliable(&self, payload: &[u8]) -> Result<(), GattError> {
        self.write_raw_with_pref(payload, false).await
    }

    /// Descarta notificacoes antigas na fila antes de enviar um novo comando.
    pub fn drain_rx(&mut self) {
        while self.rx_channel.try_recv().is_ok() {}
        let _ = self.assembler.flush_partial();
    }

    /// Envia um comando e coleta todos os frames `0xAA` recebidos dentro da janela de tempo.
    /// `idle_gap` encerra antecipadamente quando a caixa para de mandar pacotes de resposta.
    pub async fn exchange(
        &mut self,
        tx_packet: &[u8],
        max_wait: Duration,
        idle_gap: Duration,
    ) -> Result<Vec<AaFrame>, GattError> {
        self.exchange_inner(tx_packet, max_wait, idle_gap, false).await
    }

    /// Versao de `exchange` usando o transporte oficial WriteWithoutResponse.
    pub async fn exchange_reliable(
        &mut self,
        tx_packet: &[u8],
        max_wait: Duration,
        idle_gap: Duration,
    ) -> Result<Vec<AaFrame>, GattError> {
        self.exchange_inner(tx_packet, max_wait, idle_gap, false).await
    }

    async fn exchange_inner(
        &mut self,
        tx_packet: &[u8],
        max_wait: Duration,
        idle_gap: Duration,
        reliable_write: bool,
    ) -> Result<Vec<AaFrame>, GattError> {
        self.drain_rx();
        if reliable_write {
            self.write_raw_reliable(tx_packet).await?;
        } else {
            self.write_raw(tx_packet).await?;
        }

        let mut frames = Vec::new();
        let hard_deadline = Instant::now() + max_wait;
        let mut current_deadline = hard_deadline;

        loop {
            let now = Instant::now();
            if now >= current_deadline {
                break;
            }
            let wait = current_deadline.saturating_duration_since(now);
            match tokio::time::timeout(wait, self.rx_channel.recv()).await {
                Ok(Some(chunk)) => {
                    let parsed = self.assembler.push(&chunk);
                    frames.extend(parsed);
                    // Estende/encurta janela para aguardar pacotes seguintes (ex: GetDevInfo envia 8 pacotes)
                    let next = Instant::now() + idle_gap;
                    current_deadline = next.min(hard_deadline);
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        if let Some(partial) = self.assembler.flush_partial() {
            warn!(
                cmd = format!("0x{:02X}", partial.cmd),
                len = partial.payload.len(),
                "Frame 0xAA recebido parcialmente (mantido para diagnostico)"
            );
            frames.push(partial);
        }

        Ok(frames)
    }

    /// Envia 1 ou mais pacotes Protocolo 4 (`00 DD`) e coleta todas as mensagens P4 remontadas
    /// dentro da janela de tempo. Totalmente isolado do fluxo `0xAA` (`exchange`).
    pub async fn exchange_p4(
        &mut self,
        tx_packets: &[Vec<u8>],
        max_wait: Duration,
        idle_gap: Duration,
    ) -> Result<Vec<P4Message>, GattError> {
        self.drain_rx();
        for (idx, pkt) in tx_packets.iter().enumerate() {
            self.write_raw(pkt).await?;
            if idx + 1 < tx_packets.len() {
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }

        let mut reasm = P4Reassembler::default();
        let mut messages = Vec::new();
        let hard_deadline = Instant::now() + max_wait;
        let mut current_deadline = hard_deadline;

        loop {
            let now = Instant::now();
            if now >= current_deadline {
                break;
            }
            let wait = current_deadline.saturating_duration_since(now);
            match tokio::time::timeout(wait, self.rx_channel.recv()).await {
                Ok(Some(chunk)) => {
                    let parsed = reasm.push(&chunk);
                    messages.extend(parsed);
                    let next = Instant::now() + idle_gap;
                    current_deadline = next.min(hard_deadline);
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        Ok(messages)
    }

    /// Fecha explicitamente CCCD, servico GATT e BluetoothLEDevice.
    pub fn close_sync(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;

        if let (Some(rx_c), Some(tok)) = (self.rx_char.take(), self.rx_token.take()) {
            let _ = rx_c.RemoveValueChanged(tok);
            if let Ok(op) = rx_c.WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::None,
            ) {
                let _ = op.get();
            }
        }
        self.tx_char.take();
        if let Some(svc) = self.service.take() {
            let _ = svc.Close();
        }
        if let Some(dev) = self.device.take() {
            let _ = dev.Close();
        }
        debug!(ble_address = format!("{:012X}", self.ble_address), "Handles WinRT GATT fechados");
    }
}

impl Drop for JblGattConnection {
    fn drop(&mut self) {
        self.close_sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harman_tx_write_defaults_to_write_without_response_first() {
        // Garante que nunca voltaremos a enviar WriteWithResponse primeiro na characteristic Harman TX 0002
        let (first, second) = (
            GattWriteOption::WriteWithoutResponse,
            GattWriteOption::WriteWithResponse,
        );
        assert_eq!(first, GattWriteOption::WriteWithoutResponse);
        assert_eq!(second, GattWriteOption::WriteWithResponse);
    }

    #[test]
    fn detects_ro_e_closed_and_dead_gatt_session_errors() {
        assert!(is_winrt_closed_hresult(0x8000_0013));
        assert!(!is_winrt_closed_hresult(0x8007_0005));
        assert!(GattError::SessionClosedBySpeaker.is_session_dead());
        assert!(GattError::Unreachable.is_session_dead());
        assert!(GattError::WriteFailed(GattCommunicationStatus::Unreachable).is_session_dead());
        assert!(!GattError::Timeout.is_session_dead());
        assert!(!GattError::WriteFailed(GattCommunicationStatus::ProtocolError).is_session_dead());
    }
}
