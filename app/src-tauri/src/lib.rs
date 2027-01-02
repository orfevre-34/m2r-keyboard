mod ble;
mod dongle;
mod flasher;
mod ota;
mod ota_cli;
mod settings;
mod studio;
mod usb;
mod updater;
#[cfg(target_os = "macos")]
mod macos_hud;
mod widget;
mod zmk_config;

use ble::{
    BatteryHistoryPoint, BleDeviceInfo, EncoderLiveState, HostOsState, KeyboardStatus,
    TransportBtState,
};
use flasher::{Uf2Artifact, Uf2DriveInfo};
use serde::Serialize;
use settings::{load_settings, save_settings, set_autostart, AppSettings};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use studio::{StudioBinding, StudioSnapshot};
use updater::AppUpdateInfo;
use tauri::menu::{Menu, MenuItem};
#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use widget::{
    is_taskbar_light, start_taskbar_widget, update_taskbar_widget, WidgetAction, WidgetRenderState,
};
use zmk_config::{KeymapLayer, ZmkConfigBundle};

const MAX_HISTORY: usize = 120;
const TRAY_ID: &str = "main-tray";
const OSD_DEFAULT_DURATION_MS: u64 = 2000;
const OSD_FADE_OUT_MS: u64 = 260;

/// 一過性ステータス HUD (OSD) 内の BT スロット表示ドット情報
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OsdProfileDot {
    pub index: u8,
    pub paired: bool,
    pub connected: bool,
    pub active: bool,
}

/// 出力モード (USB/BLE) や BT 接続先切替時に一瞬表示する OSD 通知ペイロード
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OsdNotice {
    pub seq: u64,
    /// "usb" | "ble" | "bt-profile" | "dongle"
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub os_label: Option<String>,
    /// "usb" | "connected" | "paired" | "open"
    pub state_kind: String,
    pub state_label: String,
    pub selected_transport: String,
    pub active_profile: u8,
    pub profiles: Vec<OsdProfileDot>,
    pub theme: String,
    pub duration_ms: u64,
}

/// OS のタスクバー／メニューバー向けのトレイアイコンを返す
/// macOS は `icon_as_template(true)` 用に黒一色のロゴマークを返し、
/// Windows 等はタスクバーの明暗に合わせて濃色／淡色の単色ロゴマークを返す
fn tray_icon_for_theme(light_taskbar: bool) -> tauri::image::Image<'static> {
    #[cfg(target_os = "macos")]
    {
        let _ = light_taskbar;
        tauri::include_image!("icons/tray-template.png")
    }
    #[cfg(not(target_os = "macos"))]
    {
        if light_taskbar {
            tauri::include_image!("icons/tray-light.png")
        } else {
            tauri::include_image!("icons/tray-dark.png")
        }
    }
}

struct AppState {
    settings: Mutex<AppSettings>,
    status: Mutex<KeyboardStatus>,
    history: Mutex<VecDeque<BatteryHistoryPoint>>,
    #[cfg(any(windows, target_os = "macos"))]
    studio: tokio::sync::Mutex<Option<studio::StudioSession>>,
    #[cfg(any(windows, target_os = "macos"))]
    layer_sub: tokio::sync::Mutex<Option<ble::LayerSubscription>>,
    active_layer: Mutex<u8>,
    building: Mutex<bool>,
    poll_lock: tokio::sync::Mutex<()>,
    osd_seq: AtomicU64,
    active_osd: Mutex<Option<OsdNotice>>,
    /// 監視スレッドが最後に読んだドングルの状態
    dongle: Mutex<Option<dongle::DongleState>>,
    /// 本体から読んだ、ドングル (`DongleState::id`) ごとの番号 (0〜4)
    dongle_slots: Mutex<HashMap<u64, u8>>,
    /// 最後に使っていた経路 (切り替わりの通知に使う)
    last_link: Mutex<String>,
    pending_switch: Mutex<Option<(u8, std::time::Instant)>>,
    /// 実行中の無線更新を中止する印。更新していなければ None
    update_cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// Bluetooth での更新のために再起動させ、まだ書き込めていない側 (ota::LEFT / RIGHT)
    ota_waiting: Mutex<Option<u8>>,
}

fn show_settings(app: &AppHandle) {
    show_main_window(app);
    let _ = app.emit_to("main", "open-settings", ());
}

// 常駐中はメニューバーから操作でき、HUD や通知を表示しても Dock には表示しない。
#[cfg(target_os = "macos")]
fn set_main_window_dock_visibility(app: &AppHandle, visible: bool) {
    let policy = if visible {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    };
    if let Err(err) = app.set_activation_policy(policy) {
        eprintln!("Dock の表示を変更できませんでした: {err}");
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        set_main_window_dock_visibility(app, true);
        let _ = win.unminimize();
        let _ = win.show();
        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{
                    SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
                };
                let h = HWND(hwnd.0);
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = ShowWindow(h, SW_SHOW);
                let _ = SetForegroundWindow(h);
            }
        }
        let _ = win.set_focus();
    }
}

fn hide_main_window_raw(win: &tauri::Window) {
    let _ = win.hide();
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
            let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
        }
    }
}

// Windows keeps WS_VISIBLE set when a gesture minimizes the window.
fn visible_and_not_minimized(win: &tauri::WebviewWindow) -> bool {
    #[cfg(windows)]
    if let Ok(h) = win.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        let hwnd = HWND(h.0);
        return unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
    }
    win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false)
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if visible_and_not_minimized(&win) {
            let _ = win.hide();
            #[cfg(target_os = "macos")]
            set_main_window_dock_visibility(app, false);
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                    let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
                }
            }
        } else {
            show_main_window(app);
        }
    }
}

fn toggle_hud_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("hud") {
        if visible_and_not_minimized(&win) {
            let _ = win.hide();
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                    let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
                }
            }
        } else {
            // A previous hide can leave the HUD both hidden and minimized.
            let _ = win.unminimize();
            let _ = win.center();
            let _ = win.show();
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{
                        SetForegroundWindow, ShowWindow, SW_RESTORE,
                    };
                    let h = HWND(hwnd.0);
                    let _ = ShowWindow(h, SW_RESTORE);
                    let _ = SetForegroundWindow(h);
                }
            }
            let _ = win.set_focus();
            let _ = app.emit("hud-opened", ());
        }
    }
}

#[tauri::command]
fn toggle_hud(app: AppHandle) {
    toggle_hud_window(&app);
}

#[tauri::command]
fn hide_hud(app: AppHandle) {
    if let Some(win) = app.get_webview_window("hud") {
        let _ = win.hide();
        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
            }
        }
    }
}

#[tauri::command]
fn get_active_layer(state: State<'_, Arc<AppState>>) -> u8 {
    *state.active_layer.lock().unwrap()
}

#[tauri::command]
fn get_active_osd(state: State<'_, Arc<AppState>>) -> Option<OsdNotice> {
    state.active_osd.lock().unwrap().clone()
}

/// ホスト OS 設定から切替先に対応する表示用 OS ラベルを解決する
fn resolve_osd_os_label(
    tb: &TransportBtState,
    host_os: &HostOsState,
) -> Option<String> {
    if !host_os.available {
        return None;
    }
    let effective_transport = if tb.selected_transport == "none" {
        tb.preferred_transport.as_str()
    } else {
        tb.selected_transport.as_str()
    };
    let slot_os = if effective_transport == "usb" {
        host_os.usb_os.as_str()
    } else if let Some(d) = host_os.dongle.as_ref().filter(|d| d.active) {
        // ドングル接続では BT スロットの設定を使わない
        if d.manual != "auto" { d.manual.as_str() } else { d.last.as_str() }
    } else {
        host_os
            .bt_os
            .get(tb.active_profile as usize)
            .map(|s| s.as_str())
            .unwrap_or("auto")
    };
    match slot_os {
        "macos" => Some("macOS".to_string()),
        "windows" => Some("Windows".to_string()),
        _ => None,
    }
}

/// 2.4GHz の間に、USB と無線の出力先が変わったことを知らせる
fn dongle_output_notice(tb: &TransportBtState, host_os: &HostOsState, settings: &AppSettings) -> OsdNotice {
    let prefer_usb = tb.preferred_transport == "usb";
    let (kind, title, subtitle, state_kind, state_label) = match tb.selected_transport.as_str() {
        "usb" => ("usb", "USB 出力", "有線モードに切替", "usb", "有線"),
        "ble" if prefer_usb => ("dongle", "USB 優先（未接続）", "ドングルで継続", "paired", "USB未接続"),
        "ble" => ("dongle", "ドングル出力", "ワイヤレスモードに切替", "connected", "接続中"),
        _ if prefer_usb => ("dongle", "USB 優先（未接続）", "接続待機中", "open", "未接続"),
        _ => ("dongle", "ドングル出力", "接続待機中", "open", "未接続"),
    };
    OsdNotice {
        seq: 0,
        kind: kind.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        os_label: resolve_osd_os_label(tb, host_os),
        state_kind: state_kind.into(),
        state_label: state_label.into(),
        selected_transport: if kind == "usb" { "usb" } else { "dongle" }.into(),
        active_profile: tb.active_profile,
        profiles: Vec::new(),
        theme: settings.theme.clone(),
        duration_ms: OSD_DEFAULT_DURATION_MS,
    }
}

/// ドングルから読んだ出力先の変化。再接続の直後は出力先が USB から無線へ自動で戻るので、
/// 無線を優先したままの変化は知らせない
fn detect_dongle_output_osd(
    prev: Option<dongle::DongleState>,
    next: Option<dongle::DongleState>,
    host_os: &HostOsState,
    settings: &AppSettings,
) -> Option<OsdNotice> {
    let (old, (usb, prefer_usb)) = (prev?.output?, next?.output?);
    if old == (usb, prefer_usb) || (!old.1 && !prefer_usb) {
        return None;
    }
    let name = |usb: bool| if usb { "usb" } else { "ble" }.to_string();
    let tb = TransportBtState {
        available: true,
        selected_transport: name(usb),
        preferred_transport: name(prefer_usb),
        ..Default::default()
    };
    Some(dongle_output_notice(&tb, host_os, settings))
}

/// 出力モード (USB/BLE) または BT 接続先プロファイルの変化を検知して OSD 通知を生成する。
/// 初回接続直後 (`!prev.available`) や変化なしの場合は `None` を返す。
fn detect_transport_bt_osd(
    prev: &TransportBtState,
    next: &TransportBtState,
    host_os: &HostOsState,
    settings: &AppSettings,
) -> Option<OsdNotice> {
    if !prev.available || !next.available {
        return None;
    }

    let transport_changed = prev.selected_transport != next.selected_transport
        || prev.preferred_transport != next.preferred_transport;
    let profile_changed = prev.active_profile != next.active_profile;
    if !transport_changed && !profile_changed {
        return None;
    }
    if transport_changed && host_os.dongle.as_ref().is_some_and(|d| d.active) {
        return Some(dongle_output_notice(next, host_os, settings));
    }

    let profile_idx = next.active_profile;
    let memo = settings
        .bt_profile_labels
        .get(&profile_idx.to_string())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    let slot = next.profiles.get(profile_idx as usize);
    let (slot_state_kind, slot_state_label) = match slot {
        Some(s) if s.connected => ("connected", "接続中"),
        Some(s) if s.paired => ("paired", "待機中"),
        _ => ("open", "未ペアリング"),
    };

    let (kind, title, subtitle, state_kind, state_label) = if transport_changed {
        match next.selected_transport.as_str() {
            "usb" => (
                "usb".to_string(),
                "USB 出力".to_string(),
                "有線モードに切替".to_string(),
                "usb".to_string(),
                "有線".to_string(),
            ),
            "ble" if next.preferred_transport == "usb" => {
                let sub = match memo {
                    Some(m) => format!("BLE #{} ({m}) で継続", profile_idx + 1),
                    None => format!("BLE #{} で継続", profile_idx + 1),
                };
                (
                    "usb".to_string(),
                    "USB 優先（未接続）".to_string(),
                    sub,
                    "paired".to_string(),
                    "USB未接続".to_string(),
                )
            }
            "ble" => {
                let (t, sub) = match memo {
                    Some(m) => (
                        format!("Bluetooth · {m}"),
                        format!("BT #{} へ切替", profile_idx + 1),
                    ),
                    None => (
                        format!("Bluetooth · BT #{}", profile_idx + 1),
                        "ワイヤレスモードに切替".to_string(),
                    ),
                };
                (
                    "ble".to_string(),
                    t,
                    sub,
                    slot_state_kind.to_string(),
                    slot_state_label.to_string(),
                )
            }
            _ => {
                if next.preferred_transport == "usb" {
                    (
                        "usb".to_string(),
                        "USB 出力".to_string(),
                        "USB 未接続".to_string(),
                        "open".to_string(),
                        "未接続".to_string(),
                    )
                } else {
                    let (t, sub) = match memo {
                        Some(m) => (
                            format!("Bluetooth · {m}"),
                            format!("BT #{} · 接続待機中", profile_idx + 1),
                        ),
                        None => (
                            format!("Bluetooth · BT #{}", profile_idx + 1),
                            "接続待機中".to_string(),
                        ),
                    };
                    (
                        "ble".to_string(),
                        t,
                        sub,
                        "open".to_string(),
                        "未接続".to_string(),
                    )
                }
            }
        }
    } else {
        // BT 接続先プロファイル切替
        let title = match memo {
            Some(m) => format!("BT #{} · {m}", profile_idx + 1),
            None => format!("BT #{}", profile_idx + 1),
        };
        let subtitle = if next.selected_transport == "usb" {
            "USB 出力中（BT 待機先を変更）".to_string()
        } else {
            match slot {
                Some(s) if s.connected => "Bluetooth 接続先を切替".to_string(),
                Some(s) if s.paired => "登録済みホストへ接続中".to_string(),
                _ => "空きスロット（ペアリング待機）".to_string(),
            }
        };
        (
            "bt-profile".to_string(),
            title,
            subtitle,
            slot_state_kind.to_string(),
            slot_state_label.to_string(),
        )
    };

    let profiles = next
        .profiles
        .iter()
        .map(|p| OsdProfileDot {
            index: p.index,
            paired: p.paired,
            connected: p.connected,
            active: p.active || p.index == profile_idx,
        })
        .collect();

    Some(OsdNotice {
        seq: 0,
        kind,
        title,
        subtitle,
        os_label: resolve_osd_os_label(next, host_os),
        state_kind,
        state_label,
        selected_transport: next.selected_transport.clone(),
        active_profile: profile_idx,
        profiles,
        theme: settings.theme.clone(),
        duration_ms: OSD_DEFAULT_DURATION_MS,
    })
}

