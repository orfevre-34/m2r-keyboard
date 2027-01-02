//! 2.4GHz USB ドングルの状態 (接続モードと左右の電池残量) を HID の feature report で読む。
//! 形式は firmware/zmk-config/m2r-rf/dongle/src/main.c の `fill_status` と合わせる。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DongleState {
    /// どのドングルか (USB のシリアル番号から作る)。画面には渡さない
    #[serde(skip)]
    pub id: u64,
    /// 左右それぞれが、いまドングルとつながっているか
    pub left: bool,
    pub right: bool,
    /// キーボードと組になっているか (鍵を持っているか)
    pub paired: bool,
    pub left_battery: Option<u8>,
    pub right_battery: Option<u8>,
    pub layer: Option<u8>,
    pub studio: bool,
    pub game: bool,
    #[serde(default)]
    pub alternate_layout: bool,
    #[serde(default)]
    pub switching_to_ble: bool,
    /// (USB へ出力中か, USB を優先しているか)。右手が v0.17.0 以前なら `None`
    #[serde(default)]
    pub output: Option<(bool, bool)>,
}

#[cfg(any(windows, target_os = "macos", test))]
const REPORT_ID: u8 = 5;
#[cfg(any(windows, target_os = "macos", test))]
const REPORT_LEN: usize = 8;

/// `[レポート ID, 版数, フラグ, 左の残量, 右の残量, 予約 4]`
#[cfg(any(windows, target_os = "macos", test))]
fn parse(b: &[u8]) -> Option<DongleState> {
    if b.len() < 1 + REPORT_LEN || b[0] != REPORT_ID || b[1] != 1 {
        return None;
    }
    let flag = |n: u8| b[2] & (1 << n) != 0;
    let battery = |n: u8, v: u8| (flag(n) && v <= 100).then_some(v);
    Some(DongleState {
        id: 0,
        left: flag(0),
        right: flag(1),
        paired: flag(2),
        left_battery: battery(4, b[3]),
        right_battery: battery(5, b[4]),
        layer: (flag(1) && b[5] == 1).then_some(b[6]),
        game: flag(1) && b[5] == 1 && b[7] == 1,
        alternate_layout: flag(1) && b[5] == 1 && b[7] == 2,
        studio: flag(1) && b[5] == 1 && b[8] & 1 != 0,
        switching_to_ble: flag(1) && b[5] == 1 && b[8] >> 6 == 2,
        output: (flag(1) && b[5] == 1).then(|| parse_output(b[8])).flatten(),
    })
}

/// 右手の `m2r_output_flags`。ドングルと USB で共通
pub fn parse_output(b: u8) -> Option<(bool, bool)> {
    (b & 2 != 0).then_some((b & 4 != 0, b & 8 != 0))
}

/// `watch` が選んでいるドングルの `DongleState::id`。0 はなし
#[cfg(any(windows, target_os = "macos"))]
static ACTIVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(any(windows, target_os = "macos"))]
fn active() -> u64 {
    ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

/// ドングルを監視し、状態が変わるたびに `on_change` を呼ぶ。`None` はドングルなし、または
/// 状態の読み取りに対応していないドングル。専用スレッドが終了まで動き続ける
#[cfg(any(windows, target_os = "macos"))]
pub fn watch(mut on_change: impl FnMut(Option<DongleState>) + Send + 'static) {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    std::thread::spawn(move || {
        let mut api = match hidapi::HidApi::new() {
            Ok(api) => api,
            Err(e) => {
                eprintln!("HID を初期化できないため、ドングルの状態は表示しません: {e}");
                return;
            }
        };
        let mut devices = Vec::new();
        // それぞれのドングルに右手がつながった時刻
        let mut arrived: HashMap<u64, Instant> = HashMap::new();
        let mut last = None;
        let mut retrying = false;
        let mut searched = Instant::now();
        loop {
            // 右手がいない間は、あとから挿したドングルも探す
            let idle = last.is_some_and(|d: DongleState| !d.right);
            if devices.is_empty() || idle && searched.elapsed() >= Duration::from_secs(1) {
                devices = open_all(&mut api);
                devices.retain(|d| read_state(d).is_some());
                searched = Instant::now();
            }
            let states: Vec<_> = devices.iter().filter_map(read_state).collect();
            if states.is_empty() || states.len() < devices.len() {
                devices.clear();
                // A single missed HID read isn't a disconnect. Reopen once
                // before announcing a change or starting a BLE scan.
                if last.is_some() && !retrying {
                    retrying = true;
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
            }
            retrying = false;
            let now = Instant::now();
            arrived.retain(|id, _| states.iter().any(|d| d.id == *id && d.right));
            for d in states.iter().filter(|d| d.right) {
                arrived.entry(d.id).or_insert(now);
            }
            let state = newest(&states, |id| arrived.get(&id).copied());
            ACTIVE.store(state.map_or(0, |d| d.id), std::sync::atomic::Ordering::Relaxed);
            if state != last {
                last = state;
                on_change(state);
            }
            // 見つからない間は、機器の列挙を繰り返さないように間隔を空ける
            std::thread::sleep(match state {
                Some(d) if d.layer.is_some() => Duration::from_millis(40),
                Some(_) => Duration::from_millis(100),
                None => Duration::from_secs(1),
            });
        }
    });
}

