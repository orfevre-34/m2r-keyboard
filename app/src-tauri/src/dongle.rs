//! 2.4GHz USB ドングルの状態 (接続モードと左右の電池残量) を HID の feature report で読む。
//! 形式は firmware/zmk-config/m2r-rf/dongle/src/main.c の `fill_status` と合わせる。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DongleState {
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
        left: flag(0),
        right: flag(1),
        paired: flag(2),
        left_battery: battery(4, b[3]),
        right_battery: battery(5, b[4]),
        layer: (flag(1) && b[5] == 1).then_some(b[6]),
        game: flag(1) && b[5] == 1 && b[7] == 1,
        studio: flag(1) && b[5] == 1 && b[8] & 1 != 0,
        switching_to_ble: flag(1) && b[5] == 1 && b[8] >> 6 == 2,
        output: (flag(1) && b[5] == 1).then(|| parse_output(b[8])).flatten(),
    })
}

/// 右手の `m2r_output_flags`。ドングルと USB で共通
pub fn parse_output(b: u8) -> Option<(bool, bool)> {
    (b & 2 != 0).then_some((b & 4 != 0, b & 8 != 0))
}

/// ドングルを監視し、状態が変わるたびに `on_change` を呼ぶ。`None` はドングルなし、または
/// 状態の読み取りに対応していないドングル。専用スレッドが終了まで動き続ける
#[cfg(any(windows, target_os = "macos"))]
pub fn watch(mut on_change: impl FnMut(Option<DongleState>) + Send + 'static) {
    use std::time::{Duration, Instant};

    std::thread::spawn(move || {
        let mut api = match hidapi::HidApi::new() {
            Ok(api) => api,
            Err(e) => {
                eprintln!("HID を初期化できないため、ドングルの状態は表示しません: {e}");
                return;
            }
        };
        let mut device: Option<hidapi::HidDevice> = None;
        let mut last = None;
        let mut retrying = false;
        let mut searched = Instant::now();
        loop {
            // 右手がいないドングルを見ている間は、同じ PC の別のドングルへ移っていないかを探す
            let idle = last.is_some_and(|d: DongleState| !d.right);
            if device.is_none() || idle && searched.elapsed() >= Duration::from_secs(1) {
                device = open(&mut api);
                searched = Instant::now();
            }
            let state = device.as_ref().and_then(read_state);
            if state.is_none() {
                device = None;
                // A single missed HID read isn't a disconnect. Reopen once
                // before announcing a change or starting a BLE scan.
                if last.is_some() && !retrying {
                    retrying = true;
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
            }
            retrying = false;
            if state != last {
                last = state;
                on_change(state);
            }
            // 見つからない間は、機器の列挙を繰り返さないように間隔を空ける
            std::thread::sleep(match state {
                Some(d) if d.layer.is_some() => Duration::from_millis(40),
                Some(_) => Duration::from_millis(200),
                None => Duration::from_secs(1),
            });
        }
    });
}

#[cfg(any(windows, target_os = "macos"))]
fn open(api: &mut hidapi::HidApi) -> Option<hidapi::HidDevice> {
    api.reset_devices().ok()?;
    api.add_devices(0x1d50, 0x615e).ok()?;
    let mut found = Vec::new();
    for d in api.device_list().filter(|d| d.usage_page() == 0xff52) {
        if let Ok(device) = api.open_path(d.path()) {
            found.push(device);
        }
    }
    // 1 台なら状態を読まない。複数なら、キーボードが使っているドングルを選ぶ
    if found.len() > 1 {
        found.sort_by_cached_key(|d| std::cmp::Reverse(priority(read_state(d))));
    }
    found.into_iter().next()
}

#[cfg(any(windows, target_os = "macos"))]
fn read_state(d: &hidapi::HidDevice) -> Option<DongleState> {
    let mut buf = [0u8; 45];
    buf[0] = REPORT_ID;
    let n = d.get_feature_report(&mut buf).ok()?;
    parse(&buf[..n.min(buf.len())])
}

/// 大きいほど優先する。接続先を決めるのは右手なので、右手がいるものを先にする
#[cfg(any(windows, target_os = "macos", test))]
fn priority(d: Option<DongleState>) -> u8 {
    d.map_or(0, |d| 1 + (d.paired as u8) + 2 * (d.left as u8) + 4 * (d.right as u8))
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
    static LINK: Mutex<(u16, Option<hidapi::HidDevice>)> = Mutex::new((0, None));
    let mut link = LINK.lock().unwrap();
    let id = link.0.wrapping_add(1).max(1);
    link.0 = id;
    let dev = match link.1.take() {
        Some(d) => d,
        None => open(&mut hidapi::HidApi::new().map_err(|e| e.to_string())?)
            .ok_or("M2R ドングル未接続")?,
    };
    for b in reports(id, op, data)? {
        dev.send_feature_report(&b).map_err(|e| e.to_string())?;
    }
    let start = Instant::now();
    let mut result = Vec::new();
    while start.elapsed() < Duration::from_secs(if op == 6 { 10 } else { 2 }) {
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
            link.1 = Some(dev);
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
    fn prefers_the_dongle_in_use() {
        let p = |flags| priority(parse(&[5, 1, flags, 0, 0, 0, 0, 0, 0]));
        assert!(p(0b110) > p(0b101)); // 右手がいるもの > 左手だけのもの
        assert!(p(0b101) > p(0b100)); // 左手だけのもの > 待機中
        assert!(p(0b100) > p(0b1000)); // 登録済み > 未登録
        assert!(p(0b1000) > priority(None)); // 状態を読めない古いドングルは最後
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
