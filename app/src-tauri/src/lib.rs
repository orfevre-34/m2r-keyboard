mod ble;
mod flasher;
mod settings;
mod studio;
mod updater;
mod widget;
mod zmk_config;

use ble::{BatteryHistoryPoint, BleDeviceInfo, EncoderLiveState, KeyboardStatus};
use flasher::{Uf2Artifact, Uf2DriveInfo};
use settings::{load_settings, save_settings, set_autostart, AppSettings};
use std::collections::VecDeque;
use std::path::PathBuf;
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

/// OS のタスクバー／メニューバー向けのトレイアイコンを返す
/// macOS は `icon_as_template(true)` 用にボール穴あきシルエットを返し、
/// Windows 等はライト／ダーク共通で視認性の高いマットスレートグレー版を返す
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
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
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

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        #[cfg(windows)]
        let actually_visible = win
            .hwnd()
            .ok()
            .map(|h| unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
                let hwnd = HWND(h.0);
                IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool()
            })
            .unwrap_or_else(|| win.is_visible().unwrap_or(false));
        #[cfg(not(windows))]
        let actually_visible = win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false);

        if actually_visible {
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
            show_main_window(app);
        }
    }
}

fn toggle_hud_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("hud") {
        #[cfg(windows)]
        let actually_visible = win
            .hwnd()
            .ok()
            .map(|h| unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
                IsWindowVisible(HWND(h.0)).as_bool()
            })
            .unwrap_or_else(|| win.is_visible().unwrap_or(false));
        #[cfg(not(windows))]
        let actually_visible = win.is_visible().unwrap_or(false);

        if actually_visible {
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
            let _ = win.center();
            let _ = win.show();
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{
                        SetForegroundWindow, ShowWindow, SW_SHOW,
                    };
                    let h = HWND(hwnd.0);
                    let _ = ShowWindow(h, SW_SHOW);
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
    let _ = app.emit("keyboard-status", &st);
}