/// キーボードが使っているドングル。別のドングルへ移っても、前のドングルは数秒間「接続中」の
/// ままなので、右手が最後につながったものを選ぶ
#[cfg(any(windows, target_os = "macos", test))]
fn newest<T: Ord>(states: &[DongleState], arrived: impl Fn(u64) -> Option<T>) -> Option<DongleState> {
    states.iter().copied().max_by_key(|d| (arrived(d.id), priority(Some(*d))))
}

#[cfg(any(windows, target_os = "macos"))]
fn open_all(api: &mut hidapi::HidApi) -> Vec<hidapi::HidDevice> {
    if api.reset_devices().and_then(|_| api.add_devices(0x1d50, 0x615e)).is_err() {
        return vec![];
    }
    api.device_list()
        .filter(|d| d.usage_page() == 0xff52)
        .filter_map(|d| api.open_path(d.path()).ok())
        .collect()
}

#[cfg(any(windows, target_os = "macos"))]
fn open(api: &mut hidapi::HidApi) -> Option<hidapi::HidDevice> {
    let mut found = open_all(api);
    // 1 台なら状態を読まない。複数なら、監視スレッドが選んだドングルを優先する
    if found.len() > 1 {
        found.sort_by_cached_key(|d| {
            let state = read_state(d);
            std::cmp::Reverse((state.is_some_and(|s| s.id == active()), priority(state)))
        });
    }
    found.into_iter().next()
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn read_state(d: &hidapi::HidDevice) -> Option<DongleState> {
    let mut buf = [0u8; 45];
    buf[0] = REPORT_ID;
    let n = d.get_feature_report(&mut buf).ok()?;
    let mut state = parse(&buf[..n.min(buf.len())])?;
    let serial = d.get_device_info().ok()?.serial_number().unwrap_or_default().to_owned();
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&serial, &mut hash);
    state.id = std::hash::Hasher::finish(&hash);
    Some(state)
}

/// 大きいほど優先する。接続先を決めるのは右手なので、右手がいるものを先にする
#[cfg(any(windows, target_os = "macos", test))]
fn priority(d: Option<DongleState>) -> u8 {
    d.map_or(0, |d| 1 + (d.paired as u8) + 2 * (d.left as u8) + 4 * (d.right as u8))
}

/// この PC に挿してあるドングル
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DongleDevice {
    /// USB のシリアル番号 (チップごとに違う)
    pub id: String,
    pub name: String,
    pub left: bool,
    pub right: bool,
    pub paired: bool,
    pub pairing: bool,
    /// Console からペアリングの開始と登録の解除ができるか (v0.20.0 以降)
    pub manageable: bool,
    /// 登録先の番号を調べるための、鍵の識別子
    pub key_id: Option<u16>,
}

#[cfg(any(windows, target_os = "macos", test))]
fn describe(id: &str, b: &[u8]) -> Option<DongleDevice> {
    let st = parse(b)?;
    let manageable = b.get(9) == Some(&1) && b.len() >= 12;
    let tail: String = id.chars().skip(id.chars().count().saturating_sub(4)).collect();
    Some(DongleDevice {
        id: id.into(),
        name: format!("ドングル ID {tail}"),
        left: st.left,
        right: st.right,
        paired: st.paired,
        pairing: b[2] & 8 != 0,
        manageable,
        key_id: (manageable && st.paired).then(|| u16::from_le_bytes([b[10], b[11]])),
    })
}

#[cfg(any(windows, target_os = "macos"))]
fn each<T>(mut f: impl FnMut(&str, &hidapi::HidDevice) -> Option<T>) -> Result<Vec<T>, String> {
    let mut api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    api.reset_devices().map_err(|e| e.to_string())?;
    api.add_devices(0x1d50, 0x615e).map_err(|e| e.to_string())?;
    let mut result = vec![];
    for info in api.device_list().filter(|d| d.usage_page() == 0xff52) {
        if let (Some(id), Ok(dev)) = (info.serial_number(), api.open_path(info.path())) {
            result.extend(f(id, &dev));
        }
    }
    Ok(result)
}