/// OSD ウィンドウをクリック透過・フォーカス非奪取の状態に設定する
fn configure_osd_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("osd") {
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.set_always_on_top(true);
        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{
                    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
                    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE,
                    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                };
                let h = HWND(hwnd.0);
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let desired = ex
                    | (WS_EX_NOACTIVATE.0 as isize)
                    | (WS_EX_TRANSPARENT.0 as isize)
                    | (WS_EX_TOOLWINDOW.0 as isize)
                    | (WS_EX_TOPMOST.0 as isize);
                if desired != ex {
                    SetWindowLongPtrW(h, GWL_EXSTYLE, desired);
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    }
}

/// OSD ウィンドウを現在作業中のモニタ下部中央へ配置する
fn position_osd_window(win: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                use windows::Win32::Foundation::{HWND, RECT};
                use windows::Win32::Graphics::Gdi::{
                    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
                };
                use windows::Win32::UI::HiDpi::GetDpiForWindow;
                use windows::Win32::UI::WindowsAndMessaging::{
                    GetForegroundWindow, GetWindowRect, SetWindowPos, HWND_TOPMOST,
                    SWP_NOACTIVATE, SWP_NOSIZE,
                };
                let h = HWND(hwnd.0);
                let fg = GetForegroundWindow();
                let target_hwnd = if !fg.0.is_null() && fg != h { fg } else { h };
                let mon = MonitorFromWindow(target_hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut mi).as_bool() {
                    let mut wrect = RECT::default();
                    if GetWindowRect(h, &mut wrect).is_ok() {
                        let win_w = (wrect.right - wrect.left).max(1);
                        let win_h = (wrect.bottom - wrect.top).max(1);
                        let dpi = GetDpiForWindow(h).max(96) as f32;
                        let margin_bottom = (54.0 * (dpi / 96.0)).round() as i32;
                        let work = mi.rcWork;
                        let x = work.left + ((work.right - work.left) - win_w) / 2;
                        let y = (work.bottom - win_h - margin_bottom).max(work.top + 16);
                        let _ = SetWindowPos(
                            h,
                            Some(HWND_TOPMOST),
                            x,
                            y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                        return;
                    }
                }
            }
        }
    }

    if let Ok(Some(mon)) = win.primary_monitor() {
        let work = mon.work_area();
        let scale = mon.scale_factor();
        let win_size = win
            .outer_size()
            .unwrap_or(tauri::PhysicalSize::new(
                (360.0 * scale).round() as u32,
                (116.0 * scale).round() as u32,
            ));
        let margin_bottom = (54.0 * scale).round() as i32;
        let x = work.position.x + ((work.size.width as i32) - (win_size.width as i32)) / 2;
        let y = (work.position.y + (work.size.height as i32)
            - (win_size.height as i32)
            - margin_bottom)
            .max(work.position.y + 16);
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
    }
}

fn hide_osd_window(app: &AppHandle, state: Arc<AppState>, seq: u64) {
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        // A connection-complete notice may have replaced the pending one
        // between expiry of its timer and processing this UI task.
        let mut current = state.active_osd.lock().unwrap();
        if current.as_ref().map(|n| n.seq) != Some(seq) { return; }
        *current = None;
        drop(current);
        if let Some(win) = app_ui.get_webview_window("osd") {
            let _ = win.hide();
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                    let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
                }
            }
        }
    });
}

/// 切替フィードバック用の軽量 OSD をフォーカス非奪取で一瞬表示し、一定時間後に自動非表示にする
fn show_osd_notice(app: &AppHandle, state: &Arc<AppState>, mut notice: OsdNotice) {
    let total_wait_ms = notice.duration_ms.saturating_add(OSD_FADE_OUT_MS);
    let seq = {
        let mut current = state.active_osd.lock().unwrap();
        notice.seq = state.osd_seq.fetch_add(1, Ordering::SeqCst) + 1;
        *current = Some(notice.clone());
        notice.seq
    };
    let app_ui = app.clone();
    let state_ui = state.clone();
    let _ = app.run_on_main_thread(move || {
        if state_ui.active_osd.lock().unwrap().as_ref().map(|n| n.seq) != Some(seq) { return; }
        let _ = app_ui.emit("osd-notice", &notice);
        configure_osd_window(&app_ui);
        if let Some(win) = app_ui.get_webview_window("osd") {
            position_osd_window(&win);
            #[cfg(windows)]
            {
                if let Ok(hwnd) = win.hwnd() {
                    unsafe {
                        use windows::Win32::Foundation::HWND;
                        use windows::Win32::UI::WindowsAndMessaging::{
                            SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
                            SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNA,
                        };
                        let h = HWND(hwnd.0);
                        let _ = SetWindowPos(
                            h,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        let _ = ShowWindow(h, SW_SHOWNA);
                    }
                } else {
                    let _ = win.show();
                }
            }
            #[cfg(not(windows))]
            {
                let _ = win.show();
            }
        }
    });

    let app_hide = app.clone();
    let state_hide = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(total_wait_ms)).await;
        hide_osd_window(&app_hide, state_hide, seq);
    });
}

#[tauri::command]
fn broadcast_keymap_preview(app: AppHandle, layers: Vec<KeymapLayer>) {
    let _ = app.emit("keymap-updated", &layers);
}

fn sync_widget_and_emit(app: &AppHandle, state: &AppState) {
    let cfg = state.settings.lock().unwrap().clone();
    let st = state.status.lock().unwrap().clone();
    let render_state = WidgetRenderState::from_parts(&cfg, &st);
    #[cfg(target_os = "macos")]
    if let Some(tray) = app.tray_by_id("main-tray") {
        let title = widget::format_menubar_title(&render_state);
        let _ = tray.set_title(Some(title));
    }
    update_taskbar_widget(render_state);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let pct = |v: Option<u8>| v.map_or("--".into(), |v| format!("{v}%"));
        let _ = tray.set_tooltip(Some(format!(
            "M2R Console\n{}\n電池 左 {} · 右 {}",
            link_label(&st),
            pct(st.left_battery),
            pct(st.right_battery)
        )));
    }
    let _ = app.emit("keyboard-status", &st);
}

async fn ensure_layer_subscription(app: &AppHandle, state: &Arc<AppState>, status: &mut KeyboardStatus) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        if !status.connected || status.device_id.is_empty() || matches!(status.device_id.as_str(), "usb" | "dongle") {
            let mut guard = state.layer_sub.lock().await;
            *guard = None;
            return;
        }

        {
            let guard = state.layer_sub.lock().await;
            if let Some(sub) = guard.as_ref() {
                if sub.device_id == status.device_id
                    && sub.has_status()
                    && (sub.has_encoder() || !status.encoder_live_available)
                    && (sub.has_host_os() || !status.host_os.available)
                {
                    if !status.transport_bt.available {
                        if let Some(tb) = sub.read_transport_bt() {
                            status.transport_bt = tb;
                        }
                    }
                    if !status.host_os.available {
                        if let Some(ho) = sub.read_host_os() {
                            status.host_os = ho;
                        }
                    }
                    status.layer_notify_available = true;
                    let current = state.status.lock().unwrap();
                    status.game_mode = current.game_mode;
                    status.alternate_layout = current.alternate_layout;
                    status.encoder_live_available = sub.has_encoder();
                    return;
                }
            }
        }
        // 旧購読に status_ch が無い場合（ファーム更新直後など）は一度破棄して再購読する
        {
            let mut guard = state.layer_sub.lock().await;
            *guard = None;
        }

        let dev_id = status.device_id.clone();
        let app_layer = app.clone();
        let state_layer = state.clone();
        let app_status = app.clone();
        let state_status = state.clone();
        let app_host_os = app.clone();
        let state_host_os = state.clone();
        let sub_res = tokio::task::spawn_blocking(move || {
            ble::LayerSubscription::subscribe(
                &dev_id,
                move |packed| {
                    let layer_idx = packed & 0x3f;
                    let alternate = packed & 0x40 != 0;
                    let game = packed & 0x80 != 0;
                    let mut st = state_layer.status.lock().unwrap();
                    if st.game_mode != game || st.alternate_layout != alternate {
                        st.alternate_layout = alternate;
                        st.game_mode = game;
                        let _ = app_layer.emit("keyboard-status", &*st);
                    }
                    *state_layer.active_layer.lock().unwrap() = layer_idx;
                    let _ = app_layer.emit("active-layer", layer_idx);
                },
                move |bytes| {
                    if let [0xf1, target @ 0..=2] = bytes.as_slice() {
                        switch_started(&app_status, &state_status, *target);
                        return;
                    }
                    let cfg = state_status.settings.lock().unwrap().clone();
                    let (updated, need_full_read, osd_notice) = {
                        let mut st = state_status.status.lock().unwrap();
                        let prev_tb = st.transport_bt.clone();
                        let (updated, need_full_read) =
                            ble::apply_transport_bt_notify(&mut st.transport_bt, &bytes);
                        let notice = if updated {
                            detect_transport_bt_osd(&prev_tb, &st.transport_bt, &st.host_os, &cfg)
                        } else {
                            None
                        };
                        (updated, need_full_read, notice)
                    };
                    if updated {
                        sync_widget_and_emit(&app_status, &state_status);
                        if let Some(notice) = osd_notice {
                            show_osd_notice(&app_status, &state_status, notice);
                        }
                        if need_full_read {
                            let a = app_status.clone();
                            let s = state_status.clone();
                            tauri::async_runtime::spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                                let filter = s.settings.lock().unwrap().device_name_filter.clone();
                                if let Ok(fresh) = tokio::task::spawn_blocking(move || {
                                    ble::poll_keyboard_status(&filter)
                                })
                                .await
                                {
                                    if fresh.transport_bt.available {
                                        let mut st = s.status.lock().unwrap();
                                        st.transport_bt = fresh.transport_bt;
                                    }
                                    if fresh.host_os.available {
                                        let mut st = s.status.lock().unwrap();
                                        st.host_os = fresh.host_os;
                                    }
                                    sync_widget_and_emit(&a, &s);
                                }
                            });
                        }
                    }
                },
                move |bytes| {
                    if let Some(ho) = ble::parse_host_os_state(&bytes) {
                        {
                            let mut st = state_host_os.status.lock().unwrap();
                            st.host_os = ho;
                        }
                        sync_widget_and_emit(&app_host_os, &state_host_os);
                    }
                },
            )
        })
        .await;

        match sub_res {
            Ok(Ok((sub, initial_layer, initial_transport_bt, initial_host_os))) => {
                status.game_mode = initial_layer & 0x80 != 0;
                status.alternate_layout = initial_layer & 0x40 != 0;
                let initial_layer = initial_layer & 0x3f;
                *state.active_layer.lock().unwrap() = initial_layer;
                let _ = app.emit("active-layer", initial_layer);
                if !status.transport_bt.available {
                    if let Some(tb) = initial_transport_bt {
                        status.transport_bt = tb;
                    }
                }
                if !status.host_os.available {
                    if let Some(ho) = initial_host_os {
                        status.host_os = ho;
                    }
                }
                let has_enc = sub.has_encoder();
                let mut guard = state.layer_sub.lock().await;
                *guard = Some(sub);
                status.layer_notify_available = true;
                status.encoder_live_available = has_enc;
            }
            _ => {
                status.layer_notify_available = false;
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, state, status);
    }
}

fn live_request(id: &str, op: u8, bytes: &[u8]) -> Result<Vec<u8>, String> {
    match id {
        "usb" => usb::request(op, bytes),
        "dongle" => dongle::request(op, bytes),
        _ => Err("ライブ接続先がありません".into()),
    }
}

async fn write_host_os_payload_for_device(
    state: &Arc<AppState>,
    dev_id: &str,
    payload: Vec<u8>,
) -> Result<(), String> {
    if matches!(dev_id, "usb" | "dongle") {
        return live_request(dev_id, 3, &payload).map(|_| ());
    }
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先に更新を実行してください。".into());
    }

    #[cfg(any(windows, target_os = "macos"))]
    let sent_via_sub = {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref() {
            if sub.device_id == dev_id && sub.has_host_os() {
                Some(sub.write_host_os_cmd(&payload))
            } else {
                None
            }
        } else {
            None
        }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let sent_via_sub: Option<Result<(), String>> = None;

    match sent_via_sub {
        Some(Ok(())) => Ok(()),
        _ => {
            let id = dev_id.to_string();
            let p = payload.clone();
            tokio::task::spawn_blocking(move || ble::write_m2r_host_os(&id, &p))
                .await
                .map_err(|e| format!("Host OS write task error: {e}"))?
        }
    }
}