async fn ensure_layer_subscription(app: &AppHandle, state: &Arc<AppState>, status: &mut KeyboardStatus) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        if !status.connected || status.device_id.is_empty() {
            let mut guard = state.layer_sub.lock().await;
            *guard = None;
            status.layer_notify_available = false;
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
                move |layer_idx| {
                    *state_layer.active_layer.lock().unwrap() = layer_idx;
                    let _ = app_layer.emit("active-layer", layer_idx);
                },
                move |bytes| {
                    let (updated, need_full_read) = {
                        let mut st = state_status.status.lock().unwrap();
                        ble::apply_transport_bt_notify(&mut st.transport_bt, &bytes)
                    };
                    if updated {
                        sync_widget_and_emit(&app_status, &state_status);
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

async fn write_host_os_payload_for_device(
    state: &Arc<AppState>,
    dev_id: &str,
    payload: Vec<u8>,
) -> Result<(), String> {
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
        "ble" => {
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

async fn poll_once(app: AppHandle, state: Arc<AppState>) -> KeyboardStatus {
    let filter = state.settings.lock().unwrap().device_name_filter.clone();
    let mut status = tokio::task::spawn_blocking(move || ble::poll_keyboard_status(&filter))
        .await
        .unwrap_or_default();

    ensure_layer_subscription(&app, &state, &mut status).await;
    maybe_auto_sync_host_os(&state, &mut status).await;

    {
        let mut st_guard = state.status.lock().unwrap();
        // 同一デバイスが接続維持中の一時的な GATT 読み取り失敗で既存 BT / OS 状態を消さない
        if status.connected && st_guard.connected && st_guard.device_id == status.device_id {
            if !status.transport_bt.available && st_guard.transport_bt.available {
                status.transport_bt = st_guard.transport_bt.clone();
            }
            if !status.host_os.available && st_guard.host_os.available {
                status.host_os = st_guard.host_os.clone();
            }
        }
        *st_guard = status.clone();
    }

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
    status
}

// ---------- Tauri Commands ----------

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
    set_autostart(new_settings.auto_start)?;
    save_settings(&new_settings)?;
    {
        let mut guard = state.settings.lock().unwrap();
        *guard = new_settings.clone();
    }
    sync_widget_and_emit(&app, &state);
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

async fn send_control_and_refresh(
    app: AppHandle,
    state: Arc<AppState>,
    opcode: u8,
    arg: u8,
) -> Result<KeyboardStatus, String> {
    let dev_id = state.status.lock().unwrap().device_id.clone();
    if dev_id.is_empty() {
        return Err("接続先の BLE デバイスが見つかりません。先に更新を実行してください。".into());
    }

    // 既存購読ハンドルが開いていればそれを再利用して制御コマンドを送る
    #[cfg(any(windows, target_os = "macos"))]
    let sent_via_sub = {
        let guard = state.layer_sub.lock().await;
        if let Some(sub) = guard.as_ref() {
            if sub.device_id == dev_id {
                Some(sub.send_control(opcode, arg))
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
        Some(Ok(())) => {}
        _ => {
            tokio::task::spawn_blocking(move || ble::send_m2r_control(&dev_id, opcode, arg))
                .await
                .map_err(|e| format!("Control task error: {e}"))??;
        }
    }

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
    if is_usb_mode {
        return Err("現在は USB 出力モードのため ZMK Studio (BLE) に接続できません。出力先を BLE へ切り替えてから接続してください。".into());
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
        Err("ZMK Studio BLE はこのプラットフォームに未対応です。".into())
    }
}

#[tauri::command]
async fn studio_refresh(state: State<'_, Arc<AppState>>) -> Result<StudioSnapshot, String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let mut guard = state.studio.lock().await;
        let session = guard
            .as_mut()
            .ok_or_else(|| "ZMK Studio に接続されていません。".to_string())?;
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
            .ok_or_else(|| "ZMK Studio に接続されていません。".to_string())?;
        session.set_binding(layer_id, key_position, &binding).await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (state, layer_id, key_position, binding);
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
            .ok_or_else(|| "ZMK Studio に接続されていません。".to_string())?;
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
            .ok_or_else(|| "ZMK Studio に接続されていません。".to_string())?;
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
    let res = flasher::run_build(app, root, shields).await;
    *state.building.lock().unwrap() = false;
    res
}

// ---------- App Self-Update (GitHub Releases) ----------

#[tauri::command]
fn get_app_version() -> String {
    updater::current_version().to_string()
}

#[tauri::command]
async fn check_app_update() -> Result<AppUpdateInfo, String> {
    updater::check_app_update().await
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    installer_url: String,
    installer_name: String,
) -> Result<String, String> {
    let installer_path = updater::download_installer(&installer_url, &installer_name).await?;
    updater::spawn_silent_installer_and_relaunch(&installer_path)?;

    // フロントエンドへ完了応答を返した直後に終了し、ヘルパーが上書きインストール＆再起動する
    let app_exit = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        app_exit.exit(0);
    });

    Ok("インストーラを起動しました。アプリを再起動して更新を適用します。".into())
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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
    });

    let app = tauri::Builder::default()
        .manage(app_state.clone())
        .setup(move |app| {
            let handle = app.handle().clone();

            // システムトレイ / macOS メニューバー構築
            let item_open = MenuItem::with_id(app, "open", "M2R Console を開く", true, None::<&str>)?;
            let item_hud =
                MenuItem::with_id(app, "hud", "キーマップ HUD 表示 (ホイール押下)", true, None::<&str>)?;
            let item_refresh =
                MenuItem::with_id(app, "refresh", "バッテリーを今すぐ更新", true, None::<&str>)?;
            let item_quit = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&item_open, &item_hud, &item_refresh, &item_quit])?;

            let st_tray = app_state.clone();
            let initial_tray_light = is_taskbar_light();
            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .icon(tray_icon_for_theme(initial_tray_light))
                .tooltip("M2R Console")
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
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
                    WidgetAction::HideWidget => {
                        let mut cfg = st_widget.settings.lock().unwrap().clone();
                        cfg.widget_enabled = false;
                        let _ = save_settings(&cfg);
                        *st_widget.settings.lock().unwrap() = cfg;
                        sync_widget_and_emit(&h_widget, &st_widget);
                    }
                    WidgetAction::QuitApp => h_widget.exit(0),
                },
            );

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

            // 通常起動時はメインウィンドウを表示（--autostart 時はトレイ・ウィジェット常駐のみ）
            if !is_autostart {
                show_main_window(&handle);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "hud" {
                    api.prevent_close();
                    hide_main_window_raw(window);
                    return;
                }
                let state = window.state::<Arc<AppState>>();
                if state.settings.lock().unwrap().close_to_tray {
                    api.prevent_close();
                    hide_main_window_raw(window);
                } else {
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            toggle_hud,
            hide_hud,
            get_active_layer,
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
            set_mac_invert_scroll,
            encoder_live_read,
            encoder_live_set_layer,
            encoder_live_set_speeds,
            encoder_live_save,
            encoder_live_reset,
            studio_connect,
            studio_refresh,
            studio_set_binding,
            studio_save,
            studio_discard,
            load_zmk_config,
            save_zmk_config,
            detect_uf2_drives,
            list_uf2_artifacts,
            flash_uf2_file,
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
