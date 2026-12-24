//! ZMK Studio BLE GATT RPC クライアント。
//! Service UUID:        00000000-0196-6107-c967-c5cfb1c2482a
//! Characteristic UUID: 00000001-0196-6107-c967-c5cfb1c2482a (Write + Indicate)
//! フレーミング: SOF=0xAB, ESC=0xAC, EOF=0xAD (zmk/app/src/studio/msg_framing.h)

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const FRAMING_SOF: u8 = 0xAB;
const FRAMING_ESC: u8 = 0xAC;
const FRAMING_EOF: u8 = 0xAD;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioBehavior {
    pub id: u32,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioBinding {
    pub behavior_id: i32,
    pub param1: u32,
    pub param2: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioLayer {
    pub id: u32,
    pub name: String,
    pub bindings: Vec<StudioBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshot {
    pub connected: bool,
    pub unlocked: bool,
    pub device_name: String,
    pub available_layers: u32,
    pub behaviors: Vec<StudioBehavior>,
    pub layers: Vec<StudioLayer>,
}

// ---------- フレーミング ----------

pub fn frame_encode(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.push(FRAMING_SOF);
    for &b in payload {
        if b == FRAMING_SOF || b == FRAMING_ESC || b == FRAMING_EOF {
            out.push(FRAMING_ESC);
        }
        out.push(b);
    }
    out.push(FRAMING_EOF);
    out
}

#[derive(Default)]
pub struct FrameDecoder {
    in_frame: bool,
    escaped: bool,
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut frames = Vec::new();
        for &b in bytes {
            if !self.in_frame {
                if b == FRAMING_SOF {
                    self.in_frame = true;
                    self.escaped = false;
                    self.buf.clear();
                }
                continue;
            }
            if self.escaped {
                self.buf.push(b);
                self.escaped = false;
                continue;
            }
            match b {
                FRAMING_ESC => self.escaped = true,
                FRAMING_EOF => {
                    frames.push(std::mem::take(&mut self.buf));
                    self.in_frame = false;
                }
                FRAMING_SOF => {
                    // 未完了フレームの途中再同期
                    self.buf.clear();
                }
                _ => self.buf.push(b),
            }
        }
        frames
    }
}

// ---------- 最小 Protobuf ワイヤーコーデック ----------

fn write_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut byte = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn write_tag(out: &mut Vec<u8>, field: u32, wire: u32) {
    write_varint(out, ((field << 3) | wire) as u64);
}

fn write_varint_field(out: &mut Vec<u8>, field: u32, v: u64) {
    write_tag(out, field, 0);
    write_varint(out, v);
}

fn write_sint32_field(out: &mut Vec<u8>, field: u32, v: i32) {
    let zz = ((v << 1) ^ (v >> 31)) as u32;
    write_varint_field(out, field, zz as u64);
}

fn write_bytes_field(out: &mut Vec<u8>, field: u32, data: &[u8]) {
    write_tag(out, field, 2);
    write_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn zigzag_decode(v: u32) -> i32 {
    ((v >> 1) as i32) ^ (-((v & 1) as i32))
}

#[derive(Debug)]
enum PbVal<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn parse_fields(mut data: &[u8]) -> Result<Vec<(u32, PbVal<'_>)>, String> {
    let mut fields = Vec::new();
    while !data.is_empty() {
        let tag = read_varint(&mut data)?;
        let field = (tag >> 3) as u32;
        let wire = (tag & 7) as u32;
        match wire {
            0 => {
                let v = read_varint(&mut data)?;
                fields.push((field, PbVal::Varint(v)));
            }
            1 => {
                if data.len() < 8 {
                    return Err("Truncated fixed64".into());
                }
                data = &data[8..];
            }
            2 => {
                let len = read_varint(&mut data)? as usize;
                if data.len() < len {
                    return Err("Truncated length-delimited field".into());
                }
                let slice = &data[..len];
                data = &data[len..];
                fields.push((field, PbVal::Bytes(slice)));
            }
            5 => {
                if data.len() < 4 {
                    return Err("Truncated fixed32".into());
                }
                data = &data[4..];
            }
            _ => return Err(format!("Unsupported wire type {wire}")),
        }
    }
    Ok(fields)
}

fn read_varint(data: &mut &[u8]) -> Result<u64, String> {
    let mut res = 0u64;
    let mut shift = 0u32;
    while !data.is_empty() {
        let b = data[0];
        *data = &data[1..];
        res |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok(res);
        }
        shift += 7;
        if shift >= 64 {
            return Err("Varint overflow".into());
        }
    }
    Err("Truncated varint".into())
}

// ---------- ZMK Studio Request ビルダー ----------

pub fn encode_request(req_id: u32, subsystem_field: u32, sub_msg: &[u8]) -> Vec<u8> {
    let mut msg = Vec::new();
    write_varint_field(&mut msg, 1, req_id as u64);
    write_bytes_field(&mut msg, subsystem_field, sub_msg);
    msg
}

fn req_core_bool(req_id: u32, field: u32) -> Vec<u8> {
    let mut sub = Vec::new();
    write_varint_field(&mut sub, field, 1);
    encode_request(req_id, 3, &sub)
}

fn req_behaviors_list(req_id: u32) -> Vec<u8> {
    let mut sub = Vec::new();
    write_varint_field(&mut sub, 1, 1);
    encode_request(req_id, 4, &sub)
}

fn req_behavior_details(req_id: u32, behavior_id: u32) -> Vec<u8> {
    let mut inner = Vec::new();
    write_varint_field(&mut inner, 1, behavior_id as u64);
    let mut sub = Vec::new();
    write_bytes_field(&mut sub, 2, &inner);
    encode_request(req_id, 4, &sub)
}

fn req_keymap_bool(req_id: u32, field: u32) -> Vec<u8> {
    let mut sub = Vec::new();
    write_varint_field(&mut sub, field, 1);
    encode_request(req_id, 5, &sub)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerEdit {
    Move { from: usize, to: usize },
    Add,
    Remove(usize),
    Rename { id: u32, name: String },
}

impl LayerEdit {
    fn request(&self, ids: &[u32]) -> Result<(u32, Vec<u8>), String> {
        let mut data = Vec::new();
        let field = match self {
            Self::Move { from, to } if *from > 0 && *to > 0 && *from < ids.len() && *to < ids.len() => {
                write_varint_field(&mut data, 1, *from as u64);
                write_varint_field(&mut data, 2, *to as u64);
                8
            }
            Self::Add if ids.len() < 32 => 9,
            Self::Remove(i) if *i > 0 && ids.get(*i).is_some_and(|id| *id == 5 || *id >= 9) => {
                write_varint_field(&mut data, 1, *i as u64);
                10
            }
            Self::Rename { id, name } if ids.contains(id) => {
                if name.trim().is_empty() || name.len() >= 20 || name.contains('\0') {
                    return Err("レイヤー名は UTF-8 で1〜19バイトにしてください".into());
                }
                write_varint_field(&mut data, 1, *id as u64);
                write_bytes_field(&mut data, 2, name.as_bytes());
                12
            }
            _ => return Err("レイヤー操作の対象が不正です".into()),
        };
        Ok((field, data))
    }
}

fn check_layer_response(field: u32, response: &[u8]) -> Result<(), String> {
    for (tag, value) in parse_fields(response)? {
        if tag != field { continue; }
        match value {
            PbVal::Varint(0) if field == 12 => return Ok(()),
            PbVal::Bytes(result) if field != 12 => {
                if matches!(parse_fields(result)?.as_slice(), [(1, PbVal::Bytes(_))]) {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
    Err(format!("本体がレイヤー操作を受理しませんでした (RPC {field})"))
}

pub fn req_set_layer_binding(
    req_id: u32,
    layer_id: u32,
    key_position: i32,
    binding: &StudioBinding,
) -> Vec<u8> {
    let mut bmsg = Vec::new();
    if binding.behavior_id != 0 {
        write_sint32_field(&mut bmsg, 1, binding.behavior_id);
    }
    if binding.param1 != 0 {
        write_varint_field(&mut bmsg, 2, binding.param1 as u64);
    }
    if binding.param2 != 0 {
        write_varint_field(&mut bmsg, 3, binding.param2 as u64);
    }

    let mut inner = Vec::new();
    if layer_id != 0 {
        write_varint_field(&mut inner, 1, layer_id as u64);
    }
    if key_position != 0 {
        write_varint_field(&mut inner, 2, key_position as u64);
    }
    write_bytes_field(&mut inner, 3, &bmsg);

    let mut sub = Vec::new();
    write_bytes_field(&mut sub, 2, &inner);
    encode_request(req_id, 5, &sub)
}

fn parse_binding(bytes: &[u8]) -> Result<StudioBinding, String> {
    let mut b = StudioBinding {
        behavior_id: 0,
        param1: 0,
        param2: 0,
    };
    for (f, v) in parse_fields(bytes)? {
        if let PbVal::Varint(n) = v {
            match f {
                1 => b.behavior_id = zigzag_decode(n as u32),
                2 => b.param1 = n as u32,
                3 => b.param2 = n as u32,
                _ => {}
            }
        }
    }
    Ok(b)
}

fn parse_layer(bytes: &[u8]) -> Result<StudioLayer, String> {
    let mut layer = StudioLayer {
        id: 0,
        name: String::new(),
        bindings: Vec::new(),
    };
    for (f, v) in parse_fields(bytes)? {
        match (f, v) {
            (1, PbVal::Varint(n)) => layer.id = n as u32,
            (2, PbVal::Bytes(s)) => layer.name = String::from_utf8_lossy(s).to_string(),
            (3, PbVal::Bytes(b)) => layer.bindings.push(parse_binding(b)?),
            _ => {}
        }
    }
    Ok(layer)
}

/// RequestResponse から (request_id, subsystem_field, subsystem_bytes) を抽出する
fn unwrap_response(frame: &[u8]) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    for (f, v) in parse_fields(frame)? {
        if f == 1 {
            if let PbVal::Bytes(rr) = v {
                let mut req_id = 0u32;
                let mut sub: Option<(u32, Vec<u8>)> = None;
                for (rf, rv) in parse_fields(rr)? {
                    match (rf, rv) {
                        (1, PbVal::Varint(n)) => req_id = n as u32,
                        (2 | 3 | 4 | 5, PbVal::Bytes(b)) => sub = Some((rf, b.to_vec())),
                        _ => {}
                    }
                }
                if let Some((sf, sb)) = sub {
                    return Ok(Some((req_id, sf, sb)));
                }
            }
        }
    }
    Ok(None)
}

fn check_meta_error(sub_field: u32, sub_bytes: &[u8]) -> Result<(), String> {
    if sub_field != 2 {
        return Ok(());
    }
    for (f, v) in parse_fields(sub_bytes)? {
        if f == 2 {
            if let PbVal::Varint(code) = v {
                let msg = match code {
                    1 => "ZMK Studio がロックされています。キーボード側で Studio Unlock を実行してください。",
                    2 => "このファームウェアは要求された RPC に対応していません。",
                    3 => "Studio メッセージのデコードに失敗しました。",
                    4 => "Studio メッセージのエンコードに失敗しました。",
                    _ => "ZMK Studio がエラーを返しました。",
                };
                return Err(msg.to_string());
            }
        }
    }
    Ok(())
}

// ---------- プラットフォーム別 BLE GATT トランスポート ----------

#[cfg(windows)]
mod platform_transport {
    use crate::ble::{ZMK_STUDIO_RPC_CHAR_GUID, ZMK_STUDIO_SERVICE_GUID};
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc;
    use windows::core::HSTRING;
    use windows::Devices::Bluetooth::GenericAttributeProfile::{
        GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
        GattCommunicationStatus, GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
    };
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothLEDevice};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, DataWriter};

    pub struct StudioTransport {
        // WinRT の BLE/GATT オブジェクトを Drop するまで保持し、Indicate 受信を維持する
        _dev: BluetoothLEDevice,
        _svc: GattDeviceService,
        char_rpc: GattCharacteristic,
        token: i64,
    }

    // WinRT の BLE/GATT オブジェクトはアジャイルオブジェクトのためスレッド間移動可能
    unsafe impl Send for StudioTransport {}

    impl Drop for StudioTransport {
        fn drop(&mut self) {
            let _ = self.char_rpc.RemoveValueChanged(self.token);
            let _ = self.char_rpc.WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::None,
            );
        }
    }

    impl StudioTransport {
        pub fn connect(device_id: &str) -> Result<(Self, mpsc::UnboundedReceiver<Vec<u8>>), String> {
            let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
                .map_err(|e| format!("BLE open failed: {e}"))?
                .get()
                .map_err(|e| format!("BLE open wait failed: {e}"))?;

            let svcs = dev
                .GetGattServicesForUuidWithCacheModeAsync(
                    ZMK_STUDIO_SERVICE_GUID,
                    BluetoothCacheMode::Cached,
                )
                .and_then(|op| op.get())
                .ok()
                .filter(|r| r.Services().map(|s| s.Size().unwrap_or(0) > 0).unwrap_or(false));

            let svcs = match svcs {
                Some(s) => s,
                None => dev
                    .GetGattServicesForUuidWithCacheModeAsync(
                        ZMK_STUDIO_SERVICE_GUID,
                        BluetoothCacheMode::Uncached,
                    )
                    .map_err(|e| format!("Studio service query failed: {e}"))?
                    .get()
                    .map_err(|e| format!("Studio service wait failed: {e}"))?,
            };

            let svc = svcs
                .Services()
                .map_err(|e| format!("Services list failed: {e}"))?
                .GetAt(0)
                .map_err(|_| {
                    "ZMK Studio サービスが見つかりません。CONFIG_ZMK_STUDIO=y のファームウェアを書き込んで再ペアリングしてください。".to_string()
                })?;

            let chars = svc
                .GetCharacteristicsForUuidWithCacheModeAsync(
                    ZMK_STUDIO_RPC_CHAR_GUID,
                    BluetoothCacheMode::Cached,
                )
                .and_then(|op| op.get())
                .ok()
                .filter(|r| {
                    r.Characteristics()
                        .map(|c| c.Size().unwrap_or(0) > 0)
                        .unwrap_or(false)
                });

            let chars = match chars {
                Some(c) => c,
                None => svc
                    .GetCharacteristicsForUuidWithCacheModeAsync(
                        ZMK_STUDIO_RPC_CHAR_GUID,
                        BluetoothCacheMode::Uncached,
                    )
                    .map_err(|e| format!("Studio char query failed: {e}"))?
                    .get()
                    .map_err(|e| format!("Studio char wait failed: {e}"))?,
            };

            let char_rpc = chars
                .Characteristics()
                .map_err(|e| format!("Chars list failed: {e}"))?
                .GetAt(0)
                .map_err(|_| "ZMK Studio RPC キャラクタリスティックが見つかりません。".to_string())?;

            let (tx, rx) = mpsc::unbounded_channel::<Vec<u8>>();
            let tx_arc = Arc::new(Mutex::new(tx));
            let handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                move |_sender, args| {
                    if let Some(args) = args.as_ref() {
                        if let Ok(buf) = args.CharacteristicValue() {
                            if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                let len = reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                if len > 0 {
                                    let mut bytes = vec![0u8; len];
                                    if reader.ReadBytes(&mut bytes).is_ok() {
                                        if let Ok(guard) = tx_arc.lock() {
                                            let _ = guard.send(bytes);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(())
                },
            );

            let token = char_rpc
                .ValueChanged(&handler)
                .map_err(|e| format!("ValueChanged subscribe failed: {e}"))?;

            let cccd_status = char_rpc
                .WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::Indicate,
                )
                .map_err(|e| format!("Indicate enable failed: {e}"))?
                .get()
                .map_err(|e| format!("Indicate enable wait failed: {e}"))?;

            if cccd_status != GattCommunicationStatus::Success {
                let _ = char_rpc.RemoveValueChanged(token);
                return Err(format!("Studio Indicate 購読失敗: {:?}", cccd_status));
            }

            Ok((
                Self {
                    _dev: dev,
                    _svc: svc,
                    char_rpc,
                    token,
                },
                rx,
            ))
        }

        pub fn write_chunk(&self, chunk: &[u8]) -> Result<(), String> {
            let writer = DataWriter::new().map_err(|e| format!("DataWriter error: {e}"))?;
            writer
                .WriteBytes(chunk)
                .map_err(|e| format!("WriteBytes error: {e}"))?;
            let buf = writer
                .DetachBuffer()
                .map_err(|e| format!("DetachBuffer error: {e}"))?;
            let status = self
                .char_rpc
                .WriteValueWithOptionAsync(&buf, GattWriteOption::WriteWithResponse)
                .map_err(|e| format!("GATT write failed: {e}"))?
                .get()
                .map_err(|e| format!("GATT write wait failed: {e}"))?;
            if status != GattCommunicationStatus::Success {
                return Err(format!("GATT write error: {:?}", status));
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
mod platform_transport {
    use crate::ble::{macos_ble, ZMK_STUDIO_RPC_CHAR_UUID_STR, ZMK_STUDIO_SERVICE_UUID_STR};
    use tokio::sync::mpsc;

    pub struct StudioTransport {
        device_id: String,
    }

    impl Drop for StudioTransport {
        fn drop(&mut self) {
            macos_ble::unsubscribe_studio();
        }
    }

    impl StudioTransport {
        pub fn connect(device_id: &str) -> Result<(Self, mpsc::UnboundedReceiver<Vec<u8>>), String> {
            let (tx, rx) = mpsc::unbounded_channel::<Vec<u8>>();
            macos_ble::subscribe_studio(device_id, tx)?;
            Ok((
                Self {
                    device_id: device_id.to_string(),
                },
                rx,
            ))
        }

        pub fn write_chunk(&self, chunk: &[u8]) -> Result<(), String> {
            macos_ble::write_char_raw(
                &self.device_id,
                ZMK_STUDIO_SERVICE_UUID_STR,
                ZMK_STUDIO_RPC_CHAR_UUID_STR,
                chunk,
            )
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod ble_studio {
    use super::platform_transport::StudioTransport;
    use super::*;
    use std::time::Duration;
    use tokio::sync::mpsc;

    enum Transport {
        Ble(StudioTransport),
        Dongle,
        Usb(Box<dyn serialport::SerialPort>),
    }

    fn dongle_uses_usb(status: &[u8]) -> Result<bool, String> {
        let st = crate::ble::parse_transport_bt_full(status).ok_or("ドングルの出力情報が不正です")?;
        match st.selected_transport.as_str() {
            "usb" => Ok(true),
            "ble" | "none" => Ok(false), // ESB occupies ZMK's wireless endpoint.
            _ => Err("キーボードの出力先を確認できません".into()),
        }
    }

    pub struct StudioSession {
        follow_dongle: bool,
        transport: Transport,
        rx: mpsc::UnboundedReceiver<Vec<u8>>,
        decoder: FrameDecoder,
        next_req_id: u32,
    }

    impl StudioSession {
        fn serial(mut port: Box<dyn serialport::SerialPort>) -> Result<(Transport, mpsc::UnboundedReceiver<Vec<u8>>), String> {
            port.set_timeout(Duration::from_millis(100)).map_err(|e| e.to_string())?;
            let mut reader = port.try_clone().map_err(|e| e.to_string())?;
            let (tx, rx) = mpsc::unbounded_channel();
            std::thread::spawn(move || {
                let mut buf = [0; 512];
                while !tx.is_closed() {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => if tx.send(buf[..n].to_vec()).is_err() { break; },
                        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                        Err(_) => break,
                    }
                }
            });
            Ok((Transport::Usb(port), rx))
        }

        pub fn connect(device_id: &str) -> Result<Self, String> {
            let (transport, rx) = if device_id == "dongle" {
                (Transport::Dongle, mpsc::unbounded_channel().1)
            } else if device_id == "usb" {
                Self::serial(crate::usb::studio_port()?)?
            } else {
                let (ble, rx) = StudioTransport::connect(device_id)?;
                (Transport::Ble(ble), rx)
            };
            Ok(Self {
                follow_dongle: device_id == "dongle",
                transport,
                rx,
                decoder: FrameDecoder::default(),
                next_req_id: 1,
            })
        }

        // USB can come and go without the ESB link or device ID changing. Resolve
        // once per operation, never replay an in-flight write on another route.
        async fn prepare_route(&mut self) -> Result<(), String> {
            if !self.follow_dongle { return Ok(()); }
            let status = tokio::task::spawn_blocking(|| crate::dongle::request(1, &[]))
                .await.map_err(|e| e.to_string())??;
            let usb = dongle_uses_usb(&status)?;
            let on_usb = matches!(self.transport, Transport::Usb(_));
            if usb == on_usb && (!usb || !self.rx.is_closed()) { return Ok(()); }
            self.transport = Transport::Dongle;
            self.rx = mpsc::unbounded_channel().1;
            self.decoder = FrameDecoder::default();
            if usb {
                let port = tokio::task::spawn_blocking(move || crate::usb::studio_for_dongle(&status))
                    .await.map_err(|e| e.to_string())??;
                (self.transport, self.rx) = Self::serial(port)?;
            }
            Ok(())
        }

        async fn call(&mut self, build: impl FnOnce(u32) -> Vec<u8>) -> Result<(u32, Vec<u8>), String> {
            let req_id = self.next_req_id;
            self.next_req_id = self.next_req_id.wrapping_add(1).max(1);
            let framed = frame_encode(&build(req_id));

            match &mut self.transport {
                Transport::Dongle => {
                    let reply = tokio::task::spawn_blocking(move || crate::dongle::request(6, &framed))
                        .await.map_err(|e| e.to_string())??;
                    for frame in FrameDecoder::default().push(&reply) {
                        if let Some((rid, sf, sb)) = unwrap_response(&frame)? {
                            if rid == req_id {
                                check_meta_error(sf, &sb)?;
                                return Ok((sf, sb));
                            }
                        }
                    }
                    return Err("ドングルから Studio の応答を取得できませんでした".into());
                }
                Transport::Ble(ble) => for chunk in framed.chunks(20) { ble.write_chunk(chunk)?; },
                Transport::Usb(port) => port.write_all(&framed).map_err(|e| e.to_string())?,
            }

            // 応答フレームをタイムアウト付きで待機 (get_keymap / save_changes での NVS 書き込みを考慮して 10 秒)
            let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
            loop {
                let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remain.is_zero() {
                    return Err("ZMK Studio の応答がタイムアウトしました。キーボードの出力とライブ接続の種類を合わせてください。".into());
                }
                let chunk = tokio::time::timeout(remain, self.rx.recv())
                    .await
                    .map_err(|_| "ZMK Studio の応答がタイムアウトしました。キーボードの出力とライブ接続の種類を合わせてください。".to_string())?
                    .ok_or_else(|| "ZMK Studio 接続が切断されました。".to_string())?;

                for frame in self.decoder.push(&chunk) {
                    if let Some((rid, sf, sb)) = unwrap_response(&frame)? {
                        if rid == req_id {
                            check_meta_error(sf, &sb)?;
                            return Ok((sf, sb));
                        }
                    }
                }
            }
        }

        pub async fn fetch_snapshot(&mut self) -> Result<StudioSnapshot, String> {
            let result = self.read_snapshot().await;
            if self.follow_dongle && result.is_err() {
                // The selected endpoint can change before the CDC ports appear.
                // Retry only this read, not a binding edit, save or discard.
                tokio::time::sleep(Duration::from_millis(800)).await;
                return self.read_snapshot().await;
            }
            result
        }

        async fn read_snapshot(&mut self) -> Result<StudioSnapshot, String> {
            self.prepare_route().await?;
            // 1. Device Info
            let (_, info_bytes) = self.call(|id| req_core_bool(id, 1)).await?;
            let mut device_name = "M2R".to_string();
            for (f, v) in parse_fields(&info_bytes)? {
                if f == 1 {
                    if let PbVal::Bytes(b) = v {
                        for (df, dv) in parse_fields(b)? {
                            if df == 1 {
                                if let PbVal::Bytes(s) = dv {
                                    device_name = String::from_utf8_lossy(s).to_string();
                                }
                            }
                        }
                    }
                }
            }

            // 2. Lock State
            let (_, lock_bytes) = self.call(|id| req_core_bool(id, 2)).await?;
            let mut unlocked = false;
            for (f, v) in parse_fields(&lock_bytes)? {
                if f == 2 {
                    if let PbVal::Varint(st) = v {
                        unlocked = st == 1;
                    }
                }
            }

            if !unlocked {
                return Ok(StudioSnapshot {
                    connected: true,
                    unlocked: false,
                    device_name,
                    available_layers: 0,
                    behaviors: Vec::new(),
                    layers: Vec::new(),
                });
            }

            // 3. Behaviors
            let (_, bh_bytes) = self.call(req_behaviors_list).await?;
            let mut behavior_ids = Vec::new();
            for (f, v) in parse_fields(&bh_bytes)? {
                if f == 1 {
                    if let PbVal::Bytes(list_msg) = v {
                        for (lf, lv) in parse_fields(list_msg)? {
                            match (lf, lv) {
                                (1, PbVal::Varint(id)) => behavior_ids.push(id as u32),
                                (1, PbVal::Bytes(mut packed)) => {
                                    while !packed.is_empty() {
                                        if let Ok(id) = read_varint(&mut packed) {
                                            behavior_ids.push(id as u32);
                                        } else {
                                            break;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }

            let mut behaviors = Vec::new();
            let mut seen = HashMap::new();
            for bid in behavior_ids.into_iter().take(48) {
                if seen.contains_key(&bid) {
                    continue;
                }
                if let Ok((_, det_bytes)) = self.call(|id| req_behavior_details(id, bid)).await {
                    let mut name = format!("Behavior #{bid}");
                    for (f, v) in parse_fields(&det_bytes)? {
                        if f == 2 {
                            if let PbVal::Bytes(dmsg) = v {
                                for (df, dv) in parse_fields(dmsg)? {
                                    if df == 2 {
                                        if let PbVal::Bytes(s) = dv {
                                            name = String::from_utf8_lossy(s).to_string();
                                        }
                                    }
                                }
                            }
                        }
                    }
                    seen.insert(bid, true);
                    behaviors.push(StudioBehavior {
                        id: bid,
                        display_name: name,
                    });
                }
            }

            let (layers, available_layers) = self.keymap().await?;
            Ok(StudioSnapshot {
                connected: true,
                unlocked: true,
                device_name,
                available_layers,
                behaviors,
                layers,
            })
        }

        async fn keymap(&mut self) -> Result<(Vec<StudioLayer>, u32), String> {
            let (_, km_bytes) = self.call(|id| req_keymap_bool(id, 1)).await?;
            let mut layers = Vec::new();
            let mut available_layers = 0u32;
            for (f, v) in parse_fields(&km_bytes)? {
                if f == 1 {
                    if let PbVal::Bytes(km_msg) = v {
                        for (kf, kv) in parse_fields(km_msg)? {
                            match (kf, kv) {
                                (1, PbVal::Bytes(lb)) => layers.push(parse_layer(lb)?),
                                (2, PbVal::Varint(n)) => available_layers = n as u32,
                                _ => {}
                            }
                        }
                    }
                }
            }

            if layers.is_empty() { return Err("本体のレイヤーを取得できません".into()); }
            Ok((layers, available_layers))
        }

        pub async fn edit_layers(&mut self, ids: Vec<u32>, edits: Vec<LayerEdit>)
            -> Result<(Vec<StudioLayer>, u32), String> {
            self.prepare_route().await?;
            let (layers, available) = self.keymap().await?;
            if !layers.iter().map(|l| l.id).eq(ids.iter().copied()) || ids.first() != Some(&0) {
                return Err("本体のレイヤー構成が異なります。再読込してください".into());
            }
            if edits.len() > 1 && edits.iter().any(|e| !matches!(e, LayerEdit::Rename { .. })) {
                return Err("構成変更は一度に1件までです".into());
            }
            if available == 0 && matches!(edits.first(), Some(LayerEdit::Add)) {
                return Err("空きレイヤーがありません".into());
            }
            if edits.is_empty() { return Ok((layers, available)); }
            let requests = edits.iter().map(|e| e.request(&ids)).collect::<Result<Vec<_>, _>>()?;
            for (field, data) in requests {
                let mut sub = Vec::new();
                write_bytes_field(&mut sub, field, &data);
                let (_, response) = self.call(|id| encode_request(id, 5, &sub)).await?;
                check_layer_response(field, &response)?;
            }
            self.keymap().await
        }

        pub async fn set_binding(
            &mut self,
            layer_id: u32,
            key_position: i32,
            binding: &StudioBinding,
        ) -> Result<(), String> {
            self.prepare_route().await?;
            let (_, resp) = self
                .call(|id| req_set_layer_binding(id, layer_id, key_position, binding))
                .await?;
            for (f, v) in parse_fields(&resp)? {
                if f == 2 {
                    if let PbVal::Varint(code) = v {
                        if code != 0 {
                            let detail = match code {
                                1 => "無効なレイヤー/キー位置",
                                2 => "無効なビヘイビア ID",
                                3 => "無効なパラメータ",
                                _ => "不明なエラー",
                            };
                            return Err(format!("キー設定エラー: {detail} (code={code})"));
                        }
                        return Ok(());
                    }
                }
            }
            Err("キー変更の応答が不正です".into())
        }

        pub async fn save_changes(&mut self) -> Result<(), String> {
            self.prepare_route().await?;
            let (_, resp) = self.call(|id| req_keymap_bool(id, 4)).await?;
            for (f, v) in parse_fields(&resp)? {
                if f == 4 {
                    if let PbVal::Bytes(s) = v {
                        for (sf, sv) in parse_fields(s)? {
                            if matches!((sf, &sv), (1, PbVal::Varint(1))) { return Ok(()); }
                            if sf == 2 {
                                if let PbVal::Varint(err) = sv {
                                    if err != 0 {
                                        let detail = match err {
                                            2 => "フラッシュ保存に未対応のファームウェア",
                                            3 => "フラッシュ空き容量不足",
                                            _ => "保存失敗",
                                        };
                                        return Err(format!(
                                            "フラッシュ保存エラー: {detail} (code={err})"
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err("本体保存の成功を確認できません".into())
        }

        pub async fn discard_changes(&mut self) -> Result<(), String> {
            self.prepare_route().await?;
            let _ = self.call(|id| req_keymap_bool(id, 5)).await?;
            Ok(())
        }
    }

    #[test]
    fn dongle_studio_follows_selected_not_preferred_output() {
        assert!(dongle_uses_usb(&[1, 1, 2, 0, 0]).unwrap());
        assert!(!dongle_uses_usb(&[1, 2, 1, 0, 0]).unwrap());
        assert!(dongle_uses_usb(&[1, 1, 2, 0, 1]).is_err());
        assert!(dongle_uses_usb(&[1, 99, 1, 0, 0]).is_err());
    }

    #[test]
    #[ignore = "実機のドングル経由で Studio の読み取りのみを検証"]
    fn read_dongle_snapshot() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut session = StudioSession::connect("dongle").unwrap();
            let snap = session.fetch_snapshot().await.unwrap();
            println!("USB: {}, layers: {}, behaviors: {}", matches!(session.transport, Transport::Usb(_)), snap.layers.len(), snap.behaviors.len());
            assert!(snap.unlocked && !snap.behaviors.is_empty() && !snap.layers.is_empty());
        });
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub use ble_studio::StudioSession;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_edits_use_indices_for_moves_and_ids_for_names() {
        let ids = [0, 5, 1];
        assert_eq!(LayerEdit::Move { from: 1, to: 2 }.request(&ids).unwrap(), (8, vec![8, 1, 16, 2]));
        assert!(LayerEdit::Move { from: 1, to: 0 }.request(&ids).is_err());
        assert!(LayerEdit::Remove(1).request(&ids).is_ok());
        assert!(LayerEdit::Remove(2).request(&ids).is_err());
        let rename = |name: &str| LayerEdit::Rename { id: 5, name: name.into() }.request(&ids);
        assert_eq!(rename("A").unwrap(), (12, vec![8, 5, 18, 1, 65]));
        assert!(rename("あいうえおかき").is_err());
        assert!(check_layer_response(8, &[66, 2, 10, 0]).is_ok());
        assert!(check_layer_response(8, &[66, 2, 16, 1]).is_err());
        assert!(check_layer_response(12, &[96, 0]).is_ok());
        assert!(check_layer_response(12, &[]).is_err());
    }

    #[test]
    fn framing_roundtrip_with_special_bytes() {
        let raw = vec![0x01, FRAMING_SOF, FRAMING_ESC, 0x42, FRAMING_EOF, 0xFF];
        let encoded = frame_encode(&raw);
        assert_eq!(encoded.first(), Some(&FRAMING_SOF));
        assert_eq!(encoded.last(), Some(&FRAMING_EOF));

        let mut dec = FrameDecoder::default();
        let mut out = Vec::new();
        // チャンク分割受信でも正確に復元できること
        for c in encoded.chunks(3) {
            out.extend(dec.push(c));
        }
        assert_eq!(out, vec![raw]);
    }

    #[test]
    fn binding_request_encodes_zigzag_and_params() {
        let b = StudioBinding {
            behavior_id: 7,
            param1: 0x070004,
            param2: 0,
        };
        let req = req_set_layer_binding(42, 0, 12, &b);
        let fields = parse_fields(&req).expect("valid protobuf");
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].0, 1);
        assert_eq!(fields[1].0, 5);
    }
}