async fn read_host_os_for_device(
    state: &Arc<AppState>,
    dev_id: &str,
) -> Result<ble::HostOsState, String> {
    if matches!(dev_id, "usb" | "dongle") {
        return ble::parse_host_os_state(&live_request(dev_id, 3, &[])?).ok_or("host OS".into());
    }
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先に更新を実行してください。".into());
    }

    #[cfg(any(windows, target_os = "macos"))]
    let read_via_sub = {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref() {
            if sub.device_id == dev_id && sub.has_host_os() {
                sub.read_host_os()
            } else {
                None
            }
        } else {
            None
        }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let read_via_sub: Option<ble::HostOsState> = None;

    if let Some(ho) = read_via_sub {
        return Ok(ho);
    }

    let id = dev_id.to_string();
    tokio::task::spawn_blocking(move || ble::read_m2r_host_os(&id))
        .await
        .map_err(|e| format!("Host OS read task error: {e}"))?
}

/// 未設定 ("auto") の接続先スロットに M2R Console 起動中 PC の OS (Windows / macOS) を自動記憶させる
async fn maybe_auto_sync_host_os(state: &Arc<AppState>, status: &mut KeyboardStatus) {
    let auto_sync = state.settings.lock().unwrap().auto_sync_host_os;
    if !auto_sync
        || !status.connected
        || status.device_id.is_empty()
        || !status.host_os.available
        || !status.transport_bt.available
    {
        return;
    }

    let pc_os = ble::current_pc_host_os_code();
    let payload: Option<Vec<u8>> = match status.transport_bt.selected_transport.as_str() {
        // USB で読んだ状態の "ble" は、ドングルやほかの PC につながっていることがある
        "ble" if status.device_id != "usb" => {
            let idx = status.transport_bt.active_profile as usize;
            if status
                .host_os
                .bt_os
                .get(idx)
                .map(|v| v == "auto")
                .unwrap_or(false)
            {
                Some(ble::encode_host_os_set_bt_slot(status.transport_bt.active_profile, pc_os).to_vec())
            } else {
                None
            }
        }
        "usb" => {
            if status.host_os.usb_os == "auto" {
                Some(ble::encode_host_os_set_usb(pc_os).to_vec())
            } else {
                None
            }
        }
        _ => None,
    };

    if let Some(pkt) = payload {
        if write_host_os_payload_for_device(state, &status.device_id, pkt)
            .await
            .is_ok()
        {
            if let Ok(fresh_ho) = read_host_os_for_device(state, &status.device_id).await {
                status.host_os = fresh_ho;
            }
        }
    }
}

/// ドングルを挿した PC の OS を右手へ通知する必要があれば、送る内容を返す。
/// 右手が覚えている通知と比べるので、右手の再起動や挿し替えで通知が消えたときだけ送り直す
fn dongle_os_notice(
    auto_sync: bool,
    dongle: Option<dongle::DongleState>,
    host_os: &HostOsState,
    pc_os: u8,
) -> Option<[u8; 2]> {
    // layer があれば、右手が設定の中継に応じられる
    let ready = dongle.is_some_and(|d| d.right && d.layer.is_some());
    let known = host_os.dongle.as_ref()?.notified.as_str();
    (auto_sync && ready && ble::host_os_slot_str_to_code(known) != Ok(pc_os))
        .then(|| ble::encode_host_os_notify_dongle(pc_os))
}

/// USB ライブ接続中でも、必ずこの PC のドングルを経由して送る。失敗したら次の状態確認で送り直す
async fn notify_dongle_host_os(state: &Arc<AppState>, status: &mut KeyboardStatus) {
    let auto_sync = state.settings.lock().unwrap().auto_sync_host_os;
    let dongle = *state.dongle.lock().unwrap();
    let Some(notice) =
        dongle_os_notice(auto_sync, dongle, &status.host_os, ble::current_pc_host_os_code())
    else {
        return;
    };
    let fresh = tokio::task::spawn_blocking(move || {
        dongle::request(3, &notice)?;
        ble::parse_host_os_state(&dongle::request(3, &[])?).ok_or_else(|| "host OS".to_string())
    })
    .await;
    match fresh {
        Ok(Ok(host_os)) => status.host_os = host_os,
        Ok(Err(e)) => eprintln!("ドングル経由で OS を通知できませんでした: {e}"),
        Err(e) => eprintln!("OS の通知を実行できませんでした: {e}"),
    }
}

#[tauri::command]
async fn select_usb(app: AppHandle, state: State<'_, Arc<AppState>>, enabled: bool) -> Result<KeyboardStatus,String> {
    tokio::task::spawn_blocking(move || usb::select(enabled)).await.map_err(|e| e.to_string())??;
    *state.studio.lock().await = None;
    Ok(poll_once(app, state.inner().clone()).await)
}

/// 経路の表示名
fn link_label(status: &KeyboardStatus) -> String {
    match status.link_mode.as_str() {
        "dongle" => "ドングル接続".into(),
        "usb" => "USB 接続".into(),
        "ble" if status.transport_bt.available => {
            format!("Bluetooth 接続 #{}", status.transport_bt.active_profile + 1)
        }
        "ble" => "Bluetooth 接続".into(),
        _ => "未接続".into(),
    }
}

/// ドングルにつながっている間は BLE が止まっているので、BLE を探さずドングルの情報を使う
fn dongle_status(d: dongle::DongleState) -> KeyboardStatus {
    KeyboardStatus {
        found: true,
        connected: true,
        device_name: "M2R".into(),
        left_battery: d.left_battery,
        right_battery: d.right_battery,
        updated_at: ble::now_unix_sec(),
        ..Default::default()
    }
}

/// 経路を決める。ZMK からはドングルも BLE の宛先に見えるので、出力先が USB 以外で右手が
/// ドングルにいれば、ドングル接続とみなす
fn apply_link(status: &mut KeyboardStatus, d: Option<dongle::DongleState>) {
    status.dongle = d;
    let selected = status.transport_bt.selected_transport.as_str();
    let on_dongle = d.is_some_and(|d| d.right);
    status.link_mode = match (status.connected, selected) {
        (false, _) => "",
        (_, "usb") => "usb",
        _ if on_dongle => "dongle",
        (_, "none") => "",
        _ => "ble",
    }
    .into();
    if let Some(d) = d.filter(|d| d.right) {
        status.left_battery = status.left_battery.or(d.left_battery);
        status.right_battery = status.right_battery.or(d.right_battery);
    }
}

// Right-half switch intent, distinct from the confirmed destination. The same
// event may arrive over USB and the radio, and is latched until reboot.
fn switch_notice(target: u8, theme: String) -> OsdNotice {
    let (kind, title, subtitle) = match target {
        1 => ("dongle", "ドングルへ切り替え中", "左右の再起動を待っています"),
        2 => ("ble-switch", "Bluetooth へ切り替え中", "左右の再起動を待っています"),
        _ => ("ble-switch", "切り替えを中止しました", "Bluetooth 接続を継続します"),
    };
    OsdNotice {
        seq: 0, kind: kind.into(), title: title.into(), subtitle: subtitle.into(),
        os_label: None, state_kind: "paired".into(),
        state_label: if target == 0 { "中止" } else { "切り替え中" }.into(),
        selected_transport: if target == 1 { "dongle" } else { "ble" }.into(),
        active_profile: 0, profiles: Vec::new(), theme, duration_ms: 4000,
    }
}

fn switch_started(app: &AppHandle, state: &Arc<AppState>, target: u8) {
    let mut pending = state.pending_switch.lock().unwrap();
    if target == 0 {
        if pending.take().is_none() { return; }
    } else {
        if pending.is_some_and(|(t, at)| t == target && at.elapsed().as_secs() < 12) { return; }
        *pending = Some((target, std::time::Instant::now()));
    }
    drop(pending);
    let theme = state.settings.lock().unwrap().theme.clone();
    show_osd_notice(app, state, switch_notice(target, theme));
}

const DONGLE_UP: &str = "接続完了";
const DONGLE_WAIT: &str = "接続中";

/// 番号が分からない間 (初めてつながった直後と、番号のない旧ファームウェア) は付けない
fn dongle_title(slot: Option<u8>, what: &str) -> String {
    slot.map_or_else(|| format!("ドングル{what}"), |n| format!("ドングル {} {what}", n + 1))
}

/// 表示中の接続の通知を、あとから分かった番号に直す
fn renumber_dongle_notice(notice: &OsdNotice, old: Option<u8>, new: u8) -> Option<OsdNotice> {
    let what = [DONGLE_UP, DONGLE_WAIT].into_iter().find(|w| notice.title == dongle_title(old, w))?;
    Some(OsdNotice { title: dongle_title(Some(new), what), ..notice.clone() })
}

/// HID reports arrive before the slower BLE scan and Studio connection finish.
/// Only link changes matter here, not battery, layer or game-mode updates.
fn dongle_notice(
    prev: Option<dongle::DongleState>,
    next: Option<dongle::DongleState>,
    slot: Option<u8>,
    settings: &AppSettings,
) -> Option<OsdNotice> {
    let links = |d: dongle::DongleState| (d.left, d.right);
    let id = |d: dongle::DongleState| d.id;
    if prev.map(links) == next.map(links) && prev.map(id) == next.map(id) { return None; }
    // The right half determines the mode. The left can linger for several
    // seconds after it leaves; don't overwrite a new Bluetooth confirmation.
    let lost_right = prev.is_some_and(|d| d.right) && !next.is_some_and(|d| d.right);
    let (title, subtitle, label) = match next.map(links) {
        _ if lost_right => ("ドングル接続を終了".into(), "次の接続先を確認しています", "確認中"),
        Some((true, true)) => (dongle_title(slot, DONGLE_UP), "左右とも接続しました", "接続中"),
        Some((false, true)) => (dongle_title(slot, DONGLE_WAIT), "右側を検出 · 左側を待っています", "右のみ"),
        Some((true, false)) => (dongle_title(slot, DONGLE_WAIT), "左側を検出 · 右側を待っています", "左のみ"),
        Some((false, false)) if prev.is_none() => ("ドングルを認識しました".into(), "キーボードの接続を待っています", "待機中"),
        _ => return None,
    };
    let ready = next.is_some_and(|d| d.left && d.right);
    Some(OsdNotice {
        seq: 0,
        kind: "dongle".into(),
        title,
        subtitle: subtitle.into(),
        os_label: None,
        state_kind: if ready { "connected" } else { "paired" }.into(),
        state_label: label.into(),
        selected_transport: "dongle".into(),
        active_profile: 0,
        profiles: Vec::new(),
        theme: settings.theme.clone(),
        duration_ms: if ready { OSD_DEFAULT_DURATION_MS } else { 3000 },
    })
}

/// HID announces arrival. Only announce the destination here once it is known.
fn detect_link_osd(prev: &str, status: &KeyboardStatus, settings: &AppSettings) -> Option<OsdNotice> {
    let next = status.link_mode.as_str();
    if prev != "dongle" || !matches!(next, "ble" | "usb") {
        return None;
    }
    let profile = status.transport_bt.active_profile.to_string();
    let memo = settings.bt_profile_labels.get(&profile).map(|s| s.trim()).filter(|s| !s.is_empty());
    let subtitle = match next {
        "ble" if status.transport_bt.available => memo.map_or_else(
            || format!("ドングル → Bluetooth #{}", status.transport_bt.active_profile + 1),
            |name| format!("ドングル → {name}"),
        ),
        "ble" => "ドングル → Bluetooth".into(),
        _ => "ドングル → USB".into(),
    };
    Some(OsdNotice {
        seq: 0,
        kind: next.into(),
        title: link_label(status),
        subtitle,
        os_label: None,
        state_kind: "connected".into(),
        state_label: "接続中".into(),
        selected_transport: next.into(),
        active_profile: status.transport_bt.active_profile,
        profiles: status
            .transport_bt
            .profiles
            .iter()
            .map(|p| OsdProfileDot {
                index: p.index,
                paired: p.paired,
                connected: p.connected,
                active: p.active,
            })
            .collect(),
        theme: settings.theme.clone(),
        duration_ms: OSD_DEFAULT_DURATION_MS,
    })
}

