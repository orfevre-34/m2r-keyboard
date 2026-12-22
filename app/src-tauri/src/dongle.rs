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
    })
}

/// ドングルを監視し、状態が変わるたびに `on_change` を呼ぶ。`None` はドングルなし、または
/// 状態の読み取りに対応していないドングル。専用スレッドが終了まで動き続ける
#[cfg(any(windows, target_os = "macos"))]
pub fn watch(mut on_change: impl FnMut(Option<DongleState>) + Send + 'static) {
    use std::time::Duration;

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
        loop {
            if device.is_none() {
                device = open(&mut api);
            }
            let state = device.as_ref().and_then(|d| {
                let mut buf = [0u8; 1 + REPORT_LEN];
                buf[0] = REPORT_ID;
                let n = d.get_feature_report(&mut buf).ok()?;
                parse(&buf[..n.min(buf.len())])
            });
            if state.is_none() {
                device = None;
            }
            if state != last {
                last = state;
                on_change(state);
            }
            // 見つからない間は、機器の列挙を繰り返さないように間隔を空ける
            std::thread::sleep(Duration::from_secs(if device.is_some() { 1 } else { 3 }));
        }
    });
}

#[cfg(any(windows, target_os = "macos"))]
fn open(api: &mut hidapi::HidApi) -> Option<hidapi::HidDevice> {
    api.reset_devices().ok()?;
    api.add_devices(0x1d50, 0x615e).ok()?;
    let path = api
        .device_list()
        .find(|d| d.usage_page() == 0xff52)
        .map(|d| d.path().to_owned())?;
    api.open_path(&path).ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn watch(_on_change: impl FnMut(Option<DongleState>) + Send + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;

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
