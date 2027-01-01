use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// BLE バッテリーの 1 チャンネル情報（ZMK の各 Battery Service に対応）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryChannel {
    pub index: usize,
    pub label: String,
    pub percent: u8,
    pub service_handle: u16,
}

/// 履歴ポイント（スパークライン表示用）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryHistoryPoint {
    pub timestamp_sec: u64,
    pub left: Option<u8>,
    pub right: Option<u8>,
}

/// キーボード本体側の Bluetooth 登録スロット (BT 0..4)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BtProfileSlot {
    pub index: u8,
    pub paired: bool,
    pub connected: bool,
    pub active: bool,
    pub addr_type: u8,
    pub address: String,
}

/// キーボードの出力モード (USB/BLE) と Bluetooth 登録スロット一覧
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransportBtState {
    pub available: bool,
    /// 現在の出力先: "usb" | "ble" | "none" | "unknown"
    pub selected_transport: String,
    /// 優先出力先: "usb" | "ble" | "none" | "unknown"
    pub preferred_transport: String,
    pub active_profile: u8,
    pub profiles: Vec<BtProfileSlot>,
}

/// キーボード本体 RAM/NVS 上のレイヤー別エンコーダー設定（BLE ライブ制御用）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderLiveLayerState {
    pub layer: u8,
    /// 0=keymap既定, 1=scroll, 2=scroll_fast, 3=win_switcher, 4=tab_switch, 5=desk_switch,
    /// 6=volume, 7=arrow_ud, 8=arrow_lr, 9=page, 10=zoom, 11=undo_redo, 12=none, 13=custom_kp
    pub mode: u8,
    pub invert: bool,
    pub cw_keycode: u32,
    pub ccw_keycode: u32,
}

/// キーボード本体のトラックボール感度 (7d2e0004 の追加ペイロード)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackballLiveState {
    /// センサーの CPI (DT の cpi)
    pub sensor_cpi: u16,
    /// 水平 (X) の実効 CPI
    pub cpi_x: u16,
    /// 垂直 (Y) の実効 CPI
    pub cpi_y: u16,
    /// ボールスクロールの倍率 (mul / div)
    pub scroll_mul: u8,
    pub scroll_div: u8,
    /// 本体の NVS に保存していない変更がある
    pub dirty: bool,
    /// ファームウェアの既定値ではなく、ライブ設定の値を使っている
    pub overridden: bool,
    /// 精密モードと動き出しの速さ (0xB2 ブロック)。対応していないファームウェアでは None
    #[serde(default)]
    pub precision: Option<TrackballPrecision>,
}