/// ドングルの状態が変わったらすぐ画面へ反映する。BLE へ戻った直後は再接続に数秒かかるので、
/// つながるまで短い間隔で確認する
fn start_dongle_watch(app: AppHandle, state: Arc<AppState>) {
    // Keep momentary layers out of the slow status/history poll.
    let (live_app, live_state) = (app.clone(), state.clone());
    let mut usb_output = None;
    std::thread::spawn(move || loop {
        let id = {
            let st = live_state.status.lock().unwrap();
            if st.connected && st.layer_notify_available { st.device_id.clone() } else { String::new() }
        };
        let sample = match id.as_str() {
            "usb" => usb::telemetry().map(|b| {
                let target = b[3] >> 6;
                if matches!(target, 1 | 2) { switch_started(&live_app, &live_state, target); }
                // 定期の状態確認 (30 秒ごと) を待たずに、切り替えを表示する
                let output = dongle::parse_output(b[3]);
                if usb_output.is_some() && output.is_some() && usb_output != output {
                    let (app, state) = (live_app.clone(), live_state.clone());
                    tauri::async_runtime::spawn(async move { poll_once(app, state).await });
                }
                usb_output = output;
                (b[0], b[3] & 1 != 0, b[3] & 0x10 != 0)
            }),
            "dongle" => live_state.dongle.lock().unwrap().and_then(|d| Some((d.layer?, d.game, d.alternate_layout))),
            _ => None,
        };
        if let Some((layer, game, alternate)) = sample {
            let mut st = live_state.status.lock().unwrap();
            if st.device_id == id && st.connected {
                let mut active = live_state.active_layer.lock().unwrap();
                if *active != layer {
                    *active = layer;
                    let _ = live_app.emit("active-layer", layer);
                }
                if st.game_mode != game || st.alternate_layout != alternate {
                    st.alternate_layout = alternate;
                    st.game_mode = game;
                    let _ = live_app.emit("keyboard-status", &*st);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(if sample.is_some() { 32 } else { 200 }));
    });
    dongle::watch(move |d| {
        let prev = {
            let mut cur = state.dongle.lock().unwrap();
            let prev = *cur;
            *cur = d;
            if let (Some(mut old), Some(new)) = (prev, d) {
                if old.layer.is_some() && new.layer.is_some() {
                    old.layer = new.layer;
                    old.game = new.game;
                    old.alternate_layout = new.alternate_layout;
                    if old == new { return; }
                }
            }
            prev
        };
        let leaving = prev.is_some_and(|c| c.right) && !d.is_some_and(|c| c.right);
        if d.is_some_and(|r| r.switching_to_ble) {
            switch_started(&app, &state, 2);
            // Don't start a settings read while the keyboard is rebooting.
            return;
        }
        let expected_disconnect = {
            let mut pending = state.pending_switch.lock().unwrap();
            if d.is_some_and(|r| r.right) && pending.is_some_and(|(t, _)| t == 1) {
                *pending = None;
            }
            leaving && pending.is_some_and(|(t, at)| t == 2 && at.elapsed().as_secs() < 12)
        };
        if !expected_disconnect {
            let settings = state.settings.lock().unwrap().clone();
            let slot = d.and_then(|d| state.dongle_slots.lock().unwrap().get(&d.id).copied());
            let notice = dongle_notice(prev, d, slot, &settings).or_else(|| {
                let status = state.status.lock().unwrap();
                // 右手を USB で読んでいるときは、この後の poll_once が知らせる
                if status.device_id == "usb" { return None; }
                detect_dongle_output_osd(prev, d, &status.host_os, &settings)
            });
            if let Some(notice) = notice { show_osd_notice(&app, &state, notice); }
        }
        let (app, state) = (app.clone(), state.clone());
        tauri::async_runtime::spawn(async move {
            // Give BLE a chance to reconnect promptly, then back off. Stop if
            // the keyboard has already switched back to the dongle.
            for delay in [0, 500, 1000, 1500, 2500, 3000, 4000, 4000, 4500] {
                if delay != 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                    if state.dongle.lock().unwrap().is_some_and(|cur| cur.right) { break; }
                }
                let status = poll_once(app.clone(), state.clone()).await;
                if !leaving || !status.link_mode.is_empty() { break; }
            }
        });
    });
}

/// BLE が切断されたら、OS が再接続するのを待って状態を読み直す。購読のやり直しは poll_once の中で行い、
/// 画面側は KeyboardStatus::link_seq の変化を見て Studio へ接続し直す
#[cfg(target_os = "macos")]
fn start_ble_recovery(app: AppHandle, state: Arc<AppState>) {
    use std::time::Duration;
    tauri::async_runtime::spawn(async move {
        loop {
            ble::macos_ble::DISCONNECTED.notified().await;
            let id = state.status.lock().unwrap().device_id.clone();
            if matches!(id.as_str(), "" | "usb" | "dongle") { continue; }
            // 戻るまでは画面を未接続にしない。戻らなければ、定期の状態確認 (30 秒ごと) に任せる
            for delay in [500, 500, 1000, 1500, 2500, 3000, 4000, 4000, 4500] {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                if state.dongle.lock().unwrap().is_some_and(|d| d.right) { break; }
                let devices = tokio::task::spawn_blocking(ble::list_paired_ble_devices).await;
                let back = matches!(devices, Ok(Ok(list)) if list.iter().any(|d| d.id == id));
                if back && poll_once(app.clone(), state.clone()).await.connected { break; }
            }
            // 切断が続くときに、短い間隔で確認を繰り返さない
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    });
}

async fn poll_once(app: AppHandle, state: Arc<AppState>) -> KeyboardStatus {
    let _poll = state.poll_lock.lock().await;
    let filter = state.settings.lock().unwrap().device_name_filter.clone();
    let on_dongle = (*state.dongle.lock().unwrap()).filter(|d| d.right);
    // A scan started on the old route must not overwrite the new connection.
    let route = |d: Option<dongle::DongleState>| d.filter(|d| d.right).map(|d| d.id);
    let route_changed = || route(*state.dongle.lock().unwrap()) != route(on_dongle);
    let mut gather = std::pin::pin!(async {
        let mut status = tokio::task::spawn_blocking(move || {
            usb::poll().unwrap_or_else(|| match on_dongle {
                Some(d) => {
                    let mut st = dongle_status(d);
                    if d.layer.is_some() {
                        st.device_id = "dongle".into();
                        st.layer_notify_available = true;
                        st.game_mode = d.game;
                        st.alternate_layout = d.alternate_layout;
                        st.encoder_live_available = true;
                        st.studio_available = d.studio;
                        if let Ok(bytes) = dongle::request(3, &[]) {
                            st.host_os = ble::parse_host_os_state(&bytes).unwrap_or_default();
                        }
                    }
                    st
                },
                None => ble::poll_keyboard_status(&filter),
            })
        })
            .await
            .unwrap_or_default();

        if route_changed() { return status; }
        ensure_layer_subscription(&app, &state, &mut status).await;
        maybe_auto_sync_host_os(&state, &mut status).await;
        notify_dongle_host_os(&state, &mut status).await;
        status
    });
    // Bluetooth の検索には数秒かかる。途中で接続先が変わったら、結果を待たずに次の読み直しへ譲る
    let mut status = loop {
        match tokio::time::timeout(std::time::Duration::from_millis(50), gather.as_mut()).await {
            Ok(status) => break status,
            Err(_) if route_changed() => return state.status.lock().unwrap().clone(),
            Err(_) => {}
        }
    };
    if route_changed() { return state.status.lock().unwrap().clone(); }
    let dongle_now = *state.dongle.lock().unwrap();
    apply_link(&mut status, dongle_now);
    let registry = status.host_os.dongle.as_ref().and_then(|d| d.slots.as_ref());
    if let (Some(d), Some(slots)) = (dongle_now.filter(|d| d.right), registry.filter(|s| s.active)) {
        let old = state.dongle_slots.lock().unwrap().insert(d.id, slots.current);
        if old != Some(slots.current) {
            let shown = state.active_osd.lock().unwrap().clone();
            let notice = shown.and_then(|n| renumber_dongle_notice(&n, old, slots.current));
            if let Some(notice) = notice { show_osd_notice(&app, &state, notice); }
        }
    }
    if status.link_mode == "ble" && !dongle_now.is_some_and(|d| d.right) {
        let mut pending = state.pending_switch.lock().unwrap();
        if pending.is_some_and(|(t, _)| t == 2) { *pending = None; }
    }

    let cfg = state.settings.lock().unwrap().clone();
    let osd_notice = {
        let mut st_guard = state.status.lock().unwrap();
        let mut notice = None;
        // 同一デバイスが接続維持中の一時的な GATT 読み取り失敗で既存 BT / OS 状態を消さない
        if status.connected && st_guard.connected && st_guard.device_id == status.device_id {
            if !status.transport_bt.available && st_guard.transport_bt.available {
                status.transport_bt = st_guard.transport_bt.clone();
            }
            if !status.host_os.available && st_guard.host_os.available {
                status.host_os = st_guard.host_os.clone();
            }
            notice = detect_transport_bt_osd(
                &st_guard.transport_bt,
                &status.transport_bt,
                &status.host_os,
                &cfg,
            );
        }
        *st_guard = status.clone();
        notice
    };
    let osd_notice = {
        let mut last = state.last_link.lock().unwrap();
        let notice = detect_link_osd(&last, &status, &cfg).or(osd_notice);
        if !status.link_mode.is_empty() {
            *last = status.link_mode.clone();
        }
        notice
    };

    if status.left_battery.is_some() || status.right_battery.is_some() {
        let mut hist = state.history.lock().unwrap();
        hist.push_back(BatteryHistoryPoint {
            timestamp_sec: status.updated_at,
            left: status.left_battery,
            right: status.right_battery,
        });
        while hist.len() > MAX_HISTORY {
            hist.pop_front();
        }
    }

    sync_widget_and_emit(&app, &state);
    if let Some(notice) = osd_notice {
        show_osd_notice(&app, &state, notice);
    }
    status
}

// ---------- Tauri Commands ----------

#[tauri::command]
async fn keyboard_library(
    state: State<'_, Arc<AppState>>, device_id: String, data: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    {
        let status = state.status.lock().unwrap();
        if !status.connected || device_id.is_empty() || status.device_id != device_id {
            return Err("接続先が変わりました".into());
        }
    }
    #[cfg(windows)]
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        #[cfg(windows)]
        let guard = state.layer_sub.blocking_lock();
        ble::library_io(
            &device_id, data,
            #[cfg(windows)]
            guard.as_ref(),
        )
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> AppSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    new_settings: AppSettings,
) -> Result<AppSettings, String> {
    let was_on = state.settings.lock().unwrap().auto_sync_host_os;
    let applied = apply_settings(&app, &state, |cfg| *cfg = new_settings)?;
    if !was_on && applied.auto_sync_host_os {
        let state = state.inner().clone();
        tauri::async_runtime::spawn(async move {
            poll_once(app, state).await;
        });
    }
    Ok(applied)
}

fn apply_settings(
    app: &AppHandle,
    state: &AppState,
    change: impl FnOnce(&mut AppSettings),
) -> Result<AppSettings, String> {
    let mut guard = state.settings.lock().unwrap();
    let mut new_settings = guard.clone();
    change(&mut new_settings);
    let changed = guard.auto_start != new_settings.auto_start;
    if changed {
        set_autostart(new_settings.auto_start)?;
    }
    if let Err(err) = save_settings(&new_settings) {
        if changed {
            set_autostart(guard.auto_start)?;
        }
        return Err(err);
    }
    *guard = new_settings.clone();
    drop(guard);
    sync_widget_and_emit(app, state);
    Ok(new_settings)
}

#[tauri::command]
fn get_keyboard_status(state: State<'_, Arc<AppState>>) -> KeyboardStatus {
    state.status.lock().unwrap().clone()
}

#[tauri::command]
fn get_battery_history(state: State<'_, Arc<AppState>>) -> Vec<BatteryHistoryPoint> {
    state.history.lock().unwrap().iter().cloned().collect()
}

#[tauri::command]
async fn refresh_keyboard_status(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<KeyboardStatus, String> {
    Ok(poll_once(app, state.inner().clone()).await)
}

#[tauri::command]
async fn list_ble_devices() -> Result<Vec<BleDeviceInfo>, String> {
    tokio::task::spawn_blocking(ble::list_paired_ble_devices)
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

/// 制御コマンド (layer_gatt.c の 7d2e0003) を、いまの接続先へ送る
async fn send_control(state: &Arc<AppState>, dev_id: String, payload: Vec<u8>) -> Result<(), String> {
    if matches!(dev_id.as_str(), "usb" | "dongle") {
        return tokio::task::spawn_blocking(move || live_request(&dev_id, 1, &payload).map(|_| ()))
            .await
            .map_err(|e| format!("Control task error: {e}"))?;
    }
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先に更新を実行してください。".into());
    }

    // 既存購読ハンドルが開いていればそれを再利用して制御コマンドを送る
    #[cfg(any(windows, target_os = "macos"))]
    {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref().filter(|s| s.device_id == dev_id) {
            if sub.send_control(&payload).is_ok() {
                return Ok(());
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = state;
    tokio::task::spawn_blocking(move || ble::send_m2r_control(&dev_id, &payload))
        .await
        .map_err(|e| format!("Control task error: {e}"))?
}

async fn send_control_and_refresh(
    app: AppHandle,
    state: Arc<AppState>,
    opcode: u8,
    arg: u8,
) -> Result<KeyboardStatus, String> {
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if dev_id == "dongle" {
        return Err("Bluetooth の操作には接続の切り替えが必要です".into());
    }
    send_control(&state, dev_id, vec![opcode, arg]).await?;

    // キーボード側の遅延実行 (50ms) 完了を待ってから最新状態を取得
    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
    Ok(poll_once(app, state).await)
}

#[tauri::command]
async fn set_output_transport(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
) -> Result<KeyboardStatus, String> {
    let arg = match mode.as_str() {
        "usb" => 0,
        "ble" => 1,
        "toggle" => 2,
        _ => return Err(format!("不正な出力モードです: {mode}")),
    };
    send_control_and_refresh(app, state.inner().clone(), ble::M2R_CMD_SET_OUTPUT, arg).await
}

#[tauri::command]
async fn select_bt_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    index: u8,
) -> Result<KeyboardStatus, String> {
    send_control_and_refresh(
        app,
        state.inner().clone(),
        ble::M2R_CMD_SELECT_PROFILE,
        index,
    )
    .await
}

#[tauri::command]
async fn clear_bt_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    index: u8,
) -> Result<KeyboardStatus, String> {
    send_control_and_refresh(
        app,
        state.inner().clone(),
        ble::M2R_CMD_CLEAR_PROFILE,
        index,
    )
    .await
}

#[tauri::command]
async fn clear_all_bt_profiles(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<KeyboardStatus, String> {
    send_control_and_refresh(app, state.inner().clone(), ble::M2R_CMD_CLEAR_ALL, 0).await
}

// ---------- M2R Host OS Profile BLE Commands ----------

async fn write_host_os_and_refresh(
    app: AppHandle,
    state: Arc<AppState>,
    payload: Vec<u8>,
) -> Result<KeyboardStatus, String> {
    let dev_id = state.status.lock().unwrap().device_id.clone();
    write_host_os_payload_for_device(&state, &dev_id, payload).await?;
    let fresh_ho = read_host_os_for_device(&state, &dev_id).await?;
    let next_status = {
        let mut st = state.status.lock().unwrap();
        st.host_os = fresh_ho;
        st.clone()
    };
    sync_widget_and_emit(&app, &state);
    Ok(next_status)
}

#[tauri::command]
async fn set_bt_profile_host_os(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    slot: u8,
    os: String,
) -> Result<KeyboardStatus, String> {
    let code = ble::host_os_slot_str_to_code(&os)?;
    let pkt = ble::encode_host_os_set_bt_slot(slot, code).to_vec();
    write_host_os_and_refresh(app, state.inner().clone(), pkt).await
}

#[tauri::command]
async fn set_usb_host_os(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    os: String,
) -> Result<KeyboardStatus, String> {
    let code = ble::host_os_slot_str_to_code(&os)?;
    let pkt = ble::encode_host_os_set_usb(code).to_vec();
    write_host_os_and_refresh(app, state.inner().clone(), pkt).await
}

#[tauri::command]
async fn set_dongle_host_os(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    os: String,
) -> Result<KeyboardStatus, String> {
    let code = ble::host_os_slot_str_to_code(&os)?;
    let pkt = ble::encode_host_os_set_dongle(code).to_vec();
    write_host_os_and_refresh(app, state.inner().clone(), pkt).await
}

#[tauri::command]
async fn set_mac_invert_scroll(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<KeyboardStatus, String> {
    let pkt = ble::encode_host_os_set_flags(enabled).to_vec();
    write_host_os_and_refresh(app, state.inner().clone(), pkt).await
}

// ---------- M2R Rotary Encoder BLE Live Control Commands ----------

async fn write_encoder_payload(state: &Arc<AppState>, payload: Vec<u8>) -> Result<(), String> {
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if matches!(dev_id.as_str(), "usb" | "dongle") {
        return live_request(&dev_id, 2, &payload).map(|_| ());
    }
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先にバッテリー更新を実行してください。".into());
    }

    #[cfg(any(windows, target_os = "macos"))]
    let sent_via_sub = {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref() {
            if sub.device_id == dev_id && sub.has_encoder() {
                Some(sub.write_encoder_cmd(&payload))
            } else {
                None
            }
        } else {
            None
        }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let sent_via_sub: Option<Result<(), String>> = None;

    match sent_via_sub {
        Some(Ok(())) => Ok(()),
        _ => {
            let p = payload.clone();
            tokio::task::spawn_blocking(move || ble::write_m2r_encoder(&dev_id, &p))
                .await
                .map_err(|e| format!("Encoder write task error: {e}"))?
        }
    }
}

async fn read_encoder_live_inner(state: &Arc<AppState>) -> Result<EncoderLiveState, String> {
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if matches!(dev_id.as_str(), "usb" | "dongle") {
        return ble::parse_encoder_live_state(&live_request(&dev_id, 2, &[])?).ok_or("encoder".into());
    }
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先にバッテリー更新を実行してください。".into());
    }

    #[cfg(any(windows, target_os = "macos"))]
    let read_via_sub = {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref() {
            if sub.device_id == dev_id && sub.has_encoder() {
                Some(sub.read_encoder_live())
            } else {
                None
            }
        } else {
            None
        }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let read_via_sub: Option<Result<EncoderLiveState, String>> = None;

    match read_via_sub {
        Some(Ok(st)) => Ok(st),
        _ => tokio::task::spawn_blocking(move || ble::read_m2r_encoder(&dev_id))
            .await
            .map_err(|e| format!("Encoder read task error: {e}"))?,
    }
}

#[tauri::command]
async fn encoder_live_read(state: State<'_, Arc<AppState>>) -> Result<EncoderLiveState, String> {
    read_encoder_live_inner(state.inner()).await
}

#[tauri::command]
async fn set_diagnostics(state: State<'_, Arc<AppState>>, action: u8) -> Result<EncoderLiveState, String> {
    if action > 2 { return Err("不明な計測操作です".into()); }
    write_encoder_payload(state.inner(), vec![0x0c, action]).await?;
    read_encoder_live_inner(state.inner()).await
}

#[tauri::command]
async fn set_hold_timing(
    state: State<'_, Arc<AppState>>, mod_ms: u16, layer_ms: u16, prefer_hold: bool, save: bool,
) -> Result<EncoderLiveState, String> {
    let packet = ble::hold_packet(mod_ms, layer_ms, prefer_hold, save)?;
    write_encoder_payload(state.inner(), packet).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    let actual = live.hold_timing.as_ref().ok_or("右手側のファームウェアを更新してください")?;
    if (actual.mod_ms, actual.layer_ms, actual.prefer_hold) != (mod_ms, layer_ms, prefer_hold)
        || (save && actual.dirty) {
        return Err("長押し判定の変更を確認できませんでした".into());
    }
    Ok(live)
}

#[tauri::command]
async fn set_double_click(
    state: State<'_, Arc<AppState>>, alternate: bool, keys: String,
) -> Result<EncoderLiveState, String> {
    let packet = ble::encode_double_click(alternate, &keys)?;
    write_encoder_payload(state.inner(), packet).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    if live.double_click.as_ref() != Some(&(alternate, keys)) {
        return Err("本体に保存したダブルクリック設定を確認できませんでした".into());
    }
    Ok(live)
}

#[tauri::command]
async fn set_automouse(state: State<'_, Arc<AppState>>, enabled: bool) -> Result<EncoderLiveState, String> {
    write_encoder_payload(state.inner(), vec![5, enabled as u8]).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    if live.automouse.map(|(_, on)| on) != Some(enabled) {
        return Err("オートマウスの保存を確認できません".into());
    }
    Ok(live)
}

#[tauri::command]
async fn encoder_live_set_layer(
    state: State<'_, Arc<AppState>>,
    layer: u8,
    mode: u8,
    invert: bool,
    cw_keycode: u32,
    ccw_keycode: u32,
) -> Result<EncoderLiveState, String> {
    let pkt = ble::encode_encoder_set_layer(layer, mode, invert, cw_keycode, ccw_keycode).to_vec();
    write_encoder_payload(state.inner(), pkt).await?;
    read_encoder_live_inner(state.inner()).await
}

#[tauri::command]
async fn encoder_live_set_speeds(
    state: State<'_, Arc<AppState>>,
    scroll_normal: u16,
    scroll_fast: u16,
) -> Result<EncoderLiveState, String> {
    let pkt = ble::encode_encoder_set_speeds(scroll_normal, scroll_fast).to_vec();
    write_encoder_payload(state.inner(), pkt).await?;
    read_encoder_live_inner(state.inner()).await
}

#[tauri::command]
async fn encoder_live_save(state: State<'_, Arc<AppState>>) -> Result<EncoderLiveState, String> {
    write_encoder_payload(state.inner(), vec![ble::M2R_ENC_CMD_SAVE]).await?;
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    read_encoder_live_inner(state.inner()).await
}

// ---------- Trackball Sensitivity BLE Live Control Commands ----------

fn trackball_of(live: &EncoderLiveState) -> Result<&ble::TrackballLiveState, String> {
    live.trackball.as_ref().ok_or_else(|| {
        "トラックボール感度のライブ変更に未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。"
            .to_string()
    })
}

/// 感度を本体の RAM へ反映し、読み返して一致を確かめる
#[tauri::command]
async fn trackball_live_set(
    state: State<'_, Arc<AppState>>,
    cpi_x: u16,
    cpi_y: u16,
    scroll_mul: u8,
    scroll_div: u8,
) -> Result<EncoderLiveState, String> {
    ble::validate_trackball_values(cpi_x, cpi_y, scroll_mul, scroll_div)?;
    let pkt = ble::encode_trackball_set(cpi_x, cpi_y, scroll_mul, scroll_div).to_vec();
    write_encoder_payload(state.inner(), pkt).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    let tb = trackball_of(&live)?;
    if (tb.cpi_x, tb.cpi_y, tb.scroll_mul, tb.scroll_div) != (cpi_x, cpi_y, scroll_mul, scroll_div) {
        return Err("トラックボール感度の反映を本体で確認できません。".into());
    }
    Ok(live)
}

fn precision_of(live: &EncoderLiveState) -> Result<&ble::TrackballPrecision, String> {
    live.trackball
        .as_ref()
        .and_then(|tb| tb.precision.as_ref())
        .ok_or_else(|| {
            "精密モードと動き出しの速さに未対応のファームウェアです。最新ファームウェア（右）を書き込んでください。"
                .to_string()
        })
}

/// 精密モード (対象レイヤーと倍率) を本体の RAM へ反映し、読み返して一致を確かめる。
/// layer_mask の bit n はレイヤー id n (ZMK Studio の id。並び順の番号ではない)
#[tauri::command]
async fn trackball_live_set_precision(
    state: State<'_, Arc<AppState>>,
    percent: u8,
    layer_mask: u32,
) -> Result<EncoderLiveState, String> {
    ble::validate_trackball_precision(percent, layer_mask)?;
    let pkt = ble::encode_trackball_precision(percent, layer_mask).to_vec();
    write_encoder_payload(state.inner(), pkt).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    let p = precision_of(&live)?;
    if (p.percent, p.layer_mask) != (percent, layer_mask) {
        return Err("精密モードの反映を本体で確認できません。".into());
    }
    Ok(live)
}

/// 動き出しの速さ (待機中の確認間隔の上限の符号 0〜3) を本体へ反映し、読み返して一致を確かめる
#[tauri::command]
async fn trackball_live_set_idle(
    state: State<'_, Arc<AppState>>,
    idle_code: u8,
) -> Result<EncoderLiveState, String> {
    ble::validate_trackball_idle(idle_code)?;
    let pkt = ble::encode_trackball_idle(idle_code).to_vec();
    write_encoder_payload(state.inner(), pkt).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    if precision_of(&live)?.idle_code != idle_code {
        return Err("動き出しの速さの反映を本体で確認できません。".into());
    }
    Ok(live)
}

/// 現在の感度を本体の NVS へ保存し、未保存の印が消えるまで短い間隔で読み直す
#[tauri::command]
async fn trackball_live_save(state: State<'_, Arc<AppState>>) -> Result<EncoderLiveState, String> {
    write_encoder_payload(state.inner(), vec![ble::M2R_TB_CMD_SAVE]).await?;
    for _ in 0..8 {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let live = read_encoder_live_inner(state.inner()).await?;
        if !trackball_of(&live)?.dirty {
            return Ok(live);
        }
    }
    Err("トラックボール感度の本体への保存を確認できません。".into())
}

/// 上書きを消して、ファームウェアの既定値へ戻す (本体の NVS からも削除)。
/// 精密モード (対象レイヤー 0 件・倍率 50 %) と動き出しの速さ (500 ms) も既定値に戻る
#[tauri::command]
async fn trackball_live_reset(state: State<'_, Arc<AppState>>) -> Result<EncoderLiveState, String> {
    write_encoder_payload(state.inner(), vec![ble::M2R_TB_CMD_RESET]).await?;
    let live = read_encoder_live_inner(state.inner()).await?;
    let tb = trackball_of(&live)?;
    if tb.overridden || tb.dirty {
        return Err("トラックボール感度を既定値へ戻せたか確認できません。".into());
    }
    if let Some(p) = &tb.precision {
        if p.layer_mask != 0 || p.percent != 50 || p.idle_code != 0 {
            return Err("精密モードと動き出しの速さを既定値へ戻せたか確認できません。".into());
        }
    }
    Ok(live)
}

#[tauri::command]
async fn encoder_live_reset(state: State<'_, Arc<AppState>>) -> Result<EncoderLiveState, String> {
    write_encoder_payload(state.inner(), vec![ble::M2R_ENC_CMD_RESET]).await?;
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    read_encoder_live_inner(state.inner()).await
}

// ---------- ZMK Studio RPC Commands ----------

#[tauri::command]
async fn studio_connect(
    state: State<'_, Arc<AppState>>,
    device_id: Option<String>,
) -> Result<StudioSnapshot, String> {
    let (target_id, is_usb_mode) = {
        let st = state.status.lock().unwrap();
        let id = match device_id {
            Some(id) if !id.is_empty() => id,
            _ => st.device_id.clone(),
        };
        let usb = st.transport_bt.available && st.transport_bt.selected_transport == "usb";
        (id, usb)
    };
    if target_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先にバッテリー更新を実行してください。".into());
    }
    if target_id == "usb" && !is_usb_mode {
        return Err("キーボードの出力を USB に切り替えてください".into());
    }
    if target_id != "usb" && is_usb_mode {
        return Err("現在は USB 出力モードのため、Bluetooth では本体に接続できません。出力先を BLE へ切り替えてから接続してください。".into());
    }

    #[cfg(any(windows, target_os = "macos"))]
    {
        // 古いセッションを先に閉じて CCCD / イベント購読の競合を防ぐ
        {
            let mut guard = state.studio.lock().await;
            *guard = None;
        }
        let id_clone = target_id.clone();
        let mut session = tokio::task::spawn_blocking(move || studio::StudioSession::connect(&id_clone))
            .await
            .map_err(|e| format!("Studio connect task error: {e}"))??;
        let snap = session.fetch_snapshot().await?;
        let mut guard = state.studio.lock().await;
        *guard = Some(session);
        Ok(snap)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("本体の直接編集は、このプラットフォームに未対応です。".into())
    }
}

#[tauri::command]
async fn studio_refresh(state: State<'_, Arc<AppState>>) -> Result<StudioSnapshot, String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard
            .as_mut()
            .ok_or_else(|| "本体に接続されていません。".to_string())?;
        session.fetch_snapshot().await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = state;
        Err("Unsupported platform".into())
    }
}

#[tauri::command]
async fn studio_set_binding(
    state: State<'_, Arc<AppState>>,
    layer_id: u32,
    key_position: i32,
    binding: StudioBinding,
) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard
            .as_mut()
            .ok_or_else(|| "本体に接続されていません。".to_string())?;
        session.set_binding(layer_id, key_position, &binding).await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (state, layer_id, key_position, binding);
        Err("Unsupported platform".into())
    }
}

#[tauri::command]
async fn studio_edit_layers(
    state: State<'_, Arc<AppState>>,
    ids: Vec<u32>,
    edits: Vec<studio::LayerEdit>,
) -> Result<(Vec<studio::StudioLayer>, u32), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard.as_mut().ok_or("本体に接続してください")?;
        session.edit_layers(ids, edits).await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (state, ids, edits);
        Err("Unsupported platform".into())
    }
}

