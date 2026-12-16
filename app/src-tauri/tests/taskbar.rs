#![cfg(windows)]

use windows::core::w;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible,
};

#[test]
#[ignore = "Windows で M2R Console を起動し、ウィジェットを表示して実行します"]
fn widget_is_visible_inside_taskbar() {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), None).unwrap();
        let widget = FindWindowExW(Some(bar), None, w!("M2RTaskbarBatteryWidgetClass"), None)
            .expect("タスクバー内にウィジェットがありません");
        let mut bounds = RECT::default();
        let mut rect = RECT::default();
        GetWindowRect(bar, &mut bounds).unwrap();
        GetWindowRect(widget, &mut rect).unwrap();
        assert!(IsWindowVisible(widget).as_bool());
        assert!(rect.right > rect.left && rect.bottom > rect.top);
        assert!(rect.left >= bounds.left && rect.right <= bounds.right);
        assert!(rect.top >= bounds.top && rect.bottom <= bounds.bottom);
    }
}