/// 精密モード (指定レイヤーが有効な間だけカーソルを遅くする) と動き出しの速さの設定
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackballPrecision {
    /// 精密モード中の倍率 (パーセント、10〜100)
    pub percent: u8,
    /// 精密モードにするレイヤーのビットマスク (bit n = レイヤー id n。0 なら無効)
    pub layer_mask: u32,
    /// 待機中のセンサー確認間隔の上限の符号 (0=500 ms, 1=100, 2=40, 3=20)
    pub idle_code: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HoldTiming {
    pub mod_ms: u16,
    pub layer_ms: u16,
    pub prefer_hold: bool,
    pub dirty: bool,
}

pub fn hold_packet(mod_ms: u16, layer_ms: u16, prefer: bool, save: bool) -> Result<Vec<u8>, String> {
    if [mod_ms, layer_ms].iter().any(|ms| !(80..=350).contains(ms) || ms % 10 != 0) {
        return Err("長押し判定は 80〜350 ms の範囲で 10 ms 刻みにしてください".into());
    }
    Ok(vec![0x0b, (mod_ms / 10) as u8, (layer_ms / 10) as u8, prefer as u8 | (save as u8) << 1])
}

fn parse_hold_timing(extra: &[u8]) -> Option<HoldTiming> {
    let at = if extra.first() == Some(&M2R_TB_READ_ID) { M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE } else { 0 };
    let [0x48, m @ 8..=35, l @ 8..=35, flags @ 0..=3, ..] = *extra.get(at..)? else { return None };
    Some(HoldTiming {
        mod_ms: m as u16 * 10, layer_ms: l as u16 * 10,
        prefer_hold: flags & 1 != 0, dirty: flags & 2 != 0,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    #[serde(default)]
    persistent: bool,
    active: bool,
    sent: u32,
    missed: u32,
    reconnects: u32,
    held: Vec<bool>,
    presses: Vec<u32>,
}

fn valid_alphabet(keys: &[u8]) -> bool {
    keys.len() == 26 && keys.iter().all(u8::is_ascii_uppercase)
        && (b'A'..=b'Z').all(|letter| keys.contains(&letter))
}

pub fn encode_double_click(alternate: bool, keys: &str) -> Result<Vec<u8>, String> {
    if !valid_alphabet(keys.as_bytes()) {
        return Err("A〜Z をそれぞれ1回ずつ指定してください".into());
    }
    let mut packet = vec![0x0d, alternate as u8];
    packet.extend_from_slice(keys.as_bytes());
    Ok(packet)
}

fn parse_double_click(extra: &[u8]) -> Option<(bool, String)> {
    parse_hold_timing(extra)?;
    let offset = if extra[0] == M2R_TB_READ_ID { M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE } else { 0 };
    let diag = extra.get(offset + 4..)?;
    if diag.first() != Some(&0xd2) { return None; }
    let [0x4c, action @ 0..=1, keys @ ..] = diag.get(20 + 43 * 4..20 + 43 * 4 + 28)? else { return None };
    valid_alphabet(keys).then(|| (*action == 1, String::from_utf8_lossy(keys).into_owned()))
}

fn parse_diagnostics(extra: &[u8]) -> Option<Diagnostics> {
    parse_hold_timing(extra)?;
    let offset = if extra[0] == M2R_TB_READ_ID { M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE } else { 0 };
    let data = extra.get(offset + 4..)?;
    let width = match data.first()? {
        0xd1 => 2, // v0.22: temporary, one-hour measurement
        0xd2 => 4, // v0.23: cumulative, stored on the keyboard
        _ => return None,
    };
    let data = data.get(..20 + 43 * width)?;
    if data[1] > 1 { return None; }
    let word = |i| u32::from_le_bytes([data[i], data[i+1], data[i+2], data[i+3]]);
    Some(Diagnostics {
        persistent: width == 4,
        active: data[1] == 1,
        sent: word(2), missed: word(6), reconnects: word(10),
        held: (0..43).map(|i| data[14 + i / 8] & (1 << (i % 8)) != 0).collect(),
        presses: data[20..].chunks_exact(width).map(|v| {
            if width == 4 { u32::from_le_bytes([v[0], v[1], v[2], v[3]]) }
            else { u16::from_le_bytes([v[0], v[1]]) as u32 }
        }).collect(),
    })
}

/// キーボード本体のエンコーダーライブ設定スナップショット
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderLiveState {
    #[serde(default)]
    pub double_click: Option<(bool, String)>,
    /// ファームウェアが対応していなければ None
    #[serde(default)]
    pub trackball: Option<TrackballLiveState>,
    pub automouse: Option<(u8, bool)>,
    #[serde(default)]
    pub hold_timing: Option<HoldTiming>,
    #[serde(default)]
    pub diagnostics: Option<Diagnostics>,
    pub available: bool,
    pub dirty: bool,
    pub scroll_normal: u16,
    pub scroll_fast: u16,
    pub layers: Vec<EncoderLiveLayerState>,
}

/// キーボード本体のホスト OS (Windows / macOS) プロファイル状態 (Char 7d2e0005)
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostOsState {
    pub available: bool,
    /// 現在の実効 OS: "windows" | "macos"
    pub active_os: String,
    /// macOS 接続時にエンコーダー・トラックボールのスクロール方向を自動反転するか
    pub mac_invert_scroll: bool,
    /// USB 接続時の記憶設定: "auto" | "windows" | "macos"
    pub usb_os: String,
    /// 各 BT スロット (0..N-1) の記憶設定: "auto" | "windows" | "macos"
    pub bt_os: Vec<String>,
    /// 2.4GHz ドングル用の設定と判定結果 (対応していないファームウェアでは None)
    #[serde(default)]
    pub dongle: Option<DongleHostOs>,
}

/// ドングルを挿した PC の OS。`manual` の "auto" は自動、それ以外の "auto" は「なし」
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DongleHostOs {
    /// キーボードがドングル接続で起動しているか
    pub active: bool,
    /// 手動設定
    pub manual: String,
    /// いまの USB 接続で Console が通知した OS
    pub notified: String,
    /// いまの USB 接続のドングルの推定
    pub guess: String,
    /// 自動で最後に判定できた OS
    pub last: String,
    /// ドングルの登録 (1 台しか登録できない v0.19 以前では None)
    #[serde(default)]
    pub slots: Option<DongleRegistry>,
}

/// 本体が覚えているドングル。形式は m2r_rf.h の `m2r_rf_slots_info`
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DongleRegistry {
    /// 2.4GHz で起動しているか
    pub active: bool,
    pub registered: Vec<bool>,
    pub current: u8,
    /// 番号ごとの鍵の識別子。ドングルが返す値と一致すれば、その番号に登録されている
    pub ids: Vec<u16>,
}

pub const DONGLE_SLOTS: u8 = 5;

fn parse_dongle_registry(active: bool, b: &[u8]) -> Option<DongleRegistry> {
    let b = b.get(..2 + 2 * DONGLE_SLOTS as usize)?;
    Some(DongleRegistry {
        active,
        registered: (0..DONGLE_SLOTS).map(|i| b[0] & (1 << i) != 0).collect(),
        current: b[1],
        ids: b[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(),
    })
}

/// キーボードの現在状態スナップショット
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardStatus {
    pub found: bool,
    pub connected: bool,
    pub device_name: String,
    pub device_id: String,
    pub bluetooth_address: String,
    /// 右（Central）のバッテリー残量 (%)
    pub right_battery: Option<u8>,
    /// 左（Peripheral）のバッテリー残量 (%)
    pub left_battery: Option<u8>,
    /// 取得できたすべての BAS チャンネル一覧
    pub channels: Vec<BatteryChannel>,
    /// ZMK Studio BLE GATT サービスが利用可能か
    pub studio_available: bool,
    /// M2R アクティブレイヤー BLE GATT 通知サービスが購読中か
    pub layer_notify_available: bool,
    #[serde(default)]
    pub game_mode: bool,
    #[serde(default)]
    pub alternate_layout: bool,
    /// M2R エンコーダー BLE ライブ制御キャラクタリスティック (7d2e0004) が利用可能か
    #[serde(default)]
    pub encoder_live_available: bool,
    /// M2R 出力モード・BT プロファイル状態
    #[serde(default)]
    pub transport_bt: TransportBtState,
    /// M2R ホスト OS (Windows / macOS) プロファイル状態
    #[serde(default)]
    pub host_os: HostOsState,
    /// いま入力に使っている経路: "dongle" | "ble" | "usb" | "" (未接続)
    #[serde(default)]
    pub link_mode: String,
    /// 2.4GHz ドングルの状態 (挿さっていなければ None)
    #[serde(default)]
    pub dongle: Option<crate::dongle::DongleState>,
    /// BLE が切断された回数。数秒で再接続すると connected の変化に現れないため、画面側の接続し直しに使う。
    /// macOS の BLE 接続以外では 0 のまま
    #[serde(default)]
    pub link_seq: u32,
    /// 最終更新 UNIX 秒
    pub updated_at: u64,
    /// 直近の取得エラー（なければ None）
    pub last_error: Option<String>,
}

/// ペアリング済み BLE デバイスの要約（デバイス一覧選択用）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BleDeviceInfo {
    pub id: String,
    pub name: String,
    pub connected: bool,
}

pub fn now_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// M2R アクティブレイヤー通知 BLE Service UUID
pub const M2R_LAYER_SERVICE_UUID_STR: &str = "7d2e0000-4d32-5200-8000-00805f9b34fb";
/// M2R アクティブレイヤー通知 BLE Characteristic UUID
#[allow(dead_code)]
pub const M2R_LAYER_CHAR_UUID_STR: &str = "7d2e0001-4d32-5200-8000-00805f9b34fb";
/// M2R 出力モード・BT プロファイル状態 BLE Characteristic UUID
pub const M2R_STATUS_CHAR_UUID_STR: &str = "7d2e0002-4d32-5200-8000-00805f9b34fb";
/// M2R 出力モード・BT プロファイル制御 BLE Characteristic UUID
pub const M2R_CONTROL_CHAR_UUID_STR: &str = "7d2e0003-4d32-5200-8000-00805f9b34fb";
/// M2R ロータリーエンコーダーライブ制御 BLE Characteristic UUID
pub const M2R_ENCODER_CHAR_UUID_STR: &str = "7d2e0004-4d32-5200-8000-00805f9b34fb";
/// M2R ホスト OS プロファイル BLE Characteristic UUID
#[allow(dead_code)]
pub const M2R_HOST_OS_CHAR_UUID_STR: &str = "7d2e0005-4d32-5200-8000-00805f9b34fb";

/// ZMK Studio BLE Service UUID: 00000000-0196-6107-c967-c5cfb1c2482a
#[cfg(windows)]
pub const ZMK_STUDIO_SERVICE_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x00000000_0196_6107_c967_c5cfb1c2482a);

/// ZMK Studio BLE RPC Characteristic UUID: 00000001-0196-6107-c967-c5cfb1c2482a
#[cfg(windows)]
pub const ZMK_STUDIO_RPC_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x00000001_0196_6107_c967_c5cfb1c2482a);

/// M2R アクティブレイヤー通知 BLE Service UUID: 7d2e0000-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_LAYER_SERVICE_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0000_4d32_5200_8000_00805f9b34fb);

/// M2R アクティブレイヤー通知 BLE Characteristic UUID: 7d2e0001-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_LAYER_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0001_4d32_5200_8000_00805f9b34fb);

/// M2R 出力モード・BT プロファイル状態 BLE Characteristic UUID: 7d2e0002-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_STATUS_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0002_4d32_5200_8000_00805f9b34fb);

/// M2R 出力モード・BT プロファイル制御 BLE Characteristic UUID: 7d2e0003-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_CONTROL_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0003_4d32_5200_8000_00805f9b34fb);

/// M2R ロータリーエンコーダーライブ制御 BLE Characteristic UUID: 7d2e0004-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_ENCODER_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0004_4d32_5200_8000_00805f9b34fb);

/// M2R ホスト OS プロファイル BLE Characteristic UUID: 7d2e0005-4d32-5200-8000-00805f9b34fb
#[cfg(windows)]
pub const M2R_HOST_OS_CHAR_GUID: windows::core::GUID =
    windows::core::GUID::from_u128(0x7d2e0005_4d32_5200_8000_00805f9b34fb);

pub const M2R_CMD_SET_OUTPUT: u8 = 0x01;
pub const M2R_CMD_SELECT_PROFILE: u8 = 0x02;
pub const M2R_CMD_CLEAR_PROFILE: u8 = 0x03;
pub const M2R_CMD_CLEAR_ALL: u8 = 0x04;
pub const M2R_CMD_OTA: u8 = 0x05;
pub const M2R_CMD_USE_DONGLE: u8 = 0x06;
/// `M2R_CMD_USE_DONGLE` の引数。番号 (0〜4) を足す。値は m2r_rf.h と同じ
pub const DONGLE_SELECT: u8 = 2;
pub const DONGLE_ADD: u8 = 10;
pub const DONGLE_REMOVE: u8 = 20;

pub const M2R_ENC_CMD_SET_LAYER: u8 = 0x01;
pub const M2R_ENC_CMD_SET_SPEEDS: u8 = 0x02;
pub const M2R_ENC_CMD_SAVE: u8 = 0x03;
pub const M2R_ENC_CMD_RESET: u8 = 0x04;
/// トラックボール感度: [0x06, x u16 LE, y u16 LE, mul, div] を RAM へ反映
pub const M2R_TB_CMD_SET: u8 = 0x06;
/// トラックボール感度を本体の NVS へ保存
pub const M2R_TB_CMD_SAVE: u8 = 0x07;
/// トラックボール感度の上書きを消して、ファームウェアの既定値へ戻す
pub const M2R_TB_CMD_RESET: u8 = 0x08;
/// 7d2e0004 の追加ペイロードの識別バイトと長さ
pub const M2R_TB_READ_ID: u8 = 0xB1;
pub const M2R_TB_READ_SIZE: usize = 12;
/// 0xB1 ブロックの直後に付く精密モードのブロック (識別、倍率、マスク u32 LE、動き出しの速さ、予約)
pub const M2R_TB_PREC_READ_ID: u8 = 0xB2;
pub const M2R_TB_PREC_READ_SIZE: usize = 8;
/// 精密モード: [0x09, percent, mask u32 LE] を RAM へ反映
pub const M2R_TB_CMD_SET_PRECISION: u8 = 0x09;
/// 動き出しの速さ: [0x0A, 符号] を RAM へ反映 (センサーへはファームウェアが書き込む)
pub const M2R_TB_CMD_SET_IDLE: u8 = 0x0A;
pub const M2R_TB_PRECISION_PERCENT_MIN: u8 = 10;
pub const M2R_TB_PRECISION_PERCENT_MAX: u8 = 100;
pub const M2R_TB_IDLE_CODE_MAX: u8 = 3;

pub const M2R_HOST_OS_CMD_SET_BT_SLOT: u8 = 0x01;
pub const M2R_HOST_OS_CMD_SET_USB: u8 = 0x02;
#[allow(dead_code)]
pub const M2R_HOST_OS_CMD_SET_ACTIVE: u8 = 0x03;
pub const M2R_HOST_OS_CMD_SET_FLAGS: u8 = 0x04;
pub const M2R_HOST_OS_CMD_SET_DONGLE: u8 = 0x05;
pub const M2R_HOST_OS_CMD_NOTIFY_DONGLE: u8 = 0x06;
pub const M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL: u8 = 0x01;

pub const M2R_HOST_OS_SLOT_AUTO: u8 = 0;
pub const M2R_HOST_OS_SLOT_WINDOWS: u8 = 1;
pub const M2R_HOST_OS_SLOT_MACOS: u8 = 2;

/// このアプリを実行している PC の OS コードを返す (1=Windows, 2=macOS)
pub fn current_pc_host_os_code() -> u8 {
    #[cfg(target_os = "macos")]
    {
        M2R_HOST_OS_SLOT_MACOS
    }
    #[cfg(not(target_os = "macos"))]
    {
        M2R_HOST_OS_SLOT_WINDOWS
    }
}

fn host_os_slot_code_to_str(code: u8) -> String {
    match code {
        M2R_HOST_OS_SLOT_WINDOWS => "windows",
        M2R_HOST_OS_SLOT_MACOS => "macos",
        _ => "auto",
    }
    .to_string()
}

pub fn host_os_slot_str_to_code(s: &str) -> Result<u8, String> {
    match s {
        "auto" => Ok(M2R_HOST_OS_SLOT_AUTO),
        "windows" => Ok(M2R_HOST_OS_SLOT_WINDOWS),
        "macos" => Ok(M2R_HOST_OS_SLOT_MACOS),
        _ => Err(format!("不正なホスト OS 指定です: {s}")),
    }
}

/// 7d2e0005 の Read / Notify ペイロード (5 + N bytes。ドングル用の 5 bytes が続くことがある) をパースする
pub fn parse_host_os_state(bytes: &[u8]) -> Option<HostOsState> {
    if bytes.len() < 5 || bytes[0] != 1 {
        return None;
    }
    let count = bytes[4] as usize;
    if bytes.len() < 5 + count {
        return None;
    }
    let active_os = if bytes[1] == 1 { "macos" } else { "windows" }.to_string();
    let mac_invert_scroll = (bytes[2] & M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL) != 0;
    let usb_os = host_os_slot_code_to_str(bytes[3]);
    let bt_os = bytes[5..5 + count]
        .iter()
        .map(|&b| host_os_slot_code_to_str(b))
        .collect();
    let dongle = match bytes.get(5 + count..10 + count) {
        Some(&[active, manual, notified, guess, last]) => Some(DongleHostOs {
            active: active & 1 != 0,
            manual: host_os_slot_code_to_str(manual),
            notified: host_os_slot_code_to_str(notified),
            guess: host_os_slot_code_to_str(guess),
            last: host_os_slot_code_to_str(last),
            slots: parse_dongle_registry(active & 1 != 0, &bytes[10 + count..]),
        }),
        _ => None,
    };
    Some(HostOsState {
        available: true,
        active_os,
        mac_invert_scroll,
        usb_os,
        bt_os,
        dongle,
    })
}

pub fn encode_host_os_set_bt_slot(slot: u8, os_code: u8) -> [u8; 3] {
    [M2R_HOST_OS_CMD_SET_BT_SLOT, slot, os_code]
}

pub fn library_io(
    id: &str,
    data: Option<Vec<u8>>,
    #[cfg(windows)] subscription: Option<&LayerSubscription>,
) -> Result<Vec<u8>, String> {
    let mut packets = Vec::new();
    if let Some(bytes) = &data {
        if !(10..=512).contains(&bytes.len()) { return Err("本体容量は512バイトです".into()); }
        let nonce = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().subsec_nanos() | 1).to_le_bytes();
        for offset in (0..bytes.len()).step_by(14).chain(std::iter::once(bytes.len())) {
            let mut packet = nonce.to_vec();
            packet.extend((offset as u16).to_le_bytes());
            packet.extend(&bytes[offset..bytes.len().min(offset+14)]);
            packets.push(packet);
        }
    }
    let result = if matches!(id, "usb" | "dongle") {
        for packet in packets { crate::live_request(id, 4, &packet)?; }
        crate::live_request(id, 4, &[])?
    } else {
    #[cfg(target_os = "windows")]
    let result = win_ble::library_io(id, &packets, subscription)?;
    #[cfg(target_os = "macos")]
    let result = {
        let uuid = "7d2e0006-4d32-5200-8000-00805f9b34fb";
        for packet in packets {
            macos_ble::write_char_raw(id, M2R_LAYER_SERVICE_UUID_STR, uuid, &packet)?;
        }
        macos_ble::read_char_raw(id, M2R_LAYER_SERVICE_UUID_STR, uuid)?
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let result = Vec::<u8>::new();
    result
    };
    if result.is_empty() || data.as_ref().is_some_and(|d| *d != result) {
        return Err("本体の保存を確認できません。再読込してください".into());
    }
    Ok(result)
}

pub fn encode_host_os_set_usb(os_code: u8) -> [u8; 2] {
    [M2R_HOST_OS_CMD_SET_USB, os_code]
}

pub fn encode_host_os_set_dongle(os_code: u8) -> [u8; 2] {
    [M2R_HOST_OS_CMD_SET_DONGLE, os_code]
}

pub fn encode_host_os_notify_dongle(os_code: u8) -> [u8; 2] {
    [M2R_HOST_OS_CMD_NOTIFY_DONGLE, os_code]
}

pub fn encode_host_os_set_flags(mac_invert_scroll: bool) -> [u8; 2] {
    [
        M2R_HOST_OS_CMD_SET_FLAGS,
        if mac_invert_scroll {
            M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL
        } else {
            0
        },
    ]
}

fn transport_code_to_str(code: u8) -> String {
    match code {
        0 => "none",
        1 => "usb",
        2 => "ble",
        _ => "unknown",
    }
    .to_string()
}

/// 7d2e0002 のフル Read ペイロード (5 + N*8 bytes) をパースする
pub fn parse_transport_bt_full(bytes: &[u8]) -> Option<TransportBtState> {
    if bytes.len() < 5 || bytes[0] != 1 {
        return None;
    }
    let count = bytes[4] as usize;
    if bytes.len() < 5 + count * 8 {
        return None;
    }
    let mut profiles = Vec::with_capacity(count);
    for i in 0..count {
        let slot = &bytes[5 + i * 8..5 + (i + 1) * 8];
        let flags = slot[0];
        let paired = (flags & 0x01) != 0;
        let connected = (flags & 0x02) != 0;
        let active = (flags & 0x04) != 0;
        let addr_type = slot[1];
        // Zephyr の bt_addr_t.val はリトルエンディアンなので逆順に表示する
        let address = if paired {
            format!(
                "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                slot[7], slot[6], slot[5], slot[4], slot[3], slot[2]
            )
        } else {
            String::new()
        };
        profiles.push(BtProfileSlot {
            index: i as u8,
            paired,
            connected,
            active,
            addr_type,
            address,
        });
    }
    Some(TransportBtState {
        available: true,
        selected_transport: transport_code_to_str(bytes[1]),
        preferred_transport: transport_code_to_str(bytes[2]),
        active_profile: bytes[3],
        profiles,
    })
}

/// 7d2e0002 の要約 Notify ペイロード (5 + N bytes) を既存状態へ反映する。
/// 戻り値: (反映成功か, アドレス補完のためフル Read が必要か)
pub fn apply_transport_bt_notify(state: &mut TransportBtState, bytes: &[u8]) -> (bool, bool) {
    if bytes.len() < 5 || bytes[0] != 1 {
        return (false, false);
    }
    let count = bytes[4] as usize;
    if bytes.len() < 5 + count {
        return (false, false);
    }

    state.available = true;
    state.selected_transport = transport_code_to_str(bytes[1]);
    state.preferred_transport = transport_code_to_str(bytes[2]);
    state.active_profile = bytes[3];

    let mut need_full_read = state.profiles.len() != count;
    if state.profiles.len() != count {
        state.profiles = (0..count)
            .map(|i| BtProfileSlot {
                index: i as u8,
                paired: false,
                connected: false,
                active: false,
                addr_type: 0,
                address: String::new(),
            })
            .collect();
    }

    for i in 0..count {
        let flags = bytes[5 + i];
        let paired = (flags & 0x01) != 0;
        let connected = (flags & 0x02) != 0;
        let active = (flags & 0x04) != 0;
        let slot = &mut state.profiles[i];
        slot.paired = paired;
        slot.connected = connected;
        slot.active = active;
        if !paired {
            slot.addr_type = 0;
            slot.address.clear();
        } else if slot.address.is_empty() {
            need_full_read = true;
        }
    }

    (true, need_full_read)
}

/// 7d2e0004 の Read ペイロード (8 + L*10 bytes) をパースする
pub fn parse_encoder_live_state(bytes: &[u8]) -> Option<EncoderLiveState> {
    if bytes.len() < 8 || bytes[0] != 1 {
        return None;
    }
    let layer_count = bytes[1] as usize;
    if bytes.len() < 8 + layer_count * 10 {
        return None;
    }
    let scroll_normal = u16::from_le_bytes([bytes[2], bytes[3]]);
    let scroll_fast = u16::from_le_bytes([bytes[4], bytes[5]]);
    let dirty = (bytes[6] & 0x01) != 0;

    let mut layers = Vec::with_capacity(layer_count);
    for i in 0..layer_count {
        let slot = &bytes[8 + i * 10..8 + (i + 1) * 10];
        layers.push(EncoderLiveLayerState {
            layer: i as u8,
            mode: slot[0],
            invert: (slot[1] & 0x01) != 0,
            cw_keycode: u32::from_le_bytes([slot[2], slot[3], slot[4], slot[5]]),
            ccw_keycode: u32::from_le_bytes([slot[6], slot[7], slot[8], slot[9]]),
        });
    }

    Some(EncoderLiveState {
        trackball: parse_trackball_live_state(&bytes[8 + layer_count * 10..]),
        double_click: parse_double_click(&bytes[8 + layer_count * 10..]),
        diagnostics: parse_diagnostics(&bytes[8 + layer_count * 10..]),
        hold_timing: parse_hold_timing(&bytes[8 + layer_count * 10..]),
        automouse: (bytes[7] & 0x80 != 0).then_some((bytes[7] & 31, bytes[7] & 0x40 != 0)),
        available: true,
        dirty,
        scroll_normal,
        scroll_fast,
        layers,
    })
}

/// エンコーダー設定の直後に付くトラックボール感度 (12 bytes) をパースする。
/// 追加バイトがない・識別が違うときは None (対応していないファームウェア)。
pub fn parse_trackball_live_state(extra: &[u8]) -> Option<TrackballLiveState> {
    if extra.len() < M2R_TB_READ_SIZE || extra[0] != M2R_TB_READ_ID {
        return None;
    }
    Some(TrackballLiveState {
        dirty: extra[1] & 0x01 != 0,
        overridden: extra[1] & 0x02 != 0,
        sensor_cpi: u16::from_le_bytes([extra[2], extra[3]]),
        cpi_x: u16::from_le_bytes([extra[4], extra[5]]),
        cpi_y: u16::from_le_bytes([extra[6], extra[7]]),
        scroll_mul: extra[8],
        scroll_div: extra[9],
        precision: parse_trackball_precision(&extra[M2R_TB_READ_SIZE..]),
    })
}

/// 0xB1 ブロックの直後の精密モードのブロック (8 bytes) をパースする。
/// 無い・途中で切れている・識別や値が不正なときは None (旧ファームウェア)。
pub fn parse_trackball_precision(block: &[u8]) -> Option<TrackballPrecision> {
    if block.len() < M2R_TB_PREC_READ_SIZE || block[0] != M2R_TB_PREC_READ_ID {
        return None;
    }
    let percent = block[1];
    let idle_code = block[6];
    if !(M2R_TB_PRECISION_PERCENT_MIN..=M2R_TB_PRECISION_PERCENT_MAX).contains(&percent)
        || idle_code > M2R_TB_IDLE_CODE_MAX
    {
        return None;
    }
    Some(TrackballPrecision {
        percent,
        layer_mask: u32::from_le_bytes([block[2], block[3], block[4], block[5]]),
        idle_code,
    })
}

/// 本体が受け付ける範囲 (倍率 10〜100、マスクの bit0 = レイヤー 0 は不可) かどうかを確かめる
pub fn validate_trackball_precision(percent: u8, layer_mask: u32) -> Result<(), String> {
    if !(M2R_TB_PRECISION_PERCENT_MIN..=M2R_TB_PRECISION_PERCENT_MAX).contains(&percent) {
        return Err("精密モードの倍率は 10〜100 % の範囲で指定してください。".into());
    }
    if layer_mask & 1 != 0 {
        return Err("レイヤー 0 は精密モードの対象にできません。".into());
    }
    Ok(())
}

pub fn encode_trackball_precision(percent: u8, layer_mask: u32) -> [u8; 6] {
    let mut buf = [0u8; 6];
    buf[0] = M2R_TB_CMD_SET_PRECISION;
    buf[1] = percent;
    buf[2..6].copy_from_slice(&layer_mask.to_le_bytes());
    buf
}

/// 動き出しの速さの符号 (0〜3) を確かめる
pub fn validate_trackball_idle(idle_code: u8) -> Result<(), String> {
    if idle_code > M2R_TB_IDLE_CODE_MAX {
        return Err("動き出しの速さは 0〜3 の範囲で指定してください。".into());
    }
    Ok(())
}

pub fn encode_trackball_idle(idle_code: u8) -> [u8; 2] {
    [M2R_TB_CMD_SET_IDLE, idle_code]
}

/// 本体が受け付ける範囲 (CPI 200〜3200、mul 1〜16、div 1〜64) かどうかを確かめる
pub fn validate_trackball_values(
    cpi_x: u16,
    cpi_y: u16,
    scroll_mul: u8,
    scroll_div: u8,
) -> Result<(), String> {
    if !(200..=3200).contains(&cpi_x) || !(200..=3200).contains(&cpi_y) {
        return Err("CPI は 200〜3200 の範囲で指定してください。".into());
    }
    if !(1..=16).contains(&scroll_mul) || !(1..=64).contains(&scroll_div) {
        return Err("スクロール倍率は mul 1〜16、div 1〜64 の範囲で指定してください。".into());
    }
    Ok(())
}

pub fn encode_trackball_set(cpi_x: u16, cpi_y: u16, scroll_mul: u8, scroll_div: u8) -> [u8; 7] {
    let mut buf = [0u8; 7];
    buf[0] = M2R_TB_CMD_SET;
    buf[1..3].copy_from_slice(&cpi_x.to_le_bytes());
    buf[3..5].copy_from_slice(&cpi_y.to_le_bytes());
    buf[5] = scroll_mul;
    buf[6] = scroll_div;
    buf
}

pub fn encode_encoder_set_layer(
    layer: u8,
    mode: u8,
    invert: bool,
    cw_keycode: u32,
    ccw_keycode: u32,
) -> [u8; 12] {
    let mut buf = [0u8; 12];
    buf[0] = M2R_ENC_CMD_SET_LAYER;
    buf[1] = layer;
    buf[2] = mode;
    buf[3] = if invert { 0x01 } else { 0x00 };
    buf[4..8].copy_from_slice(&cw_keycode.to_le_bytes());
    buf[8..12].copy_from_slice(&ccw_keycode.to_le_bytes());
    buf
}

pub fn encode_encoder_set_speeds(scroll_normal: u16, scroll_fast: u16) -> [u8; 5] {
    let mut buf = [0u8; 5];
    buf[0] = M2R_ENC_CMD_SET_SPEEDS;
    buf[1..3].copy_from_slice(&scroll_normal.to_le_bytes());
    buf[3..5].copy_from_slice(&scroll_fast.to_le_bytes());
    buf
}

#[cfg(windows)]
mod win_ble {
    use super::*;
    use std::sync::Arc;
    use windows::core::HSTRING;
    use windows::Devices::Bluetooth::GenericAttributeProfile::{
        GattCharacteristic, GattCharacteristicUuids,
        GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus,
        GattDescriptorUuids, GattDeviceService, GattServiceUuids, GattValueChangedEventArgs,
        GattWriteOption,
    };
    use windows::Devices::Bluetooth::{
        BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
    };
    use windows::Devices::Enumeration::DeviceInformation;
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, DataWriter};

    /// M2R カスタム GATT 通知の購読ハンドル (レイヤー通知 + 出力/BT 状態通知 + 制御 + エンコーダー)。
    /// Drop するまでデバイス・サービス・キャラクタリスティックを保持して通知を維持する。
    pub struct LayerSubscription {
        pub device_id: String,
        _dev: BluetoothLEDevice,
        _svc: GattDeviceService,
        ch: GattCharacteristic,
        token: i64,
        status_ch: Option<(GattCharacteristic, i64)>,
        control_ch: Option<GattCharacteristic>,
        encoder_ch: Option<GattCharacteristic>,
        host_os_ch: Option<(GattCharacteristic, Option<i64>)>,
    }

    // WinRT の BLE/GATT オブジェクトはアジャイルオブジェクトのためスレッド間移動可能
    unsafe impl Send for LayerSubscription {}

    impl Drop for LayerSubscription {
        fn drop(&mut self) {
            let _ = self.ch.RemoveValueChanged(self.token);
            let _ = self.ch.WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::None,
            );
            if let Some((sch, stok)) = &self.status_ch {
                let _ = sch.RemoveValueChanged(*stok);
                let _ = sch.WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::None,
                );
            }
            if let Some((och, Some(otok))) = &self.host_os_ch {
                let _ = och.RemoveValueChanged(*otok);
                let _ = och.WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::None,
                );
            }
        }
    }

    /// WinRT で不要な全サービス再発見を避けるため Cached を優先し、未検出時のみ Uncached を試す
    fn find_service_prefer_cached(
        dev: &BluetoothLEDevice,
        uuid: windows::core::GUID,
    ) -> Result<GattDeviceService, String> {
        for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
            if let Ok(res) = dev
                .GetGattServicesForUuidWithCacheModeAsync(uuid, mode)
                .and_then(|op| op.get())
            {
                if let Ok(list) = res.Services() {
                    if let Ok(svc) = list.GetAt(0) {
                        return Ok(svc);
                    }
                }
            }
        }
        Err("GATT service not found".to_string())
    }

    fn find_char_prefer_cached(
        svc: &GattDeviceService,
        uuid: windows::core::GUID,
    ) -> Result<GattCharacteristic, String> {
        for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
            if let Ok(res) = svc
                .GetCharacteristicsForUuidWithCacheModeAsync(uuid, mode)
                .and_then(|op| op.get())
            {
                if let Ok(list) = res.Characteristics() {
                    if let Ok(ch) = list.GetAt(0) {
                        return Ok(ch);
                    }
                }
            }
        }
        Err("GATT characteristic not found".to_string())
    }

    fn write_char_bytes(ch: &GattCharacteristic, payload: &[u8]) -> Result<(), String> {
        let writer = DataWriter::new().map_err(|e| format!("DataWriter error: {e}"))?;
        writer
            .WriteBytes(payload)
            .map_err(|e| format!("WriteBytes error: {e}"))?;
        let buf = writer
            .DetachBuffer()
            .map_err(|e| format!("DetachBuffer error: {e}"))?;

        let status = ch
            .WriteValueWithOptionAsync(&buf, GattWriteOption::WriteWithResponse)
            .map_err(|e| format!("GATT write failed: {e}"))?
            .get()
            .map_err(|e| format!("GATT write wait failed: {e}"))?;

        if status != GattCommunicationStatus::Success {
            return Err(format!("コマンド送信に失敗しました: {:?}", status));
        }
        Ok(())
    }

    // Windows may deny discovery on a second service while notifications are active.
    // Enumerate the subscribed service, refreshing its attribute list after an update.
    fn library_characteristic(svc: &GattDeviceService) -> Result<GattCharacteristic, String> {
        let uuid = windows::core::GUID::from_u128(0x7d2e0006_4d32_5200_8000_00805f9b34fb);
        for mode in [BluetoothCacheMode::Cached, BluetoothCacheMode::Uncached] {
            let result = svc.GetCharacteristicsWithCacheModeAsync(mode)
                .and_then(|op| op.get()).map_err(|e| format!("本体保存サービスの検索に失敗: {e}"))?;
            let status = result.Status().map_err(|e| e.to_string())?;
            if status != GattCommunicationStatus::Success {
                if mode == BluetoothCacheMode::Cached { continue; }
                return Err(format!("本体保存サービスに接続できません ({status:?})。再読込してください"));
            }
            let chars = result.Characteristics().map_err(|e| e.to_string())?;
            for i in 0..chars.Size().map_err(|e| e.to_string())? {
                let ch = chars.GetAt(i).map_err(|e| e.to_string())?;
                if ch.Uuid().ok() == Some(uuid) { return Ok(ch); }
            }
        }
        Err("本体保存の通信項目がありません。Bluetoothの再接続後に再読込してください".into())
    }

    pub(super) fn library_io(
        id: &str, packets: &[Vec<u8>], subscription: Option<&LayerSubscription>,
    ) -> Result<Vec<u8>, String> {
        let dev;
        let svc;
        let ch = if let Some(sub) = subscription.filter(|s| s.device_id == id) {
            library_characteristic(&sub._svc)?
        } else {
            dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))
                .and_then(|op| op.get()).map_err(|e| e.to_string())?;
            svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID)?;
            library_characteristic(&svc)?
        };
        for packet in packets {
            write_char_bytes(&ch, packet)?;
        }
        let response = ch.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| op.get()).map_err(|e| e.to_string())?;
        decode_read(response).ok_or_else(|| "本体の読み取りに失敗しました".into())
    }

    fn read_char_bytes(ch: &GattCharacteristic) -> Option<Vec<u8>> {
        let read_res = ch
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| op.get())
            .or_else(|_| {
                ch.ReadValueWithCacheModeAsync(BluetoothCacheMode::Cached)
                    .and_then(|op| op.get())
            })
            .ok()?;
        decode_read(read_res)
    }

    fn decode_read(read_res: windows::Devices::Bluetooth::GenericAttributeProfile::GattReadResult) -> Option<Vec<u8>> {
        if read_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            return None;
        }
        let buf = read_res.Value().ok()?;
        let reader = DataReader::FromBuffer(&buf).ok()?;
        let len = reader.UnconsumedBufferLength().unwrap_or(0) as usize;
        if len == 0 {
            return None;
        }
        let mut bytes = vec![0u8; len];
        reader.ReadBytes(&mut bytes).ok()?;
        Some(bytes)
    }

    impl LayerSubscription {
        pub fn has_status(&self) -> bool {
            self.status_ch.is_some()
        }

        pub fn has_encoder(&self) -> bool {
            self.encoder_ch.is_some()
        }

        pub fn has_host_os(&self) -> bool {
            self.host_os_ch.is_some()
        }

        /// 保持済みの status キャラクタリスティックから最新の出力モード・BT 状態を読む
        pub fn read_transport_bt(&self) -> Option<TransportBtState> {
            let (sch, _) = self.status_ch.as_ref()?;
            let bytes = read_char_bytes(sch)?;
            parse_transport_bt_full(&bytes)
        }

        /// 保持済みの host_os キャラクタリスティック (7d2e0005) から最新のホスト OS 状態を読む
        pub fn read_host_os(&self) -> Option<HostOsState> {
            let (och, _) = self.host_os_ch.as_ref()?;
            let bytes = read_char_bytes(och)?;
            parse_host_os_state(&bytes)
        }

        /// 保持済みの host_os キャラクタリスティック (7d2e0005) へコマンドを書き込む
        pub fn write_host_os_cmd(&self, payload: &[u8]) -> Result<(), String> {
            let (och, _) = self.host_os_ch.as_ref().ok_or_else(|| {
                "ホスト OS 切替に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
            })?;
            write_char_bytes(och, payload)
        }

        /// 保持済みの control キャラクタリスティックへ制御コマンドを書き込む
        pub fn send_control(&self, payload: &[u8]) -> Result<(), String> {
            let ch = self.control_ch.as_ref().ok_or_else(|| {
                "M2R 制御キャラクタリスティックが見つかりません。最新ファームウェア（右）を書き込んでください。".to_string()
            })?;
            write_char_bytes(ch, payload)
        }

        /// 保持済みの encoder キャラクタリスティック (7d2e0004) からライブ設定を読む
        pub fn read_encoder_live(&self) -> Result<EncoderLiveState, String> {
            let ch = self.encoder_ch.as_ref().ok_or_else(|| {
                "エンコーダーライブ制御に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
            })?;
            let bytes = read_char_bytes(ch)
                .ok_or_else(|| "エンコーダー設定の読み取りに失敗しました。".to_string())?;
            parse_encoder_live_state(&bytes)
                .ok_or_else(|| "エンコーダー設定データの形式が不正です。".to_string())
        }

        /// 保持済みの encoder キャラクタリスティック (7d2e0004) へコマンドを書き込む
        pub fn write_encoder_cmd(&self, payload: &[u8]) -> Result<(), String> {
            let ch = self.encoder_ch.as_ref().ok_or_else(|| {
                "エンコーダーライブ制御に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
            })?;
            write_char_bytes(ch, payload)
        }

        pub fn subscribe<F, G, H>(
            device_id: &str,
            on_layer: F,
            on_status: G,
            on_host_os: H,
        ) -> Result<(Self, u8, Option<TransportBtState>, Option<HostOsState>), String>
        where
            F: Fn(u8) + Send + Sync + 'static,
            G: Fn(Vec<u8>) + Send + Sync + 'static,
            H: Fn(Vec<u8>) + Send + Sync + 'static,
        {
            let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
                .map_err(|e| format!("BLE open failed: {e}"))?
                .get()
                .map_err(|e| format!("BLE open wait failed: {e}"))?;

            let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID)
                .map_err(|_| "M2R layer notify service not found".to_string())?;

            let ch = find_char_prefer_cached(&svc, M2R_LAYER_CHAR_GUID)
                .map_err(|_| "M2R layer notify characteristic not found".to_string())?;

            // 初回値を読み取る（失敗しても 0 として継続）
            // Pack the optional game flag into the internal single-byte callback.
            let initial_layer = read_char_bytes(&ch)
                .and_then(|b| Some(*b.first()? | match b.get(1) { Some(1) => 0x80, Some(2) => 0x40, _ => 0 }))
                .unwrap_or(0);

            let cb = Arc::new(on_layer);
            let handler = TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                move |_sender, args| {
                    if let Some(args) = args.as_ref() {
                        if let Ok(buf) = args.CharacteristicValue() {
                            if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                if reader.UnconsumedBufferLength().unwrap_or(0) >= 1 {
                                    if let Ok(layer_idx) = reader.ReadByte() {
                                        let mode = if reader.UnconsumedBufferLength().unwrap_or(0) > 0 {
                                            reader.ReadByte().ok()
                                        } else { None };
                                        cb(layer_idx | match mode { Some(1) => 0x80, Some(2) => 0x40, _ => 0 });
                                    }
                                }
                            }
                        }
                    }
                    Ok(())
                },
            );

            let token = ch
                .ValueChanged(&handler)
                .map_err(|e| format!("Layer ValueChanged subscribe failed: {e}"))?;

            let cccd = ch
                .WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::Notify,
                )
                .map_err(|e| format!("Layer Notify enable failed: {e}"))?
                .get()
                .map_err(|e| format!("Layer Notify wait failed: {e}"))?;

            if cccd != GattCommunicationStatus::Success {
                let _ = ch.RemoveValueChanged(token);
                return Err(format!("Layer Notify CCCD failed: {:?}", cccd));
            }

            // 出力モード・BT 状態キャラクタリスティック (7d2e0002) があれば同時に購読する
            let mut initial_transport_bt = None;
            let mut status_ch = None;
            if let Ok(sch) = find_char_prefer_cached(&svc, M2R_STATUS_CHAR_GUID) {
                if let Some(bytes) = read_char_bytes(&sch) {
                    initial_transport_bt = parse_transport_bt_full(&bytes);
                }
                let scb = Arc::new(on_status);
                let shandler =
                    TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                        move |_sender, args| {
                            if let Some(args) = args.as_ref() {
                                if let Ok(buf) = args.CharacteristicValue() {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let len =
                                            reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                        if len > 0 {
                                            let mut bytes = vec![0u8; len];
                                            if reader.ReadBytes(&mut bytes).is_ok() {
                                                scb(bytes);
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(())
                        },
                    );
                if let Ok(stok) = sch.ValueChanged(&shandler) {
                    let scccd = sch
                        .WriteClientCharacteristicConfigurationDescriptorAsync(
                            GattClientCharacteristicConfigurationDescriptorValue::Notify,
                        )
                        .and_then(|op| op.get());
                    if matches!(scccd, Ok(GattCommunicationStatus::Success)) {
                        status_ch = Some((sch, stok));
                    } else {
                        let _ = sch.RemoveValueChanged(stok);
                    }
                }
            }

            let control_ch = find_char_prefer_cached(&svc, M2R_CONTROL_CHAR_GUID).ok();
            let encoder_ch = find_char_prefer_cached(&svc, M2R_ENCODER_CHAR_GUID).ok();

            // ホスト OS プロファイルキャラクタリスティック (7d2e0005) があれば読み取り & Notify 購読する
            let mut initial_host_os = None;
            let mut host_os_ch = None;
            if let Ok(och) = find_char_prefer_cached(&svc, M2R_HOST_OS_CHAR_GUID) {
                if let Some(bytes) = read_char_bytes(&och) {
                    initial_host_os = parse_host_os_state(&bytes);
                }
                let ocb = Arc::new(on_host_os);
                let ohandler =
                    TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                        move |_sender, args| {
                            if let Some(args) = args.as_ref() {
                                if let Ok(buf) = args.CharacteristicValue() {
                                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                        let len =
                                            reader.UnconsumedBufferLength().unwrap_or(0) as usize;
                                        if len > 0 {
                                            let mut bytes = vec![0u8; len];
                                            if reader.ReadBytes(&mut bytes).is_ok() {
                                                ocb(bytes);
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(())
                        },
                    );
                let mut otok_opt = None;
                if let Ok(otok) = och.ValueChanged(&ohandler) {
                    let occcd = och
                        .WriteClientCharacteristicConfigurationDescriptorAsync(
                            GattClientCharacteristicConfigurationDescriptorValue::Notify,
                        )
                        .and_then(|op| op.get());
                    if matches!(occcd, Ok(GattCommunicationStatus::Success)) {
                        otok_opt = Some(otok);
                    } else {
                        let _ = och.RemoveValueChanged(otok);
                    }
                }
                host_os_ch = Some((och, otok_opt));
            }

            Ok((
                Self {
                    device_id: device_id.to_string(),
                    _dev: dev,
                    _svc: svc,
                    ch,
                    token,
                    status_ch,
                    control_ch,
                    encoder_ch,
                    host_os_ch,
                },
                initial_layer,
                initial_transport_bt,
                initial_host_os,
            ))
        }
    }

    /// M2R エンコーダーキャラクタリスティック (7d2e0004) から現在のライブ設定を読み取る
    pub fn read_m2r_encoder(device_id: &str) -> Result<EncoderLiveState, String> {
        let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .map_err(|e| format!("BLE open failed: {e}"))?
            .get()
            .map_err(|e| format!("BLE open wait failed: {e}"))?;

        let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID).map_err(|_| {
            "M2R カスタムサービスが見つかりません。最新ファームウェアを書き込んで再ペアリングしてください。".to_string()
        })?;

        let ch = find_char_prefer_cached(&svc, M2R_ENCODER_CHAR_GUID).map_err(|_| {
            "エンコーダーライブ制御に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
        })?;

        let bytes = read_char_bytes(&ch)
            .ok_or_else(|| "エンコーダー設定の読み取りに失敗しました。".to_string())?;
        parse_encoder_live_state(&bytes)
            .ok_or_else(|| "エンコーダー設定データの形式が不正です。".to_string())
    }

    /// M2R エンコーダーキャラクタリスティック (7d2e0004) へコマンドバイト列を書き込む
    pub fn write_m2r_encoder(device_id: &str, payload: &[u8]) -> Result<(), String> {
        let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .map_err(|e| format!("BLE open failed: {e}"))?
            .get()
            .map_err(|e| format!("BLE open wait failed: {e}"))?;

        let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID).map_err(|_| {
            "M2R カスタムサービスが見つかりません。最新ファームウェアを書き込んで再ペアリングしてください。".to_string()
        })?;

        let ch = find_char_prefer_cached(&svc, M2R_ENCODER_CHAR_GUID).map_err(|_| {
            "エンコーダーライブ制御に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
        })?;

        write_char_bytes(&ch, payload)
    }

    /// M2R ホスト OS キャラクタリスティック (7d2e0005) から現在状態を読み取る
    pub fn read_m2r_host_os(device_id: &str) -> Result<HostOsState, String> {
        let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .map_err(|e| format!("BLE open failed: {e}"))?
            .get()
            .map_err(|e| format!("BLE open wait failed: {e}"))?;

        let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID).map_err(|_| {
            "M2R カスタムサービスが見つかりません。最新ファームウェアを書き込んで再ペアリングしてください。".to_string()
        })?;

        let ch = find_char_prefer_cached(&svc, M2R_HOST_OS_CHAR_GUID).map_err(|_| {
            "ホスト OS 切替に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
        })?;

        let bytes = read_char_bytes(&ch)
            .ok_or_else(|| "ホスト OS 設定の読み取りに失敗しました。".to_string())?;
        parse_host_os_state(&bytes)
            .ok_or_else(|| "ホスト OS 設定データの形式が不正です。".to_string())
    }

    /// M2R ホスト OS キャラクタリスティック (7d2e0005) へコマンドバイト列を書き込む
    pub fn write_m2r_host_os(device_id: &str, payload: &[u8]) -> Result<(), String> {
        let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .map_err(|e| format!("BLE open failed: {e}"))?
            .get()
            .map_err(|e| format!("BLE open wait failed: {e}"))?;

        let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID).map_err(|_| {
            "M2R カスタムサービスが見つかりません。最新ファームウェアを書き込んで再ペアリングしてください。".to_string()
        })?;

        let ch = find_char_prefer_cached(&svc, M2R_HOST_OS_CHAR_GUID).map_err(|_| {
            "ホスト OS 切替に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。".to_string()
        })?;

        write_char_bytes(&ch, payload)
    }

    /// M2R 制御キャラクタリスティック (7d2e0003) へ 2 バイトコマンド [opcode, arg] を書き込む
    pub fn send_m2r_control(device_id: &str, payload: &[u8]) -> Result<(), String> {
        let dev = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .map_err(|e| format!("BLE open failed: {e}"))?
            .get()
            .map_err(|e| format!("BLE open wait failed: {e}"))?;

        let svc = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID).map_err(|_| {
            "M2R カスタムサービスが見つかりません。最新ファームウェアを書き込んで再ペアリングしてください。".to_string()
        })?;

        let ch = find_char_prefer_cached(&svc, M2R_CONTROL_CHAR_GUID).map_err(|_| {
            "M2R 制御キャラクタリスティックが見つかりません。最新ファームウェア（右）を書き込んでください。".to_string()
        })?;

        write_char_bytes(&ch, payload)
    }

    /// ペアリング済みの BLE デバイス一覧を取得する
    pub fn list_paired_ble_devices() -> Result<Vec<BleDeviceInfo>, String> {
        let selector = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)
            .map_err(|e| format!("BLE selector error: {e}"))?;
        let devices = DeviceInformation::FindAllAsyncAqsFilter(&selector)
            .map_err(|e| format!("FindAllAsync error: {e}"))?
            .get()
            .map_err(|e| format!("FindAllAsync wait error: {e}"))?;

        let mut list = Vec::new();
        for i in 0..devices.Size().unwrap_or(0) {
            if let Ok(info) = devices.GetAt(i) {
                let id = info.Id().map(|s| s.to_string()).unwrap_or_default();
                let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
                let connected = BluetoothLEDevice::FromIdAsync(&HSTRING::from(&id))
                    .ok()
                    .and_then(|op| op.get().ok())
                    .and_then(|dev| dev.ConnectionStatus().ok())
                    .map(|st| st == BluetoothConnectionStatus::Connected)
                    .unwrap_or(false);
                list.push(BleDeviceInfo {
                    id,
                    name,
                    connected,
                });
            }
        }
        Ok(list)
    }

    /// 名前フィルタに一致する BLE デバイスから左右すべての Battery Service を読み取る
    pub fn poll_keyboard_status(name_filter: &str) -> KeyboardStatus {
        let now = now_unix_sec();
        let filter_lower = name_filter.trim().to_lowercase();

        let selector = match BluetoothLEDevice::GetDeviceSelectorFromPairingState(true) {
            Ok(s) => s,
            Err(e) => {
                return KeyboardStatus {
                    updated_at: now,
                    last_error: Some(format!("BLE selector error: {e}")),
                    ..Default::default()
                };
            }
        };

        let devices = match DeviceInformation::FindAllAsyncAqsFilter(&selector)
            .and_then(|op| op.get())
        {
            Ok(d) => d,
            Err(e) => {
                return KeyboardStatus {
                    updated_at: now,
                    last_error: Some(format!("BLE enumeration error: {e}")),
                    ..Default::default()
                };
            }
        };

        // フィルタに一致するデバイスを探索（接続済み優先）
        let mut matched: Option<(String, String, bool)> = None;
        for i in 0..devices.Size().unwrap_or(0) {
            if let Ok(info) = devices.GetAt(i) {
                let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
                let id = info.Id().map(|s| s.to_string()).unwrap_or_default();
                if filter_lower.is_empty() || name.to_lowercase().contains(&filter_lower) {
                    let is_conn = BluetoothLEDevice::FromIdAsync(&HSTRING::from(&id))
                        .ok()
                        .and_then(|op| op.get().ok())
                        .and_then(|dev| dev.ConnectionStatus().ok())
                        .map(|st| st == BluetoothConnectionStatus::Connected)
                        .unwrap_or(false);
                    if matched.is_none() || is_conn {
                        matched = Some((id, name, is_conn));
                        if is_conn {
                            break;
                        }
                    }
                }
            }
        }

        let Some((dev_id, dev_name, _)) = matched else {
            return KeyboardStatus {
                found: false,
                connected: false,
                device_name: name_filter.to_string(),
                updated_at: now,
                last_error: Some(format!(
                    "Paired BLE device matching '{}' not found",
                    name_filter
                )),
                ..Default::default()
            };
        };

        let dev = match BluetoothLEDevice::FromIdAsync(&HSTRING::from(&dev_id))
            .and_then(|op| op.get())
        {
            Ok(d) => d,
            Err(e) => {
                return KeyboardStatus {
                    found: true,
                    device_name: dev_name,
                    device_id: dev_id,
                    updated_at: now,
                    last_error: Some(format!("Failed to open BLE device: {e}")),
                    ..Default::default()
                };
            }
        };

        let connected = dev
            .ConnectionStatus()
            .map(|st| st == BluetoothConnectionStatus::Connected)
            .unwrap_or(false);

        let addr_raw = dev.BluetoothAddress().unwrap_or(0);
        let bluetooth_address = format!(
            "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
            (addr_raw >> 40) & 0xFF,
            (addr_raw >> 32) & 0xFF,
            (addr_raw >> 24) & 0xFF,
            (addr_raw >> 16) & 0xFF,
            (addr_raw >> 8) & 0xFF,
            addr_raw & 0xFF
        );

        let mut status = KeyboardStatus {
            found: true,
            connected,
            device_name: dev_name,
            device_id: dev_id,
            bluetooth_address,
            updated_at: now,
            ..Default::default()
        };

        // ZMK Studio サービスの有無を確認
        if let Ok(op) = dev.GetGattServicesForUuidWithCacheModeAsync(
            ZMK_STUDIO_SERVICE_GUID,
            BluetoothCacheMode::Cached,
        ) {
            if let Ok(res) = op.get() {
                if let Ok(svcs) = res.Services() {
                    status.studio_available = svcs.Size().unwrap_or(0) > 0;
                }
            }
        }

        // M2R 出力モード・BT プロファイル状態 (7d2e0002) とエンコーダー制御 (7d2e0004) を確認
        if connected {
            if let Ok(svc) = find_service_prefer_cached(&dev, M2R_LAYER_SERVICE_GUID) {
                if let Ok(ch) = find_char_prefer_cached(&svc, M2R_STATUS_CHAR_GUID) {
                    if let Some(bytes) = read_char_bytes(&ch) {
                        if let Some(tb) = parse_transport_bt_full(&bytes) {
                            status.transport_bt = tb;
                        }
                    }
                }
                status.encoder_live_available =
                    find_char_prefer_cached(&svc, M2R_ENCODER_CHAR_GUID).is_ok();
                if let Ok(ch) = find_char_prefer_cached(&svc, M2R_HOST_OS_CHAR_GUID) {
                    if let Some(bytes) = read_char_bytes(&ch) {
                        if let Some(ho) = parse_host_os_state(&bytes) {
                            status.host_os = ho;
                        }
                    }
                }
            }
        }

        // 全 Battery Service (0x180F) を取得（Cached 優先で不要な再発見を回避、空なら Uncached）
        let bas_uuid = match GattServiceUuids::Battery() {
            Ok(u) => u,
            Err(e) => {
                status.last_error = Some(format!("BAS UUID error: {e}"));
                return status;
            }
        };

        let blvl_uuid = match GattCharacteristicUuids::BatteryLevel() {
            Ok(u) => u,
            Err(e) => {
                status.last_error = Some(format!("BatteryLevel UUID error: {e}"));
                return status;
            }
        };

        let svc_res = dev
            .GetGattServicesForUuidWithCacheModeAsync(bas_uuid, BluetoothCacheMode::Cached)
            .and_then(|op| op.get())
            .ok()
            .filter(|r| r.Services().map(|s| s.Size().unwrap_or(0) > 0).unwrap_or(false))
            .ok_or(())
            .or_else(|_| {
                dev.GetGattServicesForUuidWithCacheModeAsync(bas_uuid, BluetoothCacheMode::Uncached)
                    .and_then(|op| op.get())
                    .map_err(|_| ())
            });

        let Ok(svc_res) = svc_res else {
            if connected {
                status.last_error = Some("Failed to query GATT Battery Services".to_string());
            }
            return status;
        };

        if let Ok(services) = svc_res.Services() {
            let mut ch_idx = 0usize;
            for si in 0..services.Size().unwrap_or(0) {
                let Ok(svc) = services.GetAt(si) else {
                    continue;
                };
                let handle = svc.AttributeHandle().unwrap_or(0);
                let char_res = svc
                    .GetCharacteristicsForUuidWithCacheModeAsync(
                        blvl_uuid,
                        BluetoothCacheMode::Cached,
                    )
                    .and_then(|op| op.get());
                let Ok(char_res) = char_res else {
                    continue;
                };
                let Ok(chars) = char_res.Characteristics() else {
                    continue;
                };

                for ci in 0..chars.Size().unwrap_or(0) {
                    let Ok(ch) = chars.GetAt(ci) else {
                        continue;
                    };

                    // User Description (0x2901) があれば読む（ZMK の peripheral proxy 等）
                    let mut label = if ch_idx == 0 {
                        "Right (Central)".to_string()
                    } else {
                        format!("Left (Peripheral {})", ch_idx)
                    };
                    if let Ok(ud_uuid) = GattDescriptorUuids::CharacteristicUserDescription() {
                        if let Ok(dres) = ch
                            .GetDescriptorsForUuidWithCacheModeAsync(
                                ud_uuid,
                                BluetoothCacheMode::Cached,
                            )
                            .and_then(|op| op.get())
                        {
                            if let Ok(descs) = dres.Descriptors() {
                                if let Ok(desc) = descs.GetAt(0) {
                                    if let Ok(val) = desc
                                        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Cached)
                                        .and_then(|op| op.get())
                                    {
                                        if let Ok(buf) = val.Value() {
                                            if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                                let len =
                                                    reader.UnconsumedBufferLength().unwrap_or(0);
                                                if len > 0 {
                                                    let mut bytes = vec![0u8; len as usize];
                                                    if reader.ReadBytes(&mut bytes).is_ok() {
                                                        if let Ok(s) = String::from_utf8(bytes) {
                                                            let trimmed = s.trim();
                                                            if !trimmed.is_empty() {
                                                                label = trimmed.to_string();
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

                    // バッテリー残量を読む（Uncached 優先）
                    let read_res = ch
                        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
                        .and_then(|op| op.get())
                        .or_else(|_| {
                            ch.ReadValueWithCacheModeAsync(BluetoothCacheMode::Cached)
                                .and_then(|op| op.get())
                        });

                    if let Ok(val) = read_res {
                        if val.Status().ok() == Some(GattCommunicationStatus::Success) {
                            if let Ok(buf) = val.Value() {
                                if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                    if reader.UnconsumedBufferLength().unwrap_or(0) >= 1 {
                                        if let Ok(pct) = reader.ReadByte() {
                                            // ZMK の peripheral 未接続時は 0 が返ることがある
                                            status.channels.push(BatteryChannel {
                                                index: ch_idx,
                                                label,
                                                percent: pct.min(100),
                                                service_handle: handle,
                                            });
                                            ch_idx += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // M2R は右が Central (index 0)、左が Peripheral (index 1)
        if let Some(c0) = status.channels.first() {
            status.right_battery = Some(c0.percent);
        }
        if let Some(c1) = status.channels.get(1) {
            if c1.percent > 0 {
                status.left_battery = Some(c1.percent);
            }
        }

        status
    }
}

#[cfg(windows)]
pub use win_ble::LayerSubscription;

#[cfg(target_os = "macos")]
pub mod macos_ble {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    use tokio::sync::{mpsc, Notify};

    type LayerCbFn = extern "C" fn(u8);
    type BytesCbFn = extern "C" fn(*const u8, usize);

    extern "C" {
        fn m2r_ble_free_str(s: *mut c_char);
        fn m2r_ble_free_buf(buf: *mut u8);
        fn m2r_ble_set_callbacks(
            on_layer: Option<LayerCbFn>,
            on_status: Option<BytesCbFn>,
            on_studio: Option<BytesCbFn>,
        );
        fn m2r_ble_set_host_os_callback(on_host_os: Option<BytesCbFn>);
        fn m2r_ble_set_disconnect_callback(on_disconnect: Option<extern "C" fn(u64)>);
        fn m2r_ble_list_devices(err_out: *mut *mut c_char) -> *mut c_char;
        fn m2r_ble_poll_status(name_filter: *const c_char) -> *mut c_char;
        fn m2r_ble_subscribe_layer(
            device_id: *const c_char,
            out_initial_layer: *mut u8,
            out_has_status: *mut u8,
            out_has_encoder: *mut u8,
            out_status_buf: *mut *mut u8,
            out_status_len: *mut usize,
            err_out: *mut *mut c_char,
        ) -> i32;
        fn m2r_ble_layer_sub_active() -> i32;
        fn m2r_ble_unsubscribe_layer();
        fn m2r_ble_read_char(
            device_id: *const c_char,
            service_uuid: *const c_char,
            char_uuid: *const c_char,
            out_buf: *mut *mut u8,
            out_len: *mut usize,
            err_out: *mut *mut c_char,
        ) -> i32;
        fn m2r_ble_write_char(
            device_id: *const c_char,
            service_uuid: *const c_char,
            char_uuid: *const c_char,
            data: *const u8,
            len: usize,
            err_out: *mut *mut c_char,
        ) -> i32;
        fn m2r_ble_subscribe_studio(device_id: *const c_char, session: u64, err_out: *mut *mut c_char) -> i32;
        fn m2r_ble_write_studio(session: u64, data: *const u8, len: usize, err_out: *mut *mut c_char) -> i32;
        fn m2r_ble_unsubscribe_studio(session: u64);
    }

    type BoxLayerCb = Box<dyn Fn(u8) + Send + Sync + 'static>;
    type BoxStatusCb = Box<dyn Fn(Vec<u8>) + Send + Sync + 'static>;

    static LAYER_CB: OnceLock<Mutex<Option<BoxLayerCb>>> = OnceLock::new();
    static STATUS_CB: OnceLock<Mutex<Option<BoxStatusCb>>> = OnceLock::new();
    static HOST_OS_CB: OnceLock<Mutex<Option<BoxStatusCb>>> = OnceLock::new();
    /// 購読中の Studio セッションの番号と、応答の送り先
    static STUDIO_TX: Mutex<Option<(u64, mpsc::UnboundedSender<Vec<u8>>)>> = Mutex::new(None);
    static CALLBACKS_INIT: OnceLock<()> = OnceLock::new();
    static LINK_SEQ: AtomicU32 = AtomicU32::new(0);
    /// BLE が切断されたことを、復旧の処理 (lib.rs) へ知らせる
    pub static DISCONNECTED: Notify = Notify::const_new();

    fn layer_slot() -> &'static Mutex<Option<BoxLayerCb>> {
        LAYER_CB.get_or_init(|| Mutex::new(None))
    }

    fn status_slot() -> &'static Mutex<Option<BoxStatusCb>> {
        STATUS_CB.get_or_init(|| Mutex::new(None))
    }

    fn host_os_slot() -> &'static Mutex<Option<BoxStatusCb>> {
        HOST_OS_CB.get_or_init(|| Mutex::new(None))
    }

    /// session の送り先を破棄する。応答を待っている側は、すぐに切断エラーで終わる
    fn close_studio_tx(session: u64) {
        if let Ok(mut slot) = STUDIO_TX.lock() {
            if slot.as_ref().is_some_and(|(id, _)| *id == session) {
                *slot = None;
            }
        }
    }

    extern "C" fn on_layer_trampoline(layer_idx: u8) {
        if let Ok(guard) = layer_slot().lock() {
            if let Some(cb) = guard.as_ref() {
                cb(layer_idx);
            }
        }
    }

    extern "C" fn on_status_trampoline(data: *const u8, len: usize) {
        if data.is_null() || len == 0 {
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(data, len).to_vec() };
        if let Ok(guard) = status_slot().lock() {
            if let Some(cb) = guard.as_ref() {
                cb(bytes);
            }
        }
    }

    extern "C" fn on_host_os_trampoline(data: *const u8, len: usize) {
        if data.is_null() || len == 0 {
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(data, len).to_vec() };
        if let Ok(guard) = host_os_slot().lock() {
            if let Some(cb) = guard.as_ref() {
                cb(bytes);
            }
        }
    }

    extern "C" fn on_studio_trampoline(data: *const u8, len: usize) {
        if data.is_null() || len == 0 {
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(data, len).to_vec() };
        if let Ok(guard) = STUDIO_TX.lock() {
            if let Some((_, tx)) = guard.as_ref() {
                let _ = tx.send(bytes);
            }
        }
    }

    /// bleQueue 上で呼ばれるので、待つ処理や opLock を取る処理は行わない
    extern "C" fn on_disconnect_trampoline(studio_session: u64) {
        LINK_SEQ.fetch_add(1, Ordering::SeqCst);
        close_studio_tx(studio_session);
        DISCONNECTED.notify_one();
    }

    fn ensure_callbacks_registered() {
        CALLBACKS_INIT.get_or_init(|| unsafe {
            m2r_ble_set_callbacks(
                Some(on_layer_trampoline),
                Some(on_status_trampoline),
                Some(on_studio_trampoline),
            );
            m2r_ble_set_host_os_callback(Some(on_host_os_trampoline));
            m2r_ble_set_disconnect_callback(Some(on_disconnect_trampoline));
        });
    }

    unsafe fn take_c_string(ptr: *mut c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        m2r_ble_free_str(ptr);
        Some(s)
    }

    unsafe fn take_c_bytes(ptr: *mut u8, len: usize) -> Option<Vec<u8>> {
        if ptr.is_null() || len == 0 {
            if !ptr.is_null() {
                m2r_ble_free_buf(ptr);
            }
            return None;
        }
        let v = std::slice::from_raw_parts(ptr, len).to_vec();
        m2r_ble_free_buf(ptr);
        Some(v)
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawPollResult {
        found: bool,
        connected: bool,
        device_name: String,
        device_id: String,
        bluetooth_address: String,
        #[serde(default)]
        channels: Vec<BatteryChannel>,
        #[serde(default)]
        studio_available: bool,
        #[serde(default)]
        encoder_live_available: bool,
        #[serde(default)]
        status_bytes: Option<Vec<u8>>,
        #[serde(default)]
        host_os_bytes: Option<Vec<u8>>,
        #[serde(default)]
        last_error: Option<String>,
    }

    pub fn list_paired_ble_devices() -> Result<Vec<BleDeviceInfo>, String> {
        ensure_callbacks_registered();
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let json_ptr = unsafe { m2r_ble_list_devices(&mut err_ptr) };
        if let Some(err) = unsafe { take_c_string(err_ptr) } {
            if !json_ptr.is_null() {
                unsafe { m2r_ble_free_str(json_ptr) };
            }
            return Err(err);
        }
        let json = unsafe { take_c_string(json_ptr) }.unwrap_or_else(|| "[]".to_string());
        serde_json::from_str::<Vec<BleDeviceInfo>>(&json)
            .map_err(|e| format!("BLE device list parse error: {e}"))
    }

    pub fn poll_keyboard_status(name_filter: &str) -> KeyboardStatus {
        ensure_callbacks_registered();
        let now = now_unix_sec();
        // 確認の途中で切断されたときは、次の確認で伝える
        let link_seq = LINK_SEQ.load(Ordering::SeqCst);
        let c_filter = CString::new(name_filter).unwrap_or_else(|_| CString::new("").unwrap());
        let json_ptr = unsafe { m2r_ble_poll_status(c_filter.as_ptr()) };
        let Some(json) = (unsafe { take_c_string(json_ptr) }) else {
            return KeyboardStatus {
                updated_at: now,
                last_error: Some("CoreBluetooth poll returned empty response".into()),
                ..Default::default()
            };
        };

        let Ok(raw) = serde_json::from_str::<RawPollResult>(&json) else {
            return KeyboardStatus {
                updated_at: now,
                last_error: Some("CoreBluetooth poll JSON parse failed".into()),
                ..Default::default()
            };
        };

        let mut status = KeyboardStatus {
            found: raw.found,
            connected: raw.connected,
            device_name: raw.device_name,
            device_id: raw.device_id,
            bluetooth_address: raw.bluetooth_address,
            channels: raw.channels,
            studio_available: raw.studio_available,
            encoder_live_available: raw.encoder_live_available,
            link_seq,
            updated_at: now,
            last_error: raw.last_error,
            ..Default::default()
        };

        if let Some(bytes) = raw.status_bytes {
            if let Some(tb) = parse_transport_bt_full(&bytes) {
                status.transport_bt = tb;
            }
        }
        if let Some(bytes) = raw.host_os_bytes {
            if let Some(ho) = parse_host_os_state(&bytes) {
                status.host_os = ho;
            }
        }

        if let Some(c0) = status.channels.first() {
            status.right_battery = Some(c0.percent);
        }
        if let Some(c1) = status.channels.get(1) {
            if c1.percent > 0 {
                status.left_battery = Some(c1.percent);
            }
        }

        status
    }

    pub fn read_char_raw(
        device_id: &str,
        service_uuid: &str,
        char_uuid: &str,
    ) -> Result<Vec<u8>, String> {
        ensure_callbacks_registered();
        let c_dev = CString::new(device_id).map_err(|e| e.to_string())?;
        let c_svc = CString::new(service_uuid).map_err(|e| e.to_string())?;
        let c_ch = CString::new(char_uuid).map_err(|e| e.to_string())?;
        let mut buf_ptr: *mut u8 = std::ptr::null_mut();
        let mut buf_len: usize = 0;
        let mut err_ptr: *mut c_char = std::ptr::null_mut();

        let rc = unsafe {
            m2r_ble_read_char(
                c_dev.as_ptr(),
                c_svc.as_ptr(),
                c_ch.as_ptr(),
                &mut buf_ptr,
                &mut buf_len,
                &mut err_ptr,
            )
        };
        let err = unsafe { take_c_string(err_ptr) };
        let data = unsafe { take_c_bytes(buf_ptr, buf_len) };

        if rc != 0 {
            return Err(err.unwrap_or_else(|| "GATT 読み取りに失敗しました。".into()));
        }
        data.ok_or_else(|| "GATT 読み取りデータが空でした。".into())
    }

    pub fn write_char_raw(
        device_id: &str,
        service_uuid: &str,
        char_uuid: &str,
        payload: &[u8],
    ) -> Result<(), String> {
        ensure_callbacks_registered();
        let c_dev = CString::new(device_id).map_err(|e| e.to_string())?;
        let c_svc = CString::new(service_uuid).map_err(|e| e.to_string())?;
        let c_ch = CString::new(char_uuid).map_err(|e| e.to_string())?;
        let mut err_ptr: *mut c_char = std::ptr::null_mut();

        let rc = unsafe {
            m2r_ble_write_char(
                c_dev.as_ptr(),
                c_svc.as_ptr(),
                c_ch.as_ptr(),
                payload.as_ptr(),
                payload.len(),
                &mut err_ptr,
            )
        };
        let err = unsafe { take_c_string(err_ptr) };
        if rc != 0 {
            return Err(err.unwrap_or_else(|| "GATT 書き込みに失敗しました。".into()));
        }
        Ok(())
    }

    pub fn send_m2r_control(device_id: &str, payload: &[u8]) -> Result<(), String> {
        write_char_raw(
            device_id,
            M2R_LAYER_SERVICE_UUID_STR,
            M2R_CONTROL_CHAR_UUID_STR,
            payload,
        )
    }

    pub fn read_m2r_encoder(device_id: &str) -> Result<EncoderLiveState, String> {
        let bytes = read_char_raw(
            device_id,
            M2R_LAYER_SERVICE_UUID_STR,
            M2R_ENCODER_CHAR_UUID_STR,
        )?;
        parse_encoder_live_state(&bytes)
            .ok_or_else(|| "エンコーダー設定データの形式が不正です。".to_string())
    }

    pub fn write_m2r_encoder(device_id: &str, payload: &[u8]) -> Result<(), String> {
        write_char_raw(
            device_id,
            M2R_LAYER_SERVICE_UUID_STR,
            M2R_ENCODER_CHAR_UUID_STR,
            payload,
        )
    }

    pub fn read_m2r_host_os(device_id: &str) -> Result<HostOsState, String> {
        let bytes = read_char_raw(
            device_id,
            M2R_LAYER_SERVICE_UUID_STR,
            M2R_HOST_OS_CHAR_UUID_STR,
        )?;
        parse_host_os_state(&bytes)
            .ok_or_else(|| "ホスト OS 設定データの形式が不正です。".to_string())
    }

    pub fn write_m2r_host_os(device_id: &str, payload: &[u8]) -> Result<(), String> {
        write_char_raw(
            device_id,
            M2R_LAYER_SERVICE_UUID_STR,
            M2R_HOST_OS_CHAR_UUID_STR,
            payload,
        )
    }

    /// 購読を始め、そのセッションの番号を返す。切断されるとこの番号は無効になり、再接続しても戻らない
    pub fn subscribe_studio(
        device_id: &str,
        tx: mpsc::UnboundedSender<Vec<u8>>,
    ) -> Result<u64, String> {
        static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
        ensure_callbacks_registered();
        let c_dev = CString::new(device_id).map_err(|e| e.to_string())?;
        let session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        *STUDIO_TX.lock().unwrap() = Some((session, tx));
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let rc = unsafe { m2r_ble_subscribe_studio(c_dev.as_ptr(), session, &mut err_ptr) };
        let err = unsafe { take_c_string(err_ptr) };
        if rc != 0 {
            close_studio_tx(session);
            return Err(err.unwrap_or_else(|| "ZMK Studio Indicate 購読に失敗しました。".into()));
        }
        Ok(session)
    }

    pub fn write_studio(session: u64, payload: &[u8]) -> Result<(), String> {
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let rc = unsafe { m2r_ble_write_studio(session, payload.as_ptr(), payload.len(), &mut err_ptr) };
        let err = unsafe { take_c_string(err_ptr) };
        if rc != 0 {
            return Err(err.unwrap_or_else(|| "GATT 書き込みに失敗しました。".into()));
        }
        Ok(())
    }

    pub fn unsubscribe_studio(session: u64) {
        close_studio_tx(session);
        unsafe { m2r_ble_unsubscribe_studio(session) };
    }

    pub struct LayerSubscription {
        pub device_id: String,
        has_status_ch: bool,
        has_encoder_ch: bool,
        has_host_os_ch: bool,
    }

    impl Drop for LayerSubscription {
        fn drop(&mut self) {
            *layer_slot().lock().unwrap() = None;
            *status_slot().lock().unwrap() = None;
            *host_os_slot().lock().unwrap() = None;
            unsafe { m2r_ble_unsubscribe_layer() };
        }
    }

    impl LayerSubscription {
        /// 切断で購読が失われたあとは false を返し、次の確認で購読し直させる
        pub fn has_status(&self) -> bool {
            self.has_status_ch && unsafe { m2r_ble_layer_sub_active() } != 0
        }

        pub fn has_encoder(&self) -> bool {
            self.has_encoder_ch
        }

        pub fn has_host_os(&self) -> bool {
            self.has_host_os_ch
        }

        pub fn read_transport_bt(&self) -> Option<TransportBtState> {
            let bytes = read_char_raw(
                &self.device_id,
                M2R_LAYER_SERVICE_UUID_STR,
                M2R_STATUS_CHAR_UUID_STR,
            )
            .ok()?;
            parse_transport_bt_full(&bytes)
        }

        pub fn read_host_os(&self) -> Option<HostOsState> {
            read_m2r_host_os(&self.device_id).ok()
        }

        pub fn write_host_os_cmd(&self, payload: &[u8]) -> Result<(), String> {
            write_m2r_host_os(&self.device_id, payload)
        }

        pub fn send_control(&self, payload: &[u8]) -> Result<(), String> {
            send_m2r_control(&self.device_id, payload)
        }

        pub fn read_encoder_live(&self) -> Result<EncoderLiveState, String> {
            read_m2r_encoder(&self.device_id)
        }

        pub fn write_encoder_cmd(&self, payload: &[u8]) -> Result<(), String> {
            write_m2r_encoder(&self.device_id, payload)
        }

        pub fn subscribe<F, G, H>(
            device_id: &str,
            on_layer: F,
            on_status: G,
            on_host_os: H,
        ) -> Result<(Self, u8, Option<TransportBtState>, Option<HostOsState>), String>
        where
            F: Fn(u8) + Send + Sync + 'static,
            G: Fn(Vec<u8>) + Send + Sync + 'static,
            H: Fn(Vec<u8>) + Send + Sync + 'static,
        {
            ensure_callbacks_registered();
            *layer_slot().lock().unwrap() = Some(Box::new(on_layer));
            *status_slot().lock().unwrap() = Some(Box::new(on_status));
            *host_os_slot().lock().unwrap() = Some(Box::new(on_host_os));

            let c_dev = CString::new(device_id).map_err(|e| e.to_string())?;
            let mut initial_layer: u8 = 0;
            let mut has_status: u8 = 0;
            let mut has_encoder: u8 = 0;
            let mut status_buf: *mut u8 = std::ptr::null_mut();
            let mut status_len: usize = 0;
            let mut err_ptr: *mut c_char = std::ptr::null_mut();

            let rc = unsafe {
                m2r_ble_subscribe_layer(
                    c_dev.as_ptr(),
                    &mut initial_layer,
                    &mut has_status,
                    &mut has_encoder,
                    &mut status_buf,
                    &mut status_len,
                    &mut err_ptr,
                )
            };
            let err = unsafe { take_c_string(err_ptr) };
            let status_bytes = unsafe { take_c_bytes(status_buf, status_len) };

            if rc != 0 {
                *layer_slot().lock().unwrap() = None;
                *status_slot().lock().unwrap() = None;
                *host_os_slot().lock().unwrap() = None;
                return Err(err.unwrap_or_else(|| "Layer Notify 購読に失敗しました。".into()));
            }

            let initial_transport_bt = status_bytes.and_then(|b| parse_transport_bt_full(&b));
            let initial_host_os = read_m2r_host_os(device_id).ok();
            let has_host_os_ch = initial_host_os.is_some();
            Ok((
                Self {
                    device_id: device_id.to_string(),
                    has_status_ch: has_status != 0,
                    has_encoder_ch: has_encoder != 0,
                    has_host_os_ch,
                },
                initial_layer,
                initial_transport_bt,
                initial_host_os,
            ))
        }
    }

    #[test]
    fn disconnect_closes_only_that_studio_session() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        *STUDIO_TX.lock().unwrap() = Some((7, tx));
        // 古いセッションの切断や破棄では、新しいセッションの送り先を消さない
        on_disconnect_trampoline(6);
        close_studio_tx(6);
        on_studio_trampoline([1u8].as_ptr(), 1);
        assert_eq!(rx.try_recv(), Ok(vec![1]));
        let before = LINK_SEQ.load(Ordering::SeqCst);
        on_disconnect_trampoline(7);
        assert_eq!(rx.try_recv(), Err(mpsc::error::TryRecvError::Disconnected));
        assert_eq!(LINK_SEQ.load(Ordering::SeqCst), before + 1);
    }
}

#[cfg(target_os = "macos")]
pub use macos_ble::LayerSubscription;

pub fn list_paired_ble_devices() -> Result<Vec<BleDeviceInfo>, String> {
    #[cfg(windows)]
    {
        win_ble::list_paired_ble_devices()
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::list_paired_ble_devices()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(Vec::new())
    }
}

pub fn poll_keyboard_status(name_filter: &str) -> KeyboardStatus {
    #[cfg(windows)]
    {
        win_ble::poll_keyboard_status(name_filter)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::poll_keyboard_status(name_filter)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = name_filter;
        KeyboardStatus::default()
    }
}

pub fn send_m2r_control(device_id: &str, payload: &[u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_ble::send_m2r_control(device_id, payload)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::send_m2r_control(device_id, payload)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (device_id, payload);
        Err("Unsupported platform".into())
    }
}

pub fn read_m2r_encoder(device_id: &str) -> Result<EncoderLiveState, String> {
    #[cfg(windows)]
    {
        win_ble::read_m2r_encoder(device_id)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::read_m2r_encoder(device_id)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = device_id;
        Err("Unsupported platform".into())
    }
}

pub fn write_m2r_encoder(device_id: &str, payload: &[u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_ble::write_m2r_encoder(device_id, payload)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::write_m2r_encoder(device_id, payload)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (device_id, payload);
        Err("Unsupported platform".into())
    }
}

pub fn read_m2r_host_os(device_id: &str) -> Result<HostOsState, String> {
    #[cfg(windows)]
    {
        win_ble::read_m2r_host_os(device_id)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::read_m2r_host_os(device_id)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = device_id;
        Err("Unsupported platform".into())
    }
}

pub fn write_m2r_host_os(device_id: &str, payload: &[u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_ble::write_m2r_host_os(device_id, payload)
    }
    #[cfg(target_os = "macos")]
    {
        macos_ble::write_m2r_host_os(device_id, payload)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (device_id, payload);
        Err("Unsupported platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_requires_a_complete_permutation() {
        let keys = "ZYXWVUTSRQPONMLKJIHGFEDCBA";
        let mut data = vec![0x48, 16, 20, 0, 0xd2, 0];
        data.resize(196, 0);
        assert_eq!(parse_double_click(&data), None);
        let packet = encode_double_click(true, keys).unwrap();
        assert_eq!(&packet[..2], &[13, 1]);
        data.push(0x4c);
        data.extend_from_slice(&packet[1..]);
        assert_eq!(parse_double_click(&data), Some((true, keys.into())));
        assert!(parse_diagnostics(&data).is_some());
        assert!(parse_double_click(&data[..223]).is_none());
        data[223] = b'B';
        assert!(parse_double_click(&data).is_none());
        assert!(encode_double_click(false, "ABCDEFGHIJKLMNOPQRSTUVWXYA").is_err());
        assert!(encode_double_click(true, "ABC").is_err());
    }

    #[test]
    fn persistent_counts_survive_the_16_bit_boundary() {
        let mut data = vec![0x48, 16, 20, 0, 0xd2, 0];
        data.resize(196, 0);
        data[192..].copy_from_slice(&1234567u32.to_le_bytes());
        assert!(parse_diagnostics(&data[..195]).is_none());
        let diag = parse_diagnostics(&data).unwrap();
        assert!(diag.persistent && !diag.active);
        assert_eq!(diag.presses.len(), 43);
        assert_eq!(diag.presses[42], 1234567);
    }

    #[test]
    fn diagnostics_require_a_complete_extension() {
        let mut data = vec![0x48, 16, 20, 0, 0xd1, 1];
        data.resize(110, 0);
        data[6..10].copy_from_slice(&70000u32.to_le_bytes());
        data[23] = 4;
        data[108..].copy_from_slice(&321u16.to_le_bytes());
        for n in 0..110 { assert!(parse_diagnostics(&data[..n]).is_none()); }
        let diag = parse_diagnostics(&data).unwrap();
        assert!(!diag.persistent && diag.active && diag.held[42] && !diag.held[41]);
        assert_eq!((diag.sent, diag.presses[42]), (70000, 321));
        let mut tb = vec![M2R_TB_READ_ID; M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE];
        tb.extend(data);
        assert_eq!(parse_diagnostics(&tb), Some(diag));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a connected M2R with library firmware and Console closed"]
    fn read_library_while_subscribed() {
        let status = poll_keyboard_status("M2R");
        assert!(status.connected);
        let id = &status.device_id;
        let (sub, ..) = LayerSubscription::subscribe(id, |_| {}, |_| {}, |_| {}).unwrap();
        let bytes = library_io(id, None, Some(&sub)).unwrap();
        assert_eq!(bytes.first(), Some(&1));
        assert!((10..=512).contains(&bytes.len()));
    }

    #[test]
    fn parse_full_status_decodes_transport_and_profiles() {
        let mut raw = vec![1, 1, 1, 0, 2];
        // slot 0: paired+connected+active, addr_type=1, LE bytes [0xA2,0x5F,0x61,0xBB,0x93,0xD2]
        raw.extend_from_slice(&[0x07, 1, 0xA2, 0x5F, 0x61, 0xBB, 0x93, 0xD2]);
        // slot 1: empty
        raw.extend_from_slice(&[0x00, 0, 0, 0, 0, 0, 0, 0]);

        let st = parse_transport_bt_full(&raw).expect("valid payload");
        assert!(st.available);
        assert_eq!(st.selected_transport, "usb");
        assert_eq!(st.preferred_transport, "usb");
        assert_eq!(st.active_profile, 0);
        assert_eq!(st.profiles.len(), 2);
        assert!(st.profiles[0].paired && st.profiles[0].connected && st.profiles[0].active);
        assert_eq!(st.profiles[0].address, "D2:93:BB:61:5F:A2");
        assert!(!st.profiles[1].paired && st.profiles[1].address.is_empty());
    }

    #[test]
    fn notify_updates_transport_and_flags_preserving_addresses() {
        let mut raw = vec![1, 1, 1, 0, 2];
        raw.extend_from_slice(&[0x07, 1, 1, 2, 3, 4, 5, 6]);
        raw.extend_from_slice(&[0x01, 0, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
        let mut st = parse_transport_bt_full(&raw).unwrap();

        // BLE に切替・slot 1 を削除した Notify
        let (ok, need_read) = apply_transport_bt_notify(&mut st, &[1, 2, 2, 0, 2, 0x07, 0x00]);
        assert!(ok);
        assert!(!need_read);
        assert_eq!(st.selected_transport, "ble");
        assert_eq!(st.profiles[0].address, "06:05:04:03:02:01");
        assert!(!st.profiles[1].paired);
        assert!(st.profiles[1].address.is_empty());

        // slot 1 に新規ペアリングされた Notify はアドレス補完のためフル Read を要求
        let (ok2, need_read2) = apply_transport_bt_notify(&mut st, &[1, 2, 2, 1, 2, 0x03, 0x07]);
        assert!(ok2);
        assert!(need_read2);
    }

    #[test]
    fn hold_timing_extension_and_limits() {
        let mut extra = vec![0; M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE];
        extra[0] = M2R_TB_READ_ID;
        assert!(parse_hold_timing(&extra).is_none());
        extra.extend([0x48, 16, 20, 3]);
        assert_eq!(parse_hold_timing(&extra), Some(HoldTiming {
            mod_ms: 160, layer_ms: 200, prefer_hold: true, dirty: true,
        }));
        assert!(parse_hold_timing(&[0x48, 7, 35, 1]).is_none());
        assert_eq!(hold_packet(80, 350, true, false).unwrap(), [11, 8, 35, 1]);
        assert_eq!(hold_packet(160, 200, false, true).unwrap(), [11, 16, 20, 2]);
        for ms in [0, 79, 125, 360, u16::MAX] { assert!(hold_packet(100, ms, false, false).is_err()); }
    }

    #[test]
    fn encoder_live_payload_parse_and_encode_roundtrip() {
        let mut raw = vec![1, 2]; // version=1, layers=2
        raw.extend_from_slice(&120u16.to_le_bytes());
        raw.extend_from_slice(&350u16.to_le_bytes());
        raw.extend_from_slice(&[0x01, 0x00]); // dirty=true
        // Layer 0: mode=3 (win_switcher), invert=false
        raw.extend_from_slice(&[3, 0]);
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        // Layer 1: mode=13 (custom_kp), invert=true, cw=0x0107002b, ccw=0x0307002b
        raw.extend_from_slice(&[13, 1]);
        raw.extend_from_slice(&0x0107_002bu32.to_le_bytes());
        raw.extend_from_slice(&0x0307_002bu32.to_le_bytes());

        let parsed = parse_encoder_live_state(&raw).expect("valid encoder payload");
        assert!(parsed.available);
        assert!(parsed.dirty);
        assert_eq!(parsed.scroll_normal, 120);
        assert_eq!(parsed.scroll_fast, 350);
        assert_eq!(parsed.automouse, None);
        raw[7] = 0x85;
        assert_eq!(parse_encoder_live_state(&raw).unwrap().automouse, Some((5, false)));
        raw[7] = 0xc5;
        assert_eq!(parse_encoder_live_state(&raw).unwrap().automouse, Some((5, true)));
        assert_eq!(parsed.layers.len(), 2);
        assert_eq!(parsed.layers[0].mode, 3);
        assert!(!parsed.layers[0].invert);
        assert_eq!(parsed.layers[1].mode, 13);
        assert!(parsed.layers[1].invert);
        assert_eq!(parsed.layers[1].cw_keycode, 0x0107_002b);
        assert_eq!(parsed.layers[1].ccw_keycode, 0x0307_002b);

        let pkt_layer = encode_encoder_set_layer(1, 13, true, 0x0107_002b, 0x0307_002b);
        assert_eq!(pkt_layer[0], M2R_ENC_CMD_SET_LAYER);
        assert_eq!(pkt_layer[1], 1);
        assert_eq!(pkt_layer[2], 13);
        assert_eq!(pkt_layer[3], 1);
        assert_eq!(
            u32::from_le_bytes([pkt_layer[4], pkt_layer[5], pkt_layer[6], pkt_layer[7]]),
            0x0107_002b
        );

        let pkt_spd = encode_encoder_set_speeds(150, 420);
        assert_eq!(pkt_spd[0], M2R_ENC_CMD_SET_SPEEDS);
        assert_eq!(u16::from_le_bytes([pkt_spd[1], pkt_spd[2]]), 150);
        assert_eq!(u16::from_le_bytes([pkt_spd[3], pkt_spd[4]]), 420);
    }

    #[test]
    fn trackball_live_payload_parse_and_encode() {
        // エンコーダー設定 (2 レイヤー) の直後に 12 bytes
        let mut raw = vec![1, 2];
        raw.extend_from_slice(&100u16.to_le_bytes());
        raw.extend_from_slice(&300u16.to_le_bytes());
        raw.extend_from_slice(&[0x00, 0x00]);
        raw.extend_from_slice(&[0u8; 20]);
        // 追加バイトなし (旧ファームウェア) は None
        let old = parse_encoder_live_state(&raw).expect("old payload");
        assert_eq!(old.trackball, None);

        // [0]=識別 [1]=flags(未保存|上書き) [2..3]=センサー 1200 [4..5]=800 [6..7]=1100 [8]=1 [9]=12
        let mut with = raw.clone();
        with.extend_from_slice(&[0xB1, 0x03]);
        with.extend_from_slice(&1200u16.to_le_bytes());
        with.extend_from_slice(&800u16.to_le_bytes());
        with.extend_from_slice(&1100u16.to_le_bytes());
        with.extend_from_slice(&[1, 12, 0, 0]);
        let parsed = parse_encoder_live_state(&with).expect("new payload");
        assert_eq!(parsed.scroll_normal, 100);
        assert_eq!(parsed.layers.len(), 2);
        assert_eq!(
            parsed.trackball,
            Some(TrackballLiveState {
                sensor_cpi: 1200,
                cpi_x: 800,
                cpi_y: 1100,
                scroll_mul: 1,
                scroll_div: 12,
                dirty: true,
                overridden: true,
                precision: None,
            })
        );

        // フラグ 0 は未保存でも上書きでもない
        with[8 + 2 * 10 + 1] = 0x00;
        let flags0 = parse_encoder_live_state(&with).unwrap().trackball.unwrap();
        assert!(!flags0.dirty && !flags0.overridden);
        // 識別が違う・12 バイトに満たないときは None
        with[8 + 2 * 10] = 0xB2;
        assert_eq!(parse_encoder_live_state(&with).unwrap().trackball, None);
        with[8 + 2 * 10] = 0xB1;
        with.truncate(with.len() - 1);
        assert_eq!(parse_encoder_live_state(&with).unwrap().trackball, None);

        assert_eq!(
            encode_trackball_set(800, 1100, 1, 12),
            [M2R_TB_CMD_SET, 0x20, 0x03, 0x4c, 0x04, 1, 12]
        );
        assert_eq!(M2R_TB_CMD_SAVE, 0x07);
        assert_eq!(M2R_TB_CMD_RESET, 0x08);
        assert!(validate_trackball_values(200, 3200, 1, 64).is_ok());
        assert!(validate_trackball_values(199, 1000, 1, 12).is_err());
        assert!(validate_trackball_values(1000, 3201, 1, 12).is_err());
        assert!(validate_trackball_values(1000, 1000, 0, 12).is_err());
        assert!(validate_trackball_values(1000, 1000, 17, 12).is_err());
        assert!(validate_trackball_values(1000, 1000, 1, 65).is_err());
    }

    #[test]
    fn trackball_precision_block_parse() {
        // エンコーダー設定 (1 レイヤー) + 0xB1 ブロック (12 bytes)
        let mut raw = vec![1, 1];
        raw.extend_from_slice(&100u16.to_le_bytes());
        raw.extend_from_slice(&300u16.to_le_bytes());
        raw.extend_from_slice(&[0x00, 0x00]);
        raw.extend_from_slice(&[0u8; 10]);
        raw.extend_from_slice(&[0xB1, 0x00]);
        raw.extend_from_slice(&1200u16.to_le_bytes());
        raw.extend_from_slice(&800u16.to_le_bytes());
        raw.extend_from_slice(&800u16.to_le_bytes());
        raw.extend_from_slice(&[1, 12, 0, 0]);

        // 0xB2 ブロックなし (旧ファームウェア): 感度は読めて、精密モードは None
        let old = parse_encoder_live_state(&raw).unwrap().trackball.unwrap();
        assert_eq!(old.cpi_x, 800);
        assert_eq!(old.precision, None);

        // [0]=0xB2 [1]=percent 40 [2..5]=マスク (レイヤー 2 と 5) [6]=動き出しの速さ 2 [7]=0
        let mut with = raw.clone();
        with.extend_from_slice(&[0xB2, 40]);
        with.extend_from_slice(&0x24u32.to_le_bytes());
        with.extend_from_slice(&[2, 0]);
        let tb = parse_encoder_live_state(&with).unwrap().trackball.unwrap();
        assert_eq!(
            tb.precision,
            Some(TrackballPrecision {
                percent: 40,
                layer_mask: 0x24,
                idle_code: 2
            })
        );
        // 0xB1 ブロックの値は 0xB2 ブロックの有無に影響されない
        assert_eq!((tb.cpi_x, tb.scroll_div), (800, 12));

        // 上位ビット (レイヤー id 31) も欠けずに読める
        let top = with.len() - 6;
        with[top..top + 4].copy_from_slice(&0x8000_0004u32.to_le_bytes());
        assert_eq!(
            parse_encoder_live_state(&with).unwrap().trackball.unwrap().precision.unwrap().layer_mask,
            0x8000_0004
        );

        // 途中で切れている (7 bytes) は None。感度は読める
        let truncated = &with[..with.len() - 1];
        let tb = parse_encoder_live_state(truncated).unwrap().trackball.unwrap();
        assert_eq!(tb.precision, None);
        assert_eq!(tb.cpi_x, 800);

        // 識別違い・倍率の範囲外・動き出しの速さの範囲外は None
        let at = with.len() - M2R_TB_PREC_READ_SIZE;
        let mut bad_id = with.clone();
        bad_id[at] = 0xB1;
        assert_eq!(parse_encoder_live_state(&bad_id).unwrap().trackball.unwrap().precision, None);
        for percent in [9u8, 101] {
            let mut bad = with.clone();
            bad[at + 1] = percent;
            assert_eq!(parse_encoder_live_state(&bad).unwrap().trackball.unwrap().precision, None);
        }
        let mut bad_idle = with.clone();
        bad_idle[at + 6] = 4;
        assert_eq!(parse_encoder_live_state(&bad_idle).unwrap().trackball.unwrap().precision, None);
    }

    #[test]
    fn trackball_precision_encode_and_validate() {
        assert_eq!(
            encode_trackball_precision(50, 0x0000_0024),
            [M2R_TB_CMD_SET_PRECISION, 50, 0x24, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            encode_trackball_precision(100, 0x8000_0000),
            [0x09, 100, 0x00, 0x00, 0x00, 0x80]
        );
        assert_eq!(M2R_TB_CMD_SET_PRECISION, 0x09);

        // 倍率の境界: 9 は不可、10 と 100 は可、101 は不可
        assert!(validate_trackball_precision(9, 0).is_err());
        assert!(validate_trackball_precision(10, 0).is_ok());
        assert!(validate_trackball_precision(100, 0).is_ok());
        assert!(validate_trackball_precision(101, 0).is_err());
        // マスクの bit0 (レイヤー 0) は不可。bit1 以上は可
        assert!(validate_trackball_precision(50, 0b1).is_err());
        assert!(validate_trackball_precision(50, 0b11).is_err());
        assert!(validate_trackball_precision(50, 0b10).is_ok());
        assert!(validate_trackball_precision(50, 0).is_ok());
        assert!(validate_trackball_precision(50, 0xFFFF_FFFE).is_ok());
    }

    #[test]
    fn trackball_idle_encode_and_validate() {
        assert_eq!(encode_trackball_idle(0), [0x0A, 0]);
        assert_eq!(encode_trackball_idle(3), [M2R_TB_CMD_SET_IDLE, 3]);
        assert_eq!(M2R_TB_CMD_SET_IDLE, 0x0A);
        for code in 0..=3 {
            assert!(validate_trackball_idle(code).is_ok());
        }
        assert!(validate_trackball_idle(4).is_err());
        assert!(validate_trackball_idle(255).is_err());
    }

    #[test]
    fn host_os_payload_parse_and_encode_roundtrip() {
        // version=1, active=macos(1), flags=mac_invert_scroll(1), usb=windows(1), count=5
        let raw = vec![1, 1, 0x01, 1, 5, 1, 2, 0, 0, 0];
        let parsed = parse_host_os_state(&raw).expect("valid host os payload");
        assert!(parsed.available);
        assert_eq!(parsed.active_os, "macos");
        assert!(parsed.mac_invert_scroll);
        assert_eq!(parsed.usb_os, "windows");
        assert_eq!(
            parsed.bt_os,
            vec!["windows", "macos", "auto", "auto", "auto"]
        );

        assert_eq!(parsed.dongle, None, "ドングル用の項目がない従来の形式");

        let raw = vec![1, 1, 0, 1, 5, 1, 2, 0, 0, 0, 1, 0, 2, 1, 2];
        let parsed = parse_host_os_state(&raw).expect("valid host os payload");
        assert_eq!(parsed.bt_os.len(), 5);
        assert_eq!(
            parsed.dongle,
            Some(DongleHostOs {
                active: true,
                manual: "auto".into(),
                notified: "macos".into(),
                guess: "windows".into(),
                last: "macos".into(),
                slots: None,
            })
        );
        assert_eq!(parse_host_os_state(&raw[..14]).unwrap().dongle, None);
        // v0.20.0 以降: 1 番と 3 番に登録済みで、3 番を使用中
        let mut raw = raw;
        raw.extend([0b101, 2, 0x34, 0x12, 1, 0, 2, 0, 3, 0, 4, 0]);
        let slots = parse_host_os_state(&raw).unwrap().dongle.unwrap().slots.unwrap();
        assert!(slots.active);
        assert_eq!(slots.registered, [true, false, true, false, false]);
        assert_eq!((slots.current, slots.ids), (2, vec![0x1234, 1, 2, 3, 4]));
        assert_eq!(parse_host_os_state(&raw[..20]).unwrap().dongle.unwrap().slots, None);
        assert_eq!(encode_host_os_set_dongle(M2R_HOST_OS_SLOT_AUTO), [5, 0]);
        assert_eq!(encode_host_os_notify_dongle(M2R_HOST_OS_SLOT_WINDOWS), [6, 1]);

        assert_eq!(
            encode_host_os_set_bt_slot(1, M2R_HOST_OS_SLOT_MACOS),
            [M2R_HOST_OS_CMD_SET_BT_SLOT, 1, 2]
        );
        assert_eq!(
            encode_host_os_set_usb(M2R_HOST_OS_SLOT_WINDOWS),
            [M2R_HOST_OS_CMD_SET_USB, 1]
        );
        assert_eq!(
            encode_host_os_set_flags(true),
            [M2R_HOST_OS_CMD_SET_FLAGS, M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL]
        );
        assert_eq!(
            encode_host_os_set_flags(false),
            [M2R_HOST_OS_CMD_SET_FLAGS, 0]
        );
    }
}