#[cfg(any(windows, target_os = "macos"))]
pub fn list() -> Result<Vec<DongleDevice>, String> {
    let mut found = each(|id, dev| {
        let mut buf = [0u8; 45];
        buf[0] = REPORT_ID;
        let n = dev.get_feature_report(&mut buf).ok()?;
        describe(id, &buf[..n.min(buf.len())])
    })?;
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

pub const CMD_PAIR: u8 = 1;
pub const CMD_FORGET: u8 = 2;

/// 指定したドングルに、ペアリングの開始 (`CMD_PAIR`) か登録の消去 (`CMD_FORGET`) を命令する
#[cfg(any(windows, target_os = "macos"))]
pub fn command(target: &str, cmd: u8) -> Result<(), String> {
    let mut report = [0u8; 13];
    report[..2].copy_from_slice(&[REPORT_ID, cmd]);
    each(|id, dev| (id == target).then(|| dev.send_feature_report(&report)))?
        .pop()
        .ok_or("ドングルが見つかりません。挿し直してください")?
        .map_err(|e| format!("ドングルに命令を送れません: {e}"))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn list() -> Result<Vec<DongleDevice>, String> {
    Ok(vec![])
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn command(_: &str, _: u8) -> Result<(), String> {
    Err("ドングル未対応".into())
}

/// 左右のファームウェアの更新 (ota.rs) 用に、別のハンドルで開く
#[cfg(any(windows, target_os = "macos"))]
pub fn open_device() -> Option<hidapi::HidDevice> {
    open(&mut hidapi::HidApi::new().ok()?)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn watch(_on_change: impl FnMut(Option<DongleState>) + Send + 'static) {}

// Feature 6: one serialized transaction, including all Studio response fragments.
#[cfg(any(windows, target_os = "macos", test))]
fn reports(id: u16, op: u8, data: &[u8]) -> Result<Vec<[u8; 45]>, String> {
    if data.len() > if op == 6 { 240 } else { 64 } {
        return Err("ドングルへの要求が長すぎます".into());
    }
    let mut result = vec![];
    for off in (0..data.len().max(1)).step_by(23) {
        let end = (off + 23).min(data.len());
        let mut b = [0; 45];
        b[0] = 6;
        b[1] = (5 + end - off) as u8;
        b[2..4].copy_from_slice(&id.to_le_bytes());
        b[4..6].copy_from_slice(&(off as u16).to_le_bytes());
        b[6] = op | if end == data.len() { 128 } else { 0 };
        b[7..7 + end - off].copy_from_slice(&data[off..end]);
        result.push(b);
    }
    Ok(result)
}

#[cfg(any(windows, target_os = "macos"))]
pub fn request(op: u8, data: &[u8]) -> Result<Vec<u8>, String> {
    use std::{sync::Mutex, time::{Duration, Instant}};
    static LINK: Mutex<(u16, Option<(u64, hidapi::HidDevice)>)> = Mutex::new((0, None));
    let mut link = LINK.lock().unwrap();
    let id = link.0.wrapping_add(1).max(1);
    link.0 = id;
    let packets = reports(id, op, data)?;
    // キーボードが別のドングルへ移ったら、選び直す
    let target = active();
    let cached = link.1.take()
        .filter(|(id, d)| *id == target && d.send_feature_report(&packets[0]).is_ok());
    let dev = match cached {
        Some((_, d)) => d,
        None => {
            let d = open(&mut hidapi::HidApi::new().map_err(|e| e.to_string())?)
                .ok_or("M2R ドングル未接続")?;
            d.send_feature_report(&packets[0]).map_err(|e| e.to_string())?;
            d
        }
    };
    for b in &packets[1..] {
        dev.send_feature_report(b).map_err(|e| e.to_string())?;
    }
    let start = Instant::now();
    let mut result = Vec::new();
    while start.elapsed() < Duration::from_secs(if op == 6 { 10 } else { 2 }) {
        if active() != target {
            return Err("キーボードが別の接続先へ移りました".into());
        }
        let mut b = [0; 45];
        b[0] = 6;
        let n = dev.get_feature_report(&mut b).map_err(|e| e.to_string())?;
        let size = b[4] as usize;
        if b[0] != 6 || n < 5 + size || size > 40 || u16::from_le_bytes([b[1], b[2]]) != id
            || b[3] > 1 || result.len() + size > 16384 {
            return Err("ドングルの応答が不正か、要求が拒否されました".into());
        }
        result.extend_from_slice(&b[5..5 + size]);
        if b[3] == 1 {
            link.1 = Some((target, dev));
            return Ok(result);
        }
        if size == 0 { std::thread::sleep(Duration::from_millis(3)); }
    }
    Err("ドングルの応答がタイムアウトしました".into())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn request(_: u8, _: &[u8]) -> Result<Vec<u8>, String> {
    Err("ドングル未対応".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_reports_and_capabilities() {
        let d = parse(&[5, 1, 2, 0, 0, 1, 7, 1, 1]).unwrap();
        assert!(d.game && d.studio && d.layer == Some(7) && !d.switching_to_ble);
        let alternate = parse(&[5, 1, 2, 0, 0, 1, 7, 2, 1]).unwrap();
        assert!(alternate.alternate_layout && !alternate.game && alternate.layer == Some(7));
        let pending = parse(&[5, 1, 2, 0, 0, 1, 0, 0, 0x81]).unwrap();
        assert!(pending.switching_to_ble && pending.studio && !pending.game);
        assert_eq!(parse(&[5, 1, 2, 0, 0, 0, 0, 0, 0]).unwrap().layer, None);
        let output = |right, b| parse(&[5, 1, right, 0, 0, 1, 0, 0, b]).unwrap().output;
        assert_eq!(output(2, 0x01), None); // 旧ファームウェア
        assert_eq!(output(0, 0x0f), None); // 右手が未接続
        assert_eq!(output(2, 0x03), Some((false, false)));
        assert_eq!(output(2, 0x0b), Some((false, true)));
        assert_eq!(output(2, 0x0f), Some((true, true)));
        assert_eq!(&reports(1, 2, &[]).unwrap()[0][..7], &[6, 5, 1, 0, 0, 0, 130]);
        let parts = reports(257, 6, &[9; 46]).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(&parts[1][..8], &[6, 28, 1, 1, 23, 0, 134, 9]);
        assert!(reports(1, 2, &[0; 65]).is_err());
    }

    #[test]
    fn describes_old_and_new_dongles() {
        let old = describe("2439646B15", &[5, 1, 0b111, 0, 0, 0, 0, 0, 0]).unwrap();
        assert!(old.right && old.paired && !old.pairing && !old.manageable);
        assert_eq!((old.name.as_str(), old.key_id), ("ドングル ID 6B15", None));
        // Windows は、短い報告にも長いバッファーを返すことがある
        assert_eq!(describe("a", &[5, 1, 0b100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap().key_id, None);
        let new = describe("7C", &[5, 1, 0b1100, 0, 0, 0, 0, 0, 0, 1, 0x34, 0x12, 0]).unwrap();
        assert!(new.manageable && new.pairing);
        assert_eq!(new.key_id, Some(0x1234));
        let blank = describe("7C", &[5, 1, 0b1000, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        assert_eq!((blank.paired, blank.key_id), (false, None));
    }

    #[test]
    fn prefers_the_dongle_in_use() {
        let p = |flags| priority(parse(&[5, 1, flags, 0, 0, 0, 0, 0, 0]));
        assert!(p(0b110) > p(0b101)); // 右手がいるもの > 左手だけのもの
        assert!(p(0b101) > p(0b100)); // 左手だけのもの > 待機中
        assert!(p(0b100) > p(0b1000)); // 登録済み > 未登録
        assert!(p(0b1000) > priority(None)); // 状態を読めない古いドングルは最後
    }

    #[test]
    fn follows_the_latest_arrival() {
        let d = |id, right, left| DongleState { id, right, left, paired: true, ..Default::default() };
        let pick = |s: &[DongleState], at: [Option<u8>; 3]| newest(s, |id| at[id as usize]).map(|d| d.id);
        // 移った直後は、前のドングル (1) も左右とも接続中のまま
        let both = [d(1, true, true), d(2, true, false)];
        assert_eq!(pick(&both, [None, Some(1), Some(2)]), Some(2));
        assert_eq!(pick(&both, [None, Some(3), Some(2)]), Some(1));
        // 右手がどこにもいなければ、左手がいるもの
        assert_eq!(pick(&[d(1, false, true), d(2, false, false)], [None; 3]), Some(1));
        assert_eq!(pick(&[], [None; 3]), None);
    }

    #[test]
    fn parses_links_and_batteries() {
        let st = parse(&[5, 1, 0b0011_0111, 90, 80, 0, 0, 0, 0]).unwrap();
        assert!(st.left && st.right && st.paired);
        assert_eq!((st.left_battery, st.right_battery), (Some(90), Some(80)));
    }

    #[test]
    fn ignores_batteries_without_valid_flag() {
        let st = parse(&[5, 1, 0b0000_0110, 90, 80, 0, 0, 0, 0]).unwrap();
        assert!(!st.left && st.right);
        assert_eq!((st.left_battery, st.right_battery), (None, None));
    }

    #[test]
    fn rejects_other_reports() {
        assert_eq!(parse(&[5, 2, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(parse(&[4, 1, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(parse(&[5, 1, 0]), None);
    }
}