#[tauri::command]
async fn studio_save(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard
            .as_mut()
            .ok_or_else(|| "本体に接続されていません。".to_string())?;
        session.save_changes().await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = state;
        Err("Unsupported platform".into())
    }
}

#[tauri::command]
async fn studio_discard(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard
            .as_mut()
            .ok_or_else(|| "本体に接続されていません。".to_string())?;
        session.discard_changes().await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = state;
        Err("Unsupported platform".into())
    }
}

// ---------- zmk-config & Flasher Commands ----------

#[tauri::command]
fn load_zmk_config(state: State<'_, Arc<AppState>>) -> Result<ZmkConfigBundle, String> {
    let mut root = PathBuf::from(state.settings.lock().unwrap().zmk_config_path.clone());
    if root.as_os_str().is_empty() {
        if let Some(default_dir) = settings::ensure_default_zmk_config() {
            root = default_dir.clone();
            let mut guard = state.settings.lock().unwrap();
            guard.zmk_config_path = default_dir.to_string_lossy().to_string();
            let _ = save_settings(&guard);
        }
    } else if root == settings::default_zmk_config_dir() && !root.join("build.ps1").exists() {
        settings::ensure_zmk_config_template(&root)?;
    }

    if root.as_os_str().is_empty() || !root.exists() {
        return Err("zmk-config のパスが見つかりません。設定からパスを指定してください。".into());
    }
    zmk_config::load_bundle(&root)
}

#[tauri::command]
fn save_zmk_config(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    bundle: ZmkConfigBundle,
) -> Result<(), String> {
    let root = PathBuf::from(state.settings.lock().unwrap().zmk_config_path.clone());
    if root.as_os_str().is_empty() || !root.exists() {
        return Err("firmware/zmk-config のパスが見つかりません。".into());
    }
    zmk_config::save_bundle(&root, &bundle)?;
    let _ = app.emit("keymap-updated", &bundle.layers);
    let _ = app.emit("macros-updated", &bundle.macros);
    let _ = app.emit("trackball-updated", &bundle.trackball);
    Ok(())
}

#[tauri::command]
fn detect_uf2_drives() -> Vec<Uf2DriveInfo> {
    flasher::detect_uf2_drives()
}

#[tauri::command]
fn list_uf2_artifacts(state: State<'_, Arc<AppState>>) -> Vec<Uf2Artifact> {
    let root = PathBuf::from(state.settings.lock().unwrap().zmk_config_path.clone());
    flasher::list_uf2_artifacts(&root)
}

/// dfu.py を uv で実行するコマンド
fn dfu_command(args: &[&str]) -> tokio::process::Command {
    let uv = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|home| PathBuf::from(home).join(".local/bin").join(if cfg!(windows) { "uv.exe" } else { "uv" }))
        .filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("uv"));
    let mut cmd = tokio::process::Command::new(uv);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.args(["run", "--no-project", "--with", "adafruit-nrfutil==0.5.3.post16",
              "--with", "bleak==1.1.1", "python", "-I", "-X", "utf8", "-c", include_str!("dfu.py")])
        .args(args);
    cmd
}

fn uv_missing(e: std::io::Error) -> String {
    format!("uv を起動できません。インストールと PATH を確認してください ({e})")
}

/// USB シリアル DFU。target がなければ更新先の一覧を返す
#[tauri::command]
async fn dfu(state: State<'_, Arc<AppState>>, target: Option<String>,
             name: Option<String>) -> Result<Vec<String>, String> {
    let mut cmd = dfu_command(&["serial"]);
    if let Some(target) = &target {
        let file = name.filter(|n| matches!(n.as_str(), "m2r_left.uf2" | "m2r_right.uf2"))
            .ok_or("左右の UF2 を選択してください")?;
        let root = PathBuf::from(&state.settings.lock().unwrap().zmk_config_path);
        cmd.arg(target).arg(root.join("out").join(file));
    }
    let out = cmd.output().await.map_err(uv_missing)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("DFU error").into());
    }
    if target.is_some() { return Ok(vec![]); }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

/// 左右のファームウェアを無線で更新する。method は "rf" (2.4GHz ドングル) か "ota" (Bluetooth)。
/// data がなければ out/ の m2r_left.uf2 / m2r_right.uf2 を使う。進み具合は "firmware-progress" で送る
#[tauri::command]
async fn update_firmware(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    method: String,
    side: String,
    data: Option<Vec<u8>>,
    retry: bool,
) -> Result<(), String> {
    let state = state.inner().clone();
    let side_id = ota::side_id(&side)?;
    if !matches!(method.as_str(), "rf" | "ota") {
        return Err(format!("更新方法が不正です: {method}"));
    }
    let raw = match data {
        Some(d) => d,
        None => {
            let root = PathBuf::from(&state.settings.lock().unwrap().zmk_config_path);
            let path = root.join("out").join(format!("m2r_{side}.uf2"));
            std::fs::read(&path).map_err(|e| format!("{} を読めません: {e}", path.display()))?
        }
    };
    let image = ota::parse_uf2(&raw)?;
    ota::check(&image, side_id, method == "rf")?;
    if retry && *state.ota_waiting.lock().unwrap() != Some(side_id) {
        return Err("待ち受け中の本体が分かりません。最初からやり直してください。".into());
    }

    let _update_lock = ota_cli::lock()?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut running = state.update_cancel.lock().unwrap();
        if running.is_some() {
            return Err("ほかの更新が実行中です。".into());
        }
        *running = Some(cancel.clone());
    }
    let mut progress = ota::Tracker::new(&method, &side, {
        let app = app.clone();
        move |p: &ota::Progress| { let _ = app.emit("firmware-progress", p); }
    });
    let result = if method == "rf" {
        let task = tokio::task::spawn_blocking(move || {
            let result = update_over_rf(&image, side_id, &cancel, &mut progress);
            (progress, result)
        }).await;
        match task {
            Ok((p, result)) => { progress = p; result }
            Err(e) => {
                *state.update_cancel.lock().unwrap() = None;
                return Err(format!("更新の処理が異常終了しました: {e}"));
            }
        }
    } else {
        update_over_bluetooth(&state, &raw, side_id, retry, &cancel, &mut progress).await
    };
    *state.update_cancel.lock().unwrap() = None;
    let waiting = *state.ota_waiting.lock().unwrap() == Some(side_id);
    progress.finish(&result, method == "ota" && waiting);
    result
}

#[cfg(any(windows, target_os = "macos"))]
fn update_over_rf<F: FnMut(&ota::Progress)>(
    image: &[u8], side: u8, cancel: &AtomicBool, progress: &mut ota::Tracker<F>,
) -> Result<(), String> {
    progress.update("connect", 0, 0);
    let mut link = ota::Dongle::open(side)?;
    let session = ble::now_unix_sec() as u8;
    ota::update_over_dongle(&mut link, image, side, session, cancel,
                            &mut |phase, done, total| progress.update(phase, done, total))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn update_over_rf<F: FnMut(&ota::Progress)>(
    _: &[u8], _: u8, _: &AtomicBool, _: &mut ota::Tracker<F>,
) -> Result<(), String> {
    Err("ドングル未対応".into())
}

/// dfu.py が標準出力に書く 1 行
#[derive(serde::Deserialize)]
struct DfuLine {
    phase: String,
    #[serde(default)]
    done: u32,
    #[serde(default)]
    total: u32,
    #[serde(default)]
    message: String,
    #[serde(default)]
    waiting: bool,
}

/// 本体を OTA モードで再起動させ、dfu.py で書き込む。どちらを再起動させたかは Console が決めるので、
/// 書き込むファイルを取り違えない
async fn update_over_bluetooth<F: FnMut(&ota::Progress)>(
    state: &Arc<AppState>, raw: &[u8], side: u8, retry: bool, cancel: &AtomicBool,
    progress: &mut ota::Tracker<F>,
) -> Result<(), String> {
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    // 再起動の途中で接続先の表示が変わっても、最初の接続先へ送る
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if !retry && dev_id.is_empty() {
        return Err("キーボードにつながっていません。接続してからやり直してください。".into());
    }
    progress.update("prepare", 0, 0);
    let file = std::env::temp_dir().join(format!("m2r-ota-{}.uf2", std::process::id()));
    std::fs::write(&file, raw).map_err(|e| format!("一時ファイルを書けません: {e}"))?;
    let mut child = dfu_command(&["ota", &file.to_string_lossy(), if retry { "retry" } else { "restart" }])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(uv_missing)?;
    let mut input = child.stdin.take();
    let mut lines = BufReader::new(child.stdout.take().ok_or("dfu.py の出力を読めません")?).lines();
    let mut stderr = child.stderr.take().ok_or("dfu.py の出力を読めません")?;
    let errors = tokio::spawn(async move {
        let mut b = Vec::new();
        let _ = stderr.read_to_end(&mut b).await;
        String::from_utf8_lossy(&b).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string()
    });

    let mut heard = Instant::now();
    let mut result = None;
    while result.is_none() {
        // 初回は uv が部品を取得するので長く待つ。その後の各段階の時間制限は dfu.py にある
        if heard.elapsed() > Duration::from_secs(if progress.now.phase == "prepare" { 300 } else { 120 }) {
            result = Some(Err("更新の処理が応答しません。".to_string()));
            break;
        }
        if cancel.load(Ordering::Relaxed) && progress.now.phase == "prepare" {
            result = Some(Err(ota::CANCELLED.to_string()));
            break;
        }
        if cancel.load(Ordering::Relaxed) && progress.now.cancellable {
            input = None; // 標準入力を閉じると中止する
        }
        let line = match tokio::time::timeout(Duration::from_millis(100), lines.next_line()).await {
            Err(_) => continue,
            Ok(Ok(Some(line))) => line,
            Ok(_) => break,
        };
        heard = Instant::now();
        let Ok(p) = serde_json::from_str::<DfuLine>(&line) else { continue };
        match p.phase.as_str() {
            "done" => {
                *state.ota_waiting.lock().unwrap() = None;
                result = Some(Ok(()));
            }
            "failed" => {
                *state.ota_waiting.lock().unwrap() = p.waiting.then_some(side);
                result = Some(Err(p.message));
            }
            phase => {
                progress.update(phase, p.done, p.total);
                if phase == "reboot" {
                    let mut payload = vec![ble::M2R_CMD_OTA, (side == ota::LEFT) as u8];
                    payload.extend_from_slice(b"OTA!");
                    if let Err(e) = send_control(state, dev_id.clone(), payload).await {
                        result = Some(Err(format!(
                            "{}を更新用に再起動できません。左右の接続を確かめてください。ファームウェアが古い場合は、リセットを 2 回押し、USB で 1 回書き込んでください。({e})",
                            ota::side_name(side))));
                        break;
                    }
                    *state.ota_waiting.lock().unwrap() = Some(side);
                    if let Some(i) = input.as_mut() {
                        let _ = i.write_all(b"go\n").await;
                        let _ = i.flush().await;
                    }
                }
            }
        }
    }
    drop(input);
    if tokio::time::timeout(Duration::from_secs(5), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
    let _ = std::fs::remove_file(&file);
    match result {
        Some(r) => r,
        None => Err(format!("更新の処理が途中で終わりました: {}", errors.await.unwrap_or_default())),
    }
}

#[tauri::command]
fn cancel_update(state: State<'_, Arc<AppState>>) {
    if let Some(cancel) = state.update_cancel.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// BLE モードの左右を、2.4GHz ドングルへの接続に切り替える。再起動してつながるまで待つ
#[tauri::command]
async fn switch_to_dongle(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let state = state.inner().clone();
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if dev_id == "dongle" {
        return Ok(());
    }
    send_control(&state, dev_id, vec![ble::M2R_CMD_USE_DONGLE, 1]).await
        .map_err(|e| format!("Console からは切り替えられません。BT レイヤーの「ドングル 1」などを押してください。({e})"))?;
    for _ in 0..60 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if state.dongle.lock().unwrap().is_some_and(|d| d.right) {
            return Ok(());
        }
    }
    Err("30 秒以内にドングルへつながりませんでした。左右とも Bluetooth でつながっていることと、ドングルとの登録を確かめてください。".into())
}

#[tauri::command]
async fn list_dongles() -> Result<Vec<dongle::DongleDevice>, String> {
    tokio::task::spawn_blocking(dongle::list).await.map_err(|e| e.to_string())?
}

async fn dongle_slot_command(state: &Arc<AppState>, base: u8, slot: u8) -> Result<(), String> {
    if slot >= ble::DONGLE_SLOTS {
        return Err(format!("不正な番号です: {slot}"));
    }
    let dev_id = state.status.lock().unwrap().device_id.clone();
    send_control(state, dev_id, vec![ble::M2R_CMD_USE_DONGLE, base + slot]).await
}

/// 登録済みのドングルに切り替える。Bluetooth で動いていれば、2.4GHz への切り替えを兼ねる
#[tauri::command]
async fn select_dongle(state: State<'_, Arc<AppState>>, slot: u8) -> Result<(), String> {
    dongle_slot_command(state.inner(), ble::DONGLE_SELECT, slot).await
}

/// この PC に挿したドングルを、指定した番号に登録する。右手がつながるまで待つ
#[tauri::command]
async fn register_dongle(state: State<'_, Arc<AppState>>, id: String, slot: u8) -> Result<(), String> {
    let state = state.inner().clone();
    let find = |list: Vec<dongle::DongleDevice>| list.into_iter().find(|d| d.id == id);
    let wait = std::time::Duration::from_millis(300);
    let mut device = find(list_dongles().await?).ok_or("ドングルが見つかりません。挿し直してください")?;
    if !device.pairing {
        if !device.manageable {
            return Err("ドングルのボタンを 3 秒長押しし、青の点滅を確かめてから「登録」を押してください".into());
        }
        let target = id.clone();
        tokio::task::spawn_blocking(move || dongle::command(&target, dongle::CMD_PAIR))
            .await
            .map_err(|e| e.to_string())??;
        for _ in 0..10 {
            tokio::time::sleep(wait).await;
            device = find(list_dongles().await?).unwrap_or(device);
            if device.pairing { break; }
        }
        if !device.pairing {
            return Err("ドングルがペアリングを始めません。挿し直してからやり直してください".into());
        }
    }
    // どれが応答するか決められないので、受付中のドングルを 1 台にしてもらう
    if list_dongles().await?.iter().filter(|d| d.pairing).count() > 1 {
        return Err("ペアリングを受け付けているドングルが複数あります。登録する 1 台だけを挿してください".into());
    }
    dongle_slot_command(&state, ble::DONGLE_ADD, slot).await?;
    // 2.4GHz の間は約 20 秒、Bluetooth からは再起動の時間も加えて待つ
    // 一時的につながっただけで元に戻ることがあるので、3 秒続いたら完了とする
    let mut up = 0;
    for _ in 0..150 {
        tokio::time::sleep(wait).await;
        up = if find(list_dongles().await?).is_some_and(|d| d.paired && d.right) { up + 1 } else { 0 };
        if up >= 10 {
            return Ok(());
        }
    }
    Err("ドングルを登録できませんでした。キーボードをドングルの近くに置いてやり直してください".into())
}

/// 番号の登録を本体から消す。`id` のドングルがこの PC にあれば、ドングルの鍵も消す
#[tauri::command]
async fn forget_dongle(state: State<'_, Arc<AppState>>, slot: u8, id: Option<String>) -> Result<(), String> {
    dongle_slot_command(state.inner(), ble::DONGLE_REMOVE, slot).await?;
    if let Some(id) = id {
        tokio::task::spawn_blocking(move || dongle::command(&id, dongle::CMD_FORGET))
            .await
            .map_err(|e| e.to_string())??;
    }
    Ok(())
}

#[tauri::command]
async fn flash_uf2_file(
    state: State<'_, Arc<AppState>>,
    uf2_name: String,
    drive_root: String,
) -> Result<String, String> {
    let root = PathBuf::from(state.settings.lock().unwrap().zmk_config_path.clone());
    tokio::task::spawn_blocking(move || flasher::flash_uf2(&root, &uf2_name, &drive_root))
        .await
        .map_err(|e| format!("Flash task error: {e}"))?
}

#[tauri::command]
async fn build_firmware(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    shields: Vec<String>,
) -> Result<(), String> {
    {
        let mut b = state.building.lock().unwrap();
        if *b {
            return Err("すでにビルドが実行中です。".into());
        }
        *b = true;
    }
    let root = PathBuf::from(state.settings.lock().unwrap().zmk_config_path.clone());
    // ビルド中フラグは、準備に失敗したときも必ず戻す
    let res = async {
        // 設定が変更されていなくても、内蔵モジュールの同期・キーマップの修復・overlay の移行を行う。
        // 失敗したらビルドを始めない。
        let prepare_root = root.clone();
        tokio::task::spawn_blocking(move || zmk_config::prepare_for_build(&prepare_root))
            .await
            .map_err(|e| format!("ビルド前の準備に失敗しました: {e}"))?
            .map_err(|e| format!("ビルド前の準備に失敗したため、ビルドを開始しません: {e}"))?;
        flasher::run_build(app, root, shields).await
    }
    .await;
    *state.building.lock().unwrap() = false;
    res
}

// ---------- App Self-Update (GitHub Releases) ----------

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
async fn check_app_update(app: AppHandle) -> Result<AppUpdateInfo, String> {
    updater::check_app_update(&app).await
}

#[tauri::command]
async fn install_app_update(app: AppHandle, version: String) -> Result<(), String> {
    updater::install(&app, &version).await
}

#[tauri::command]
fn open_release_page(url: String) -> Result<(), String> {
    let allowed = format!("https://github.com/{}/", updater::GITHUB_REPO);
    if !url.starts_with(&allowed) {
        return Err("許可されていない URL です。".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("ブラウザの起動に失敗しました: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("ブラウザの起動に失敗しました: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = url;
        Err("Unsupported platform".into())
    }
}

#[cfg(windows)]
struct SingleInstanceGuard(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// 多重起動を防ぎ、既に起動中なら既存ウィンドウを前面へ出す（Windows のみ）
#[cfg(windows)]
fn acquire_single_instance(is_autostart: bool) -> Option<SingleInstanceGuard> {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\M2RConsoleSingleInstance")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            if !is_autostart {
                if let Ok(hwnd) = FindWindowW(None, w!("M2R Console")) {
                    if !hwnd.0.is_null() {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

#[cfg(target_os = "macos")]
fn macos_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    // Tauri の標準メニューでは先頭がアプリメニューで、末尾が「終了」です。
    // ⌘Q だけを変更し、OS やアップデーターからの終了要求はそのまま処理します。
    let items = menu.items()?;
    if let Some(submenu) = items.first().and_then(|item| item.as_submenu()) {
        let entries = submenu.items()?;
        if let Some(quit) = entries.last().and_then(|item| item.as_predefined_menuitem()) {
            submenu.remove(quit)?;
            submenu.append(&MenuItem::with_id(
                app,
                "close-main",
                "M2R Console を閉じる",
                true,
                Some("Cmd+Q"),
            )?)?;
        }
    }
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("ota")) {
        if let Err(message) = ota_cli::run(args.collect()) {
            eprintln!("{message}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    let is_autostart = std::env::args().any(|a| a == "--autostart");
    #[cfg(windows)]
    let _single_instance = match acquire_single_instance(is_autostart) {
        Some(guard) => guard,
        None => return,
    };

    let initial_settings = load_settings();
    let app_state = Arc::new(AppState {
        settings: Mutex::new(initial_settings.clone()),
        status: Mutex::new(KeyboardStatus::default()),
        history: Mutex::new(VecDeque::with_capacity(MAX_HISTORY)),
        #[cfg(any(windows, target_os = "macos"))]
        studio: tokio::sync::Mutex::new(None),
        #[cfg(any(windows, target_os = "macos"))]
        layer_sub: tokio::sync::Mutex::new(None),
        active_layer: Mutex::new(0),
        building: Mutex::new(false),
        poll_lock: tokio::sync::Mutex::new(()),
        osd_seq: AtomicU64::new(0),
        active_osd: Mutex::new(None),
        dongle: Mutex::new(None),
        dongle_slots: Mutex::new(HashMap::new()),
        last_link: Mutex::new(String::new()),
        pending_switch: Mutex::new(None),
        update_cancel: Mutex::new(None),
        ota_waiting: Mutex::new(None),
    });

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(macos_menu).on_menu_event(|app, event| {
        if event.id().as_ref() == "close-main" {
            if let Some(window) = app.get_webview_window("main") {
                // ⌘W と同じ CloseRequested で、現在の常駐設定を参照します。
                if let Err(err) = window.close() {
                    eprintln!("メイン画面を閉じられませんでした: {err}");
                }
            }
        }
    });
    let app = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_state.clone())
        .setup(move |app| {
            let handle = app.handle().clone();
            configure_osd_window(&handle);
            #[cfg(target_os = "macos")]
            macos_hud::start(&handle);

            // システムトレイ / macOS メニューバー構築
            let item_open = MenuItem::with_id(app, "open", "M2R Console を開く", true, None::<&str>)?;
            let item_hud =
                MenuItem::with_id(app, "hud", "キーマップ HUD 表示 (ホイール押下)", true, None::<&str>)?;
            let item_refresh =
                MenuItem::with_id(app, "refresh", "バッテリーを今すぐ更新", true, None::<&str>)?;
            let item_quit = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
            let item_settings = MenuItem::with_id(app, "settings", "一般設定を開く", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&item_open, &item_settings, &item_hud, &item_refresh, &item_quit])?;

            let st_tray = app_state.clone();
            let initial_tray_light = is_taskbar_light();
            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .icon(tray_icon_for_theme(initial_tray_light))
                .tooltip("M2R Console")
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
                    "settings" => show_settings(app),
                    "hud" => toggle_hud_window(app),
                    "refresh" => {
                        let a = app.clone();
                        let s = st_tray.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = poll_once(a, s).await;
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                });

            #[cfg(target_os = "macos")]
            {
                let initial_title = widget::format_menubar_title(&WidgetRenderState::from_parts(
                    &initial_settings,
                    &KeyboardStatus::default(),
                ));
                tray_builder = tray_builder
                    .icon_as_template(true)
                    .title(initial_title)
                    .show_menu_on_left_click(true);
            }

            #[cfg(not(target_os = "macos"))]
            {
                tray_builder = tray_builder.on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_main_window(tray.app_handle());
                    }
                });
            }

            let _tray = tray_builder.build(app)?;

            // BatteryHub 方式のネイティブ タスクバーウィジェットを起動
            let h_widget = handle.clone();
            let st_widget = app_state.clone();
            start_taskbar_widget(
                WidgetRenderState::from_parts(&initial_settings, &KeyboardStatus::default()),
                move |action| match action {
                    WidgetAction::ToggleMainWindow => toggle_main_window(&h_widget),
                    WidgetAction::ToggleHudWindow => toggle_hud_window(&h_widget),
                    WidgetAction::RefreshNow => {
                        let a = h_widget.clone();
                        let s = st_widget.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = poll_once(a, s).await;
                        });
                    }
                    WidgetAction::OpenSettings => show_settings(&h_widget),
                    WidgetAction::QuitApp => h_widget.exit(0),
                    action => {
                        let result = apply_settings(&h_widget, &st_widget, |cfg| match action {
                            WidgetAction::ToggleAutoStart => cfg.auto_start = !cfg.auto_start,
                            WidgetAction::ToggleStartHidden => cfg.start_hidden = !cfg.start_hidden,
                            WidgetAction::ToggleCloseToTray => cfg.close_to_tray = !cfg.close_to_tray,
                            WidgetAction::HideWidget => cfg.widget_enabled = false,
                            _ => unreachable!(),
                        });
                        match result {
                            Ok(cfg) => { let _ = h_widget.emit_to("main", "settings-changed", cfg); }
                            Err(err) => {
                                show_settings(&h_widget);
                                let _ = h_widget.emit_to("main", "settings-error", err);
                            }
                        }
                    }
                },
            );

            start_dongle_watch(handle.clone(), app_state.clone());
            #[cfg(target_os = "macos")]
            start_ble_recovery(handle.clone(), app_state.clone());

            // バックグラウンド BLE バッテリー定期ポーリング（併せて OS タスクバーテーマ変化へトレイアイコンを追従）
            let h_poll = handle.clone();
            let st_poll = app_state.clone();
            tauri::async_runtime::spawn(async move {
                let mut last_tray_light = initial_tray_light;
                loop {
                    let cur_tray_light = is_taskbar_light();
                    if cur_tray_light != last_tray_light {
                        if let Some(tray) = h_poll.tray_by_id(TRAY_ID) {
                            let _ = tray.set_icon(Some(tray_icon_for_theme(cur_tray_light)));
                        }
                        last_tray_light = cur_tray_light;
                    }
                    let _ = poll_once(h_poll.clone(), st_poll.clone()).await;
                    let interval = st_poll.settings.lock().unwrap().poll_interval_sec.max(10);
                    tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
                }
            });

            #[cfg(target_os = "macos")]
            if initial_settings.start_hidden {
                set_main_window_dock_visibility(&handle, false);
            }
            if !initial_settings.start_hidden {
                show_main_window(&handle);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "hud" || window.label() == "osd" {
                    api.prevent_close();
                    hide_main_window_raw(window);
                    return;
                }
                let state = window.state::<Arc<AppState>>();
                if state.settings.lock().unwrap().close_to_tray {
                    api.prevent_close();
                    hide_main_window_raw(window);
                    #[cfg(target_os = "macos")]
                    set_main_window_dock_visibility(window.app_handle(), false);
                } else {
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            keyboard_library,
            get_settings,
            update_settings,
            toggle_hud,
            hide_hud,
            get_active_layer,
            get_active_osd,
            broadcast_keymap_preview,
            get_keyboard_status,
            get_battery_history,
            refresh_keyboard_status,
            list_ble_devices,
            set_output_transport,
            select_bt_profile,
            clear_bt_profile,
            clear_all_bt_profiles,
            set_bt_profile_host_os,
            set_usb_host_os,
            set_dongle_host_os,
            set_mac_invert_scroll,
            encoder_live_read,
            set_hold_timing,
            set_diagnostics,
            set_double_click,
            set_automouse,
            encoder_live_set_layer,
            encoder_live_set_speeds,
            encoder_live_save,
            encoder_live_reset,
            trackball_live_set,
            trackball_live_set_precision,
            trackball_live_set_idle,
            trackball_live_save,
            trackball_live_reset,
            select_usb,
            studio_connect,
            studio_refresh,
            studio_set_binding,
            studio_edit_layers,
            studio_save,
            studio_discard,
            load_zmk_config,
            save_zmk_config,
            detect_uf2_drives,
            list_uf2_artifacts,
            flash_uf2_file,
            dfu,
            update_firmware,
            cancel_update,
            switch_to_dongle,
            list_dongles,
            select_dongle,
            register_dongle,
            forget_dongle,
            flasher::check_build_docker,
            build_firmware,
            get_app_version,
            check_app_update,
            install_app_update,
            open_release_page,
        ])
        .build(tauri::generate_context!())
        .expect("error while building M2R Console");

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = event {
            show_main_window(app_handle);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (app_handle, event);
        }
    });
}

#[cfg(test)]
mod link_tests {
    use super::*;

    const ON: dongle::DongleState = dongle::DongleState {
        id: 1,
        left: true,
        right: true,
        paired: true,
        left_battery: Some(90),
        right_battery: Some(80),
        layer: None,
        game: false,
        alternate_layout: false,
        studio: false,
        switching_to_ble: false,
        output: None,
    };

    fn live(selected: &str) -> KeyboardStatus {
        let mut st = KeyboardStatus { connected: true, ..Default::default() };
        st.transport_bt.available = true;
        st.transport_bt.selected_transport = selected.into();
        st
    }

    #[test]
    fn link_mode_follows_dongle_and_output() {
        let mode = |mut st: KeyboardStatus, d| {
            apply_link(&mut st, d);
            st.link_mode
        };
        let off = dongle::DongleState { right: false, ..ON };
        assert_eq!(mode(dongle_status(ON), Some(ON)), "dongle");
        assert_eq!(mode(live("ble"), Some(off)), "ble");
        assert_eq!(mode(live("ble"), None), "ble");
        assert_eq!(mode(live("usb"), Some(ON)), "usb");
        assert_eq!(mode(KeyboardStatus::default(), Some(off)), "");
    }

    #[test]
    fn usb_live_uses_dongle_batteries() {
        let mut st = live("usb");
        apply_link(&mut st, Some(ON));
        assert_eq!((st.left_battery, st.right_battery), (Some(90), Some(80)));
    }

    #[test]
    fn dongle_os_is_notified_only_when_needed() {
        let live = Some(dongle::DongleState { layer: Some(0), ..ON });
        let ho = |notified: &str| HostOsState {
            available: true,
            dongle: Some(ble::DongleHostOs {
                active: true,
                manual: "auto".into(),
                notified: notified.into(),
                guess: "auto".into(),
                last: "macos".into(),
                slots: None,
            }),
            ..Default::default()
        };
        // 右手の再起動や挿し替えで通知が消えた、または前の PC の通知が残っている
        assert_eq!(dongle_os_notice(true, live, &ho("auto"), 1), Some([6, 1]));
        assert_eq!(dongle_os_notice(true, live, &ho("macos"), 1), Some([6, 1]));
        // 通知済み、無効、中継できない、ドングルなし、対応していないファームウェア
        assert_eq!(dongle_os_notice(true, live, &ho("windows"), 1), None);
        assert_eq!(dongle_os_notice(false, live, &ho("auto"), 1), None);
        assert_eq!(dongle_os_notice(true, Some(ON), &ho("auto"), 1), None);
        assert_eq!(dongle_os_notice(true, None, &ho("auto"), 1), None);
        assert_eq!(dongle_os_notice(true, live, &HostOsState::default(), 1), None);
    }

    #[test]
    fn switch_intent_is_not_a_connection_confirmation() {
        assert_eq!(switch_notice(1, "dark".into()).selected_transport, "dongle");
        let ble = switch_notice(2, "light".into());
        assert_eq!(ble.selected_transport, "ble");
        assert_eq!(ble.state_label, "切り替え中");
        assert_eq!(switch_notice(0, "dark".into()).state_label, "中止");
    }

    #[test]
    fn dongle_osd_announces_startup_progress_and_reconnection() {
        let cfg = AppSettings::default();
        let idle = dongle::DongleState { left: false, right: false, ..ON };
        let right = dongle::DongleState { left: false, ..ON };
        let label = |a, b| dongle_notice(a, b, None, &cfg).unwrap().state_label;
        assert_eq!(label(None, Some(idle)), "待機中");
        assert_eq!(label(None, Some(ON)), "接続中");
        assert_eq!(label(Some(idle), Some(right)), "右のみ");
        assert_eq!(label(Some(right), Some(ON)), "接続中");
        assert_eq!(label(Some(ON), Some(idle)), "確認中");
        let left = dongle::DongleState { right: false, ..ON };
        assert_eq!(label(Some(idle), Some(left)), "左のみ");
        assert_eq!(label(Some(ON), Some(left)), "確認中");
        assert!(dongle_notice(Some(left), Some(idle), None, &cfg).is_none());
        assert_eq!(label(Some(idle), Some(ON)), "接続中");
        assert!(dongle_notice(Some(ON), Some(dongle::DongleState {
            left_battery: Some(5), layer: Some(3), game: true, ..ON
        }), None, &cfg).is_none());
        assert!(dongle_notice(Some(idle), None, None, &cfg).is_none());
        // 同じ状態でも、別のドングルへ移ったら番号を付けて知らせる
        let moved = dongle_notice(Some(ON), Some(dongle::DongleState { id: 2, ..ON }), Some(1), &cfg).unwrap();
        assert_eq!(moved.title, "ドングル 2 接続完了");
        let unknown = dongle_notice(Some(idle), Some(right), None, &cfg).unwrap();
        assert_eq!(unknown.title, "ドングル接続中");
        let known = renumber_dongle_notice(&unknown, None, 0).unwrap();
        assert_eq!((known.title.as_str(), known.subtitle.as_str()), ("ドングル 1 接続中", unknown.subtitle.as_str()));
        assert_eq!(renumber_dongle_notice(&known, Some(0), 2).unwrap().title, "ドングル 3 接続中");
        assert!(renumber_dongle_notice(&switch_notice(1, "dark".into()), None, 0).is_none());
    }

    #[test]
    fn dongle_output_osd_follows_preference() {
        let cfg = AppSettings::default();
        let on = |o| Some(dongle::DongleState { output: o, ..ON });
        let title = |a, b| {
            detect_dongle_output_osd(on(a), on(b), &HostOsState::default(), &cfg).map(|n| n.title)
        };
        let (radio, waiting, usb) = (Some((false, false)), Some((false, true)), Some((true, true)));
        assert_eq!(title(radio, usb).unwrap(), "USB 出力");
        assert_eq!(title(usb, radio).unwrap(), "ドングル出力");
        assert_eq!(title(radio, waiting).unwrap(), "USB 優先（未接続）");
        assert_eq!(title(waiting, usb).unwrap(), "USB 出力"); // ケーブルを挿した
        assert_eq!(title(usb, usb), None);
        assert_eq!(title(Some((true, false)), radio), None); // 再接続の直後
        assert_eq!(title(None, usb), None); // 起動直後
        assert!(detect_dongle_output_osd(None, on(usb), &HostOsState::default(), &cfg).is_none());
    }

    #[test]
    fn osd_only_when_dongle_is_involved() {
        let cfg = AppSettings::default();
        let mut st = dongle_status(ON);
        apply_link(&mut st, Some(ON));
        assert!(detect_link_osd("", &st, &cfg).is_none());
        assert!(detect_link_osd("dongle", &st, &cfg).is_none());
        assert!(detect_link_osd("ble", &st, &cfg).is_none()); // already announced by HID
        let mut ble = live("ble");
        apply_link(&mut ble, None);
        assert!(detect_link_osd("usb", &ble, &cfg).is_none());
        let mut named = cfg;
        named.bt_profile_labels.insert("0".into(), "作業用PC".into());
        assert_eq!(detect_link_osd("dongle", &ble, &named).unwrap().subtitle, "ドングル → 作業用PC");
    }
}

#[cfg(test)]
mod osd_tests {
    use super::*;
    use crate::ble::BtProfileSlot;

    fn sample_profiles(active: u8) -> Vec<BtProfileSlot> {
        (0..5u8)
            .map(|i| BtProfileSlot {
                index: i,
                paired: i <= 1,
                connected: i == 0,
                active: i == active,
                addr_type: 1,
                address: if i <= 1 {
                    format!("AA:BB:CC:DD:EE:0{i}")
                } else {
                    String::new()
                },
            })
            .collect()
    }

    fn sample_tb(selected: &str, preferred: &str, active: u8) -> TransportBtState {
        TransportBtState {
            available: true,
            selected_transport: selected.to_string(),
            preferred_transport: preferred.to_string(),
            active_profile: active,
            profiles: sample_profiles(active),
        }
    }

    fn sample_host_os() -> HostOsState {
        HostOsState {
            available: true,
            active_os: "windows".to_string(),
            mac_invert_scroll: true,
            usb_os: "windows".to_string(),
            bt_os: vec![
                "windows".into(),
                "macos".into(),
                "auto".into(),
                "auto".into(),
                "auto".into(),
            ],
            dongle: None,
        }
    }

    #[test]
    fn osd_ignores_initial_load_and_unchanged_state() {
        let cfg = AppSettings::default();
        let ho = sample_host_os();
        let unavail = TransportBtState::default();
        let ble0 = sample_tb("ble", "ble", 0);

        assert!(detect_transport_bt_osd(&unavail, &ble0, &ho, &cfg).is_none());
        assert!(detect_transport_bt_osd(&ble0, &ble0, &ho, &cfg).is_none());
    }

    #[test]
    fn osd_detects_usb_and_ble_transport_toggle() {
        let mut cfg = AppSettings::default();
        cfg.bt_profile_labels.insert("0".into(), "Work Win".into());
        let ho = sample_host_os();
        let ble0 = sample_tb("ble", "ble", 0);
        let usb0 = sample_tb("usb", "usb", 0);

        let to_usb = detect_transport_bt_osd(&ble0, &usb0, &ho, &cfg).expect("usb notice");
        assert_eq!(to_usb.kind, "usb");
        assert_eq!(to_usb.title, "USB 出力");
        assert_eq!(to_usb.os_label.as_deref(), Some("Windows"));

        let to_ble = detect_transport_bt_osd(&usb0, &ble0, &ho, &cfg).expect("ble notice");
        assert_eq!(to_ble.kind, "ble");
        assert_eq!(to_ble.title, "Bluetooth · Work Win");
        assert_eq!(to_ble.subtitle, "BT #1 へ切替");
        assert_eq!(to_ble.state_kind, "connected");
        assert_eq!(to_ble.os_label.as_deref(), Some("Windows"));
    }

    #[test]
    fn osd_label_ignores_bt_slots_on_dongle() {
        let mut ho = sample_host_os();
        ho.dongle = Some(ble::DongleHostOs {
            active: true,
            manual: "auto".into(),
            notified: "auto".into(),
            guess: "auto".into(),
            last: "macos".into(),
            slots: None,
        });
        let label = |ho: &HostOsState, tr| resolve_osd_os_label(&sample_tb(tr, tr, 0), ho);
        assert_eq!(label(&ho, "ble").as_deref(), Some("macOS"));
        assert_eq!(label(&ho, "usb").as_deref(), Some("Windows"));
        let (usb, ble) = (sample_tb("usb", "usb", 0), sample_tb("ble", "ble", 0));
        let back = detect_transport_bt_osd(&usb, &ble, &ho, &AppSettings::default()).unwrap();
        assert_eq!((back.kind.as_str(), back.title.as_str()), ("dongle", "ドングル出力"));
        ho.dongle.as_mut().unwrap().manual = "windows".into();
        assert_eq!(label(&ho, "ble").as_deref(), Some("Windows"));
        ho.dongle.as_mut().unwrap().active = false;
        assert_eq!(label(&ho, "ble").as_deref(), Some("Windows"));
    }

    #[test]
    fn osd_detects_bt_profile_switch_with_memo_and_usb_hint() {
        let mut cfg = AppSettings::default();
        cfg.bt_profile_labels.insert("1".into(), "MacBook".into());
        let ho = sample_host_os();

        let ble0 = sample_tb("ble", "ble", 0);
        let ble1 = sample_tb("ble", "ble", 1);
        let switched = detect_transport_bt_osd(&ble0, &ble1, &ho, &cfg).expect("bt1 notice");
        assert_eq!(switched.kind, "bt-profile");
        assert_eq!(switched.title, "BT #2 · MacBook");
        assert_eq!(switched.state_kind, "paired");
        assert_eq!(switched.os_label.as_deref(), Some("macOS"));
        assert_eq!(switched.profiles.len(), 5);
        assert!(switched.profiles[1].active);

        // USB 出力中に BT スロットだけ変えた場合
        let usb0 = sample_tb("usb", "usb", 0);
        let usb1 = sample_tb("usb", "usb", 1);
        let switched_in_usb =
            detect_transport_bt_osd(&usb0, &usb1, &ho, &cfg).expect("usb-mode bt switch");
        assert_eq!(switched_in_usb.kind, "bt-profile");
        assert_eq!(switched_in_usb.subtitle, "USB 出力中（BT 待機先を変更）");
    }
}
