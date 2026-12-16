//! BatteryHub と同じ実装方式の Windows タスクバー埋め込みウィジェット。
//! `Shell_TrayWnd` の子ウィンドウ (`WS_CHILD | WS_EX_LAYERED`) として `TrayNotifyWnd` 左隣に配置し、
//! GDI+ の 32bit premultiplied ARGB DIB + `UpdateLayeredWindow` で高 DPI シャープ描画を行う。

use crate::ble::KeyboardStatus;
use crate::settings::AppSettings;
#[cfg(windows)]
use std::sync::{Arc, Mutex};

/// ウィジェットに描画する最小状態スナップショット
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct WidgetRenderState {
    pub enabled: bool,
    pub auto_start: bool,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    pub style: String,       // "pill" | "compact" | "bars"
    pub theme: String,       // "auto" | "light" | "dark"
    pub offset_x: i32,
    pub scale: f32,
    pub connected: bool,
    pub left: Option<u8>,
    pub right: Option<u8>,
}

impl WidgetRenderState {
    pub fn from_parts(settings: &AppSettings, status: &KeyboardStatus) -> Self {
        Self {
            enabled: settings.widget_enabled,
            auto_start: settings.auto_start,
            start_hidden: settings.start_hidden,
            close_to_tray: settings.close_to_tray,
            style: settings.widget_style.clone(),
            theme: settings.widget_theme.clone(),
            offset_x: settings.widget_offset_x,
            scale: settings.widget_scale.clamp(0.8, 1.2),
            connected: status.connected,
            left: status.left_battery,
            right: status.right_battery,
        }
    }
}

/// macOS メニューバー (`NSStatusItem` タイトル) 用のバッテリー表示文字列を生成する
#[cfg(any(target_os = "macos", test))]
pub fn format_menubar_title(state: &WidgetRenderState) -> String {
    if !state.enabled {
        return String::new();
    }
    let l = state
        .left
        .map(|v| v.to_string())
        .unwrap_or_else(|| "--".to_string());
    let r = state
        .right
        .map(|v| v.to_string())
        .unwrap_or_else(|| "--".to_string());
    match state.style.as_str() {
        "compact" => format!("L{l} R{r}"),
        "bars" => {
            let l_pct = state
                .left
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "--".to_string());
            let r_pct = state
                .right
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "--".to_string());
            format!("L {l_pct} · R {r_pct}")
        }
        _ => {
            let l_pct = state
                .left
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "--".to_string());
            let r_pct = state
                .right
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "--".to_string());
            format!("L {l_pct} R {r_pct}")
        }
    }
}

/// ウィジェットからのユーザー操作イベント
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub enum WidgetAction {
    ToggleMainWindow,
    ToggleHudWindow,
    RefreshNow,
    OpenSettings,
    ToggleAutoStart,
    ToggleStartHidden,
    ToggleCloseToTray,
    HideWidget,
    QuitApp,
}

#[cfg(windows)]
mod win_widget {
    use super::*;
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows::Win32::Graphics::GdiPlus::{
        GdipAddPathArc, GdipClosePathFigure, GdipCreateFont, GdipCreateFontFamilyFromName,
        GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
        GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily,
        GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDrawPath,
        GdipDrawString, GdipFillPath, GdipGraphicsClear, GdipSetSmoothingMode,
        GdipSetStringFormatAlign, GdipSetStringFormatLineAlign, GdipSetTextRenderingHint,
        GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, FillModeAlternate, FontStyleBold,
        FontStyleRegular, GpBrush, GpFont, GpFontFamily, GpGraphics, GpPath, GpPen, GpSolidFill,
        GpStringFormat, RectF, SmoothingModeAntiAlias, StringAlignment, StringAlignmentCenter,
        StringAlignmentFar, StringAlignmentNear, StringFormatFlagsNoClip, StringFormatFlagsNoWrap,
        TextRenderingHintAntiAliasGridFit, UnitPixel,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };
    use windows::Win32::UI::Accessibility::{
        SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS, TME_LEAVE,
        TRACKMOUSEEVENT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GetClassNameW, GetCursorPos,
        GetForegroundWindow, GetMessageW, GetWindow, GetWindowRect, KillTimer, LoadCursorW,
        PostMessageW, RegisterClassW, RegisterWindowMessageW, SetCursor, SetForegroundWindow,
        SetTimer, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow,
        CS_HREDRAW, CS_VREDRAW, EVENT_SYSTEM_CAPTUREEND, EVENT_SYSTEM_CAPTURESTART,
        EVENT_SYSTEM_FOREGROUND, GW_HWNDPREV, HTCLIENT, HWND_TOPMOST, IDC_ARROW, MF_CHECKED, MF_SEPARATOR,
        MF_STRING, MSG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_TOPALIGN, ULW_ALPHA, WINDOWPOS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        WM_APP, WM_DESTROY, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER,
        WM_WINDOWPOSCHANGING, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_HOTKEY: u32 = 0x0312;
    const HOTKEY_ID_HUD_F24: i32 = 1;
    const VK_F24: u32 = 0x87;
    const WM_WIDGET_UPDATE: u32 = WM_APP + 101;
    const WM_WIDGET_RAISE: u32 = WM_APP + 102;
    const TIMER_REPOSITION: usize = 1;
    const TIMER_ZORDER: usize = 2;
    const TIMER_RAISE_FOLLOWUP: usize = 3;
    const MENU_SETTINGS: usize = 1006;
    const MENU_AUTO_START: usize = 1007;
    const MENU_START_HIDDEN: usize = 1008;
    const MENU_CLOSE_TO_TRAY: usize = 1009;
    const MENU_OPEN: usize = 1001;
    const MENU_HUD: usize = 1005;
    const MENU_REFRESH: usize = 1002;
    const MENU_HIDE: usize = 1003;
    const MENU_QUIT: usize = 1004;

    struct SharedWidget {
        state: Mutex<WidgetRenderState>,
        hwnd: Mutex<isize>,
        hovered: Mutex<bool>,
        taskbar_created_msg: Mutex<u32>,
        followup_remaining: Mutex<u8>,
        callback: Box<dyn Fn(WidgetAction) + Send + Sync>,
    }

    static SHARED: OnceLock<Arc<SharedWidget>> = OnceLock::new();

    /// Windows のタスクバーがライトテーマか判定する (SystemUsesLightTheme)
    pub(super) fn is_windows_taskbar_light() -> bool {
        let mut value: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut value as *mut u32 as *mut c_void),
                Some(&mut size),
            )
        };
        status.is_ok() && value != 0
    }

    fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    /// Windows 11 タスクバーに調和する落ち着いたセマンティックカラー
    fn battery_color(pct: Option<u8>, light_bg: bool) -> u32 {
        match pct {
            None => {
                if light_bg {
                    argb(115, 71, 85, 105)
                } else {
                    argb(115, 148, 163, 184)
                }
            }
            Some(p) if p >= 80 => {
                if light_bg {
                    argb(255, 13, 148, 136)
                } else {
                    argb(255, 52, 211, 153)
                }
            }
            Some(p) if p >= 20 => {
                if light_bg {
                    argb(225, 51, 65, 85)
                } else {
                    argb(230, 203, 213, 225)
                }
            }
            Some(_) => {
                if light_bg {
                    argb(255, 220, 38, 38)
                } else {
                    argb(255, 251, 113, 133)
                }
            }
        }
    }

    unsafe fn add_rounded_rect(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let d = (r * 2.0).min(w).min(h).max(0.5);
        let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        let _ = GdipClosePathFigure(path);
    }

    unsafe fn fill_rounded_rect(
        g: *mut GpGraphics,
        color: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        if w <= 0.1 || h <= 0.1 {
            return;
        }
        let mut path: *mut GpPath = std::ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == windows::Win32::Graphics::GdiPlus::Ok {
            add_rounded_rect(path, x, y, w, h, r);
            let mut brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == windows::Win32::Graphics::GdiPlus::Ok {
                let _ = GdipFillPath(g, brush as *mut GpBrush, path);
                let _ = GdipDeleteBrush(brush as *mut GpBrush);
            }
            let _ = GdipDeletePath(path);
        }
    }

    unsafe fn stroke_rounded_rect(
        g: *mut GpGraphics,
        color: u32,
        stroke_w: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        let mut path: *mut GpPath = std::ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) == windows::Win32::Graphics::GdiPlus::Ok {
            add_rounded_rect(path, x, y, w, h, r);
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(color, stroke_w, UnitPixel, &mut pen)
                == windows::Win32::Graphics::GdiPlus::Ok
            {
                let _ = GdipDrawPath(g, pen, path);
                let _ = GdipDeletePen(pen);
            }
            let _ = GdipDeletePath(path);
        }
    }

    /// 精密な横型バッテリーセルアイコン（角丸枠 + プラス端子 + 内側充填バー）を描画
    unsafe fn draw_battery_glyph(
        g: *mut GpGraphics,
        x: f32,
        y: f32,
        sf: f32,
        pct: Option<u8>,
        frame_col: u32,
        fill_col: u32,
    ) {
        let bw = 15.5 * sf;
        let bh = 8.6 * sf;
        let br = 2.1 * sf;
        let stroke = (1.15 * sf).max(1.0);

        // 本体アウトライン
        stroke_rounded_rect(g, frame_col, stroke, x, y, bw, bh, br);

        // 右端のプラス端子
        let cap_w = (1.6 * sf).max(1.2);
        let cap_h = 3.8 * sf;
        fill_rounded_rect(
            g,
            frame_col,
            x + bw + 1.0 * sf,
            y + (bh - cap_h) * 0.5,
            cap_w,
            cap_h,
            cap_w * 0.45,
        );

        // 内側の残量バー
        if let Some(p) = pct {
            let inset = 2.0 * sf;
            let inner_w = (bw - inset * 2.0).max(1.0);
            let inner_h = (bh - inset * 2.0).max(1.0);
            let ratio = (p as f32 / 100.0).clamp(0.12, 1.0);
            fill_rounded_rect(
                g,
                fill_col,
                x + inset,
                y + inset,
                inner_w * ratio,
                inner_h,
                (1.0 * sf).min(inner_h * 0.45),
            );
        }
    }

    unsafe fn draw_text_aligned(
        g: *mut GpGraphics,
        font: *const GpFont,
        brush: *const GpBrush,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        align: StringAlignment,
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let rect = RectF {
            X: x,
            Y: y,
            Width: w,
            Height: h,
        };
        let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
        let flags = StringFormatFlagsNoWrap.0 | StringFormatFlagsNoClip.0;
        let _ = GdipCreateStringFormat(flags, 0, &mut fmt);
        if !fmt.is_null() {
            let _ = GdipSetStringFormatAlign(fmt, align);
            let _ = GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
        }
        let _ = GdipDrawString(
            g,
            PCWSTR(wide.as_ptr()),
            wide.len() as i32,
            font,
            &rect,
            fmt,
            brush,
        );
        if !fmt.is_null() {
            let _ = GdipDeleteStringFormat(fmt);
        }
    }

    /// 指定ウィンドウがタスクバー本体またはその関連ホストウィンドウかを判定する
    unsafe fn is_taskbar_related_window(hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 96];
        let len = GetClassNameW(hwnd, &mut buf);
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "XamlExplorerHostIslandWindow"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "MSTaskSwWClass"
                | "MSTaskListWClass"
                | "TrayNotifyWnd"
        )
    }

    /// 全画面アプリがタスクバー領域まで覆っているか判定する
    unsafe fn is_fullscreen_covering_taskbar(
        taskbar: HWND,
        widget_hwnd: HWND,
        tb_rect: &RECT,
    ) -> bool {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == taskbar || fg == widget_hwnd || is_taskbar_related_window(fg) {
            return false;
        }
        let mut fg_rect = RECT::default();
        if GetWindowRect(fg, &mut fg_rect).is_ok() {
            return fg_rect.left <= tb_rect.left
                && fg_rect.right >= tb_rect.right
                && fg_rect.top <= 0
                && fg_rect.bottom >= tb_rect.bottom;
        }
        false
    }

    /// GDI+ 再描画を行わず、最前面 Z オーダーだけを軽量に復元する
    unsafe fn ensure_topmost(hwnd: HWND, shared: &SharedWidget) {
        let enabled = shared.state.lock().unwrap().enabled;
        if !enabled {
            return;
        }
        let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return;
        };
        if taskbar.0.is_null() {
            return;
        }
        let mut tb_rect = RECT::default();
        if GetWindowRect(taskbar, &mut tb_rect).is_err() {
            return;
        }
        if is_fullscreen_covering_taskbar(taskbar, hwnd, &tb_rect) {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    /// ウィジェットより手前にタスクバー系ウィンドウが来ていれば即座に最前面へ戻す
    unsafe fn check_zorder_and_raise(hwnd: HWND, shared: &SharedWidget) {
        if !shared.state.lock().unwrap().enabled {
            return;
        }
        let mut cur = hwnd;
        for _ in 0..12 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else {
                break;
            };
            if prev.0.is_null() {
                break;
            }
            if is_taskbar_related_window(prev) {
                ensure_topmost(hwnd, shared);
                return;
            }
            cur = prev;
        }
    }

    /// タスクバークリック・フォーカス遷移を検知し、非同期で最前面復元を指示する WinEvent フック
    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd_ev: HWND,
        _id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        let Some(shared) = SHARED.get() else {
            return;
        };
        let raw = *shared.hwnd.lock().unwrap();
        if raw == 0 {
            return;
        }
        let widget_hwnd = HWND(raw as *mut c_void);
        if hwnd_ev == widget_hwnd {
            return;
        }
        if is_taskbar_related_window(hwnd_ev) {
            let _ = PostMessageW(Some(widget_hwnd), WM_WIDGET_RAISE, WPARAM(0), LPARAM(0));
        }
    }

    /// タスクバー内の位置・サイズを計算し、レイヤードビットマップを描画・更新する
    unsafe fn layout_and_paint(hwnd: HWND, shared: &SharedWidget) {
        let state = shared.state.lock().unwrap().clone();
        let hovered = *shared.hovered.lock().unwrap();

        if !state.enabled {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return;
        };
        if taskbar.0.is_null() {
            return;
        }

        let mut tb_rect = RECT::default();
        if GetWindowRect(taskbar, &mut tb_rect).is_err() {
            return;
        }
        let tb_height = (tb_rect.bottom - tb_rect.top).max(32);

        // 全画面アプリ表示中はウィジェットを自動で隠す
        if is_fullscreen_covering_taskbar(taskbar, hwnd, &tb_rect) {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let dpi = GetDpiForWindow(taskbar).max(96) as f32;
        let sf = (dpi / 96.0) * state.scale;

        let base_w: f32 = match state.style.as_str() {
            "compact" => 88.0,
            "bars" => 138.0,
            _ => 114.0, // "pill": 2段マイクロゲージ
        };
        let base_h: f32 = 34.0;
        let width = (base_w * sf).round() as i32;
        let height = ((base_h * sf).round() as i32).min(tb_height - 6).max(26);

        // TrayNotifyWnd の左隣にスクリーン座標で配置（BatteryHub 方式）
        let mut screen_x = tb_rect.right - width - (180.0 * sf) as i32;
        if let Ok(tray) = FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None) {
            if !tray.0.is_null() {
                let mut tray_rect = RECT::default();
                if GetWindowRect(tray, &mut tray_rect).is_ok() {
                    screen_x = tray_rect.left
                        - width
                        - ((state.offset_x as f32) * (dpi / 96.0)).round() as i32;
                }
            }
        }
        let screen_x = screen_x.max(tb_rect.left + 8);
        let screen_y = tb_rect.top + (tb_height - height) / 2;

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            screen_x,
            screen_y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNA);

        // 32bit ARGB DIB を生成して GDI+ で描画
        let mem_dc: HDC = CreateCompatibleDC(None);
        if mem_dc.is_invalid() {
            return;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(hbmp): Result<HBITMAP, _> =
            CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(mem_dc);
            return;
        };

        let old_obj = SelectObject(mem_dc, hbmp.into());

        let light_bg = match state.theme.as_str() {
            "light" => true,
            "dark" => false,
            _ => is_windows_taskbar_light(),
        };

        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateFromHDC(mem_dc, &mut g) == windows::Win32::Graphics::GdiPlus::Ok && !g.is_null() {
            let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            let _ = GdipGraphicsClear(g, 0x00000000);

            let fw = width as f32;
            let fh = height as f32;

            // Windows 11 ネイティブ準拠: 通常時は完全透過 (alpha=1 でヒットテストのみ確保)、
            // ホバー時のみ極薄の Fluent ガラス面が浮かぶ。
            let card_r = (5.0 * sf).min(fh * 0.4);
            if hovered {
                let hover_bg = if light_bg {
                    argb(155, 255, 255, 255)
                } else {
                    argb(24, 255, 255, 255)
                };
                let hover_border = if light_bg {
                    argb(28, 0, 0, 0)
                } else {
                    argb(26, 255, 255, 255)
                };
                fill_rounded_rect(g, hover_bg, 0.5, 0.5, fw - 1.0, fh - 1.0, card_r);
                stroke_rounded_rect(g, hover_border, 1.0, 0.5, 0.5, fw - 1.0, fh - 1.0, card_r);
            } else {
                fill_rounded_rect(g, argb(1, 0, 0, 0), 0.5, 0.5, fw - 1.0, fh - 1.0, card_r);
            }

            let ink_alpha = if state.connected { 245 } else { 155 };
            let muted_alpha = if state.connected { 165 } else { 115 };
            let ink_primary = if light_bg {
                argb(ink_alpha, 20, 24, 31)
            } else {
                argb(ink_alpha, 244, 246, 250)
            };
            let ink_muted = if light_bg {
                argb(muted_alpha, 65, 74, 90)
            } else {
                argb(muted_alpha, 180, 190, 206)
            };
            let track_col = if light_bg {
                argb(34, 15, 23, 42)
            } else {
                argb(36, 255, 255, 255)
            };
            let frame_col = if light_bg {
                argb(165, 51, 65, 85)
            } else {
                argb(175, 203, 213, 225)
            };

            // Windows 11 標準フォント (Segoe UI Variable Small -> Segoe UI フォールバック)
            let mut fam: *mut GpFontFamily = std::ptr::null_mut();
            let _ = GdipCreateFontFamilyFromName(
                w!("Segoe UI Variable Small"),
                std::ptr::null_mut(),
                &mut fam,
            );
            if fam.is_null() {
                let _ = GdipCreateFontFamilyFromName(w!("Segoe UI"), std::ptr::null_mut(), &mut fam);
            }

            let mut font_val: *mut GpFont = std::ptr::null_mut();
            let mut font_lbl: *mut GpFont = std::ptr::null_mut();
            if !fam.is_null() {
                let _ = GdipCreateFont(fam, 11.2 * sf, FontStyleBold.0, UnitPixel, &mut font_val);
                let _ = GdipCreateFont(fam, 9.2 * sf, FontStyleRegular.0, UnitPixel, &mut font_lbl);
            }

            let mut brush_ink: *mut GpSolidFill = std::ptr::null_mut();
            let mut brush_muted: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(ink_primary, &mut brush_ink);
            let _ = GdipCreateSolidFill(ink_muted, &mut brush_muted);

            let l_col = battery_color(state.left, light_bg);
            let r_col = battery_color(state.right, light_bg);

            if state.style == "compact" {
                // コンパクト: 省スペース L 54 / R 52 + 極細 2px アンダーバー
                let l_txt = state
                    .left
                    .map(|v| format!("{v}"))
                    .unwrap_or_else(|| "--".to_string());
                let r_txt = state
                    .right
                    .map(|v| format!("{v}"))
                    .unwrap_or_else(|| "--".to_string());

                let pad_x = 9.0 * sf;
                let col_w = 31.0 * sf;
                let gap = 8.0 * sf;
                let row_y = (fh - 21.0 * sf) * 0.5;
                let bar_h = (2.2 * sf).max(2.0);
                let bar_y = row_y + 16.5 * sf;

                for (idx, (side_lbl, txt, pct, col)) in [
                    ("L", &l_txt, state.left, l_col),
                    ("R", &r_txt, state.right, r_col),
                ]
                .into_iter()
                .enumerate()
                {
                    let x0 = pad_x + (idx as f32) * (col_w + gap);
                    if !font_lbl.is_null() && !font_val.is_null() {
                        draw_text_aligned(
                            g,
                            font_lbl,
                            brush_muted as *const GpBrush,
                            side_lbl,
                            x0,
                            row_y + 0.5 * sf,
                            11.0 * sf,
                            14.0 * sf,
                            StringAlignmentNear,
                        );
                        draw_text_aligned(
                            g,
                            font_val,
                            brush_ink as *const GpBrush,
                            txt,
                            x0 + 8.0 * sf,
                            row_y,
                            col_w - 8.0 * sf,
                            14.0 * sf,
                            StringAlignmentFar,
                        );
                    }
                    fill_rounded_rect(g, track_col, x0, bar_y, col_w, bar_h, bar_h * 0.5);
                    if let Some(p) = pct {
                        let fill_w = col_w * (p as f32 / 100.0).clamp(0.08, 1.0);
                        fill_rounded_rect(g, col, x0, bar_y, fill_w, bar_h, bar_h * 0.5);
                    }
                }
            } else if state.style == "bars" {
                // バッテリーアイコン: 精密バッテリーセル + L 54% / R 52%
                let l_txt = state
                    .left
                    .map(|v| format!("{v}%"))
                    .unwrap_or_else(|| "--".to_string());
                let r_txt = state
                    .right
                    .map(|v| format!("{v}%"))
                    .unwrap_or_else(|| "--".to_string());

                let pad_x = 9.0 * sf;
                let col_w = 57.0 * sf;
                let gap = 6.0 * sf;
                let glyph_y = (fh - 8.6 * sf) * 0.5;
                let text_y = (fh - 16.0 * sf) * 0.5;

                for (idx, (side_lbl, txt, pct, col)) in [
                    ("L", &l_txt, state.left, l_col),
                    ("R", &r_txt, state.right, r_col),
                ]
                .into_iter()
                .enumerate()
                {
                    let x0 = pad_x + (idx as f32) * (col_w + gap);
                    draw_battery_glyph(g, x0, glyph_y, sf, pct, frame_col, col);
                    if !font_lbl.is_null() && !font_val.is_null() {
                        draw_text_aligned(
                            g,
                            font_lbl,
                            brush_muted as *const GpBrush,
                            side_lbl,
                            x0 + 21.0 * sf,
                            text_y + 0.5 * sf,
                            10.0 * sf,
                            16.0 * sf,
                            StringAlignmentNear,
                        );
                        draw_text_aligned(
                            g,
                            font_val,
                            brush_ink as *const GpBrush,
                            txt,
                            x0 + 29.0 * sf,
                            text_y,
                            28.0 * sf,
                            16.0 * sf,
                            StringAlignmentFar,
                        );
                    }
                }
            } else {
                // 標準 "pill": シームレス 2 段マイクロゲージ (L 54% / R 52% + 極細角丸バー)
                let l_txt = state
                    .left
                    .map(|v| format!("{v}%"))
                    .unwrap_or_else(|| "--".to_string());
                let r_txt = state
                    .right
                    .map(|v| format!("{v}%"))
                    .unwrap_or_else(|| "--".to_string());

                let pad_x = 9.0 * sf;
                let col_w = 43.0 * sf;
                let gap = 10.0 * sf;
                let row_y = (fh - 22.0 * sf) * 0.5;
                let bar_h = (2.6 * sf).max(2.2);
                let bar_y = row_y + 17.0 * sf;

                for (idx, (side_lbl, txt, pct, col)) in [
                    ("L", &l_txt, state.left, l_col),
                    ("R", &r_txt, state.right, r_col),
                ]
                .into_iter()
                .enumerate()
                {
                    let x0 = pad_x + (idx as f32) * (col_w + gap);
                    if !font_lbl.is_null() && !font_val.is_null() {
                        draw_text_aligned(
                            g,
                            font_lbl,
                            brush_muted as *const GpBrush,
                            side_lbl,
                            x0,
                            row_y + 0.5 * sf,
                            12.0 * sf,
                            14.5 * sf,
                            StringAlignmentNear,
                        );
                        draw_text_aligned(
                            g,
                            font_val,
                            brush_ink as *const GpBrush,
                            txt,
                            x0 + 10.0 * sf,
                            row_y,
                            col_w - 10.0 * sf,
                            14.5 * sf,
                            StringAlignmentFar,
                        );
                    }
                    fill_rounded_rect(g, track_col, x0, bar_y, col_w, bar_h, bar_h * 0.5);
                    if let Some(p) = pct {
                        let fill_w = col_w * (p as f32 / 100.0).clamp(0.08, 1.0);
                        fill_rounded_rect(g, col, x0, bar_y, fill_w, bar_h, bar_h * 0.5);
                    }
                }
            }

            if !brush_ink.is_null() {
                let _ = GdipDeleteBrush(brush_ink as *mut GpBrush);
            }
            if !brush_muted.is_null() {
                let _ = GdipDeleteBrush(brush_muted as *mut GpBrush);
            }
            if !font_val.is_null() {
                let _ = GdipDeleteFont(font_val);
            }
            if !font_lbl.is_null() {
                let _ = GdipDeleteFont(font_lbl);
            }
            if !fam.is_null() {
                let _ = GdipDeleteFontFamily(fam);
            }
            let _ = GdipDeleteGraphics(g);
        }

        let pt_dst = POINT {
            x: screen_x,
            y: screen_y,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: width,
            cy: height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&pt_dst),
            Some(&sz),
            Some(mem_dc),
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );

        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(mem_dc);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some(shared) = SHARED.get() else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };

        let tb_msg = *shared.taskbar_created_msg.lock().unwrap();
        if tb_msg != 0 && msg == tb_msg {
            layout_and_paint(hwnd, shared);
            return LRESULT(0);
        }

        match msg {
            WM_WIDGET_UPDATE => {
                layout_and_paint(hwnd, shared);
                LRESULT(0)
            }
            WM_WIDGET_RAISE => {
                ensure_topmost(hwnd, shared);
                // Windows 11 XAML タスクバーが遅れて再前面化するケースにも追従する
                *shared.followup_remaining.lock().unwrap() = 5;
                let _ = SetTimer(Some(hwnd), TIMER_RAISE_FOLLOWUP, 25, None);
                LRESULT(0)
            }
            WM_TIMER => {
                match wparam.0 {
                    TIMER_ZORDER => check_zorder_and_raise(hwnd, shared),
                    TIMER_RAISE_FOLLOWUP => {
                        ensure_topmost(hwnd, shared);
                        let mut rem = shared.followup_remaining.lock().unwrap();
                        if *rem <= 1 {
                            *rem = 0;
                            let _ = KillTimer(Some(hwnd), TIMER_RAISE_FOLLOWUP);
                        } else {
                            *rem -= 1;
                        }
                    }
                    _ => layout_and_paint(hwnd, shared),
                }
                LRESULT(0)
            }
            WM_WINDOWPOSCHANGING => {
                if shared.state.lock().unwrap().enabled && lparam.0 != 0 {
                    let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                    if (wp.flags.0 & SWP_NOZORDER.0) == 0 && (wp.flags.0 & SWP_HIDEWINDOW.0) == 0 {
                        wp.hwndInsertAfter = HWND_TOPMOST;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETCURSOR => {
                if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                    if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEMOVE => {
                let mut hov = shared.hovered.lock().unwrap();
                if !*hov {
                    *hov = true;
                    drop(hov);
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    layout_and_paint(hwnd, shared);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                *shared.hovered.lock().unwrap() = false;
                layout_and_paint(hwnd, shared);
                LRESULT(0)
            }
            WM_HOTKEY => {
                if wparam.0 as i32 == HOTKEY_ID_HUD_F24 {
                    (shared.callback)(WidgetAction::ToggleHudWindow);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                (shared.callback)(WidgetAction::ToggleMainWindow);
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("M2R Console を開く"));
                    let _ = AppendMenuW(menu, MF_STRING, MENU_HUD, w!("キーマップ HUD 表示 (ホイール押下)"));
                    let _ = AppendMenuW(menu, MF_STRING, MENU_REFRESH, w!("バッテリーを今すぐ更新"));
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                    let state = shared.state.lock().unwrap().clone();
                    let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("一般設定を開く"));
                    for (id, label, checked) in [
                        (MENU_AUTO_START, w!("ログイン時に自動起動"), state.auto_start),
                        (MENU_START_HIDDEN, w!("起動時にウィンドウを非表示"), state.start_hidden),
                        (MENU_CLOSE_TO_TRAY, w!("閉じた後も常駐"), state.close_to_tray),
                    ] {
                        let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                        let _ = AppendMenuW(menu, flags, id, label);
                    }
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                    let _ = AppendMenuW(menu, MF_STRING, MENU_HIDE, w!("ウィジェットを隠す"));
                    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("終了"));

                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let mut menu_x = pt.x;
                    let mut menu_y = pt.y;
                    let mut align_v = TPM_BOTTOMALIGN;

                    // ウィジェットと被らないよう、タスクバー上端（上タスクバー時は下端）を基準に表示する
                    let mut w_rect = RECT::default();
                    if GetWindowRect(hwnd, &mut w_rect).is_ok() {
                        menu_x = w_rect.left;
                        menu_y = w_rect.top - 4;
                    }
                    if let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) {
                        if !taskbar.0.is_null() {
                            let mut tb_rect = RECT::default();
                            if GetWindowRect(taskbar, &mut tb_rect).is_ok() {
                                if tb_rect.top > 0 {
                                    menu_y = tb_rect.top - 4;
                                    align_v = TPM_BOTTOMALIGN;
                                } else {
                                    menu_y = tb_rect.bottom + 4;
                                    align_v = TPM_TOPALIGN;
                                }
                            }
                        }
                    }

                    let _ = SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_LEFTALIGN | align_v,
                        menu_x,
                        menu_y,
                        Some(0),
                        hwnd,
                        None,
                    );
                    let _ = DestroyMenu(menu);

                    match cmd.0 as usize {
                        MENU_OPEN => (shared.callback)(WidgetAction::ToggleMainWindow),
                        MENU_HUD => (shared.callback)(WidgetAction::ToggleHudWindow),
                        MENU_REFRESH => (shared.callback)(WidgetAction::RefreshNow),
                        MENU_SETTINGS => (shared.callback)(WidgetAction::OpenSettings),
                        MENU_AUTO_START => (shared.callback)(WidgetAction::ToggleAutoStart),
                        MENU_START_HIDDEN => (shared.callback)(WidgetAction::ToggleStartHidden),
                        MENU_CLOSE_TO_TRAY => (shared.callback)(WidgetAction::ToggleCloseToTray),
                        MENU_HIDE => (shared.callback)(WidgetAction::HideWidget),
                        MENU_QUIT => (shared.callback)(WidgetAction::QuitApp),
                        _ => {}
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn start(
        initial: WidgetRenderState,
        callback: impl Fn(WidgetAction) + Send + Sync + 'static,
    ) {
        let shared = Arc::new(SharedWidget {
            state: Mutex::new(initial),
            hwnd: Mutex::new(0),
            hovered: Mutex::new(false),
            taskbar_created_msg: Mutex::new(0),
            followup_remaining: Mutex::new(0),
            callback: Box::new(callback),
        });
        let _ = SHARED.set(shared.clone());

        std::thread::spawn(move || unsafe {
            let mut token: usize = 0;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            let _ = GdiplusStartup(&mut token, &input, std::ptr::null_mut());

            let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let class_name = w!("M2RTaskbarBatteryWidgetClass");

            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
            *shared.taskbar_created_msg.lock().unwrap() = tb_msg;

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class_name,
                w!("M2R Battery Widget"),
                WS_POPUP,
                0,
                0,
                150,
                30,
                None,
                None,
                Some(hinst),
                None,
            );

            if let Ok(hwnd) = hwnd {
                *shared.hwnd.lock().unwrap() = hwnd.0 as isize;
                // 左エンコーダ押下 (F24) で透過キーマップ HUD をトグルするグローバルホットキー
                let _ = RegisterHotKey(Some(hwnd), HOTKEY_ID_HUD_F24, HOT_KEY_MODIFIERS(0), VK_F24);
                let _ = SetTimer(Some(hwnd), TIMER_REPOSITION, 2000, None);
                let _ = SetTimer(Some(hwnd), TIMER_ZORDER, 150, None);

                let hook_fg = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                let hook_cap = SetWinEventHook(
                    EVENT_SYSTEM_CAPTURESTART,
                    EVENT_SYSTEM_CAPTUREEND,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );

                layout_and_paint(hwnd, &shared);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                if !hook_fg.is_invalid() {
                    let _ = UnhookWinEvent(hook_fg);
                }
                if !hook_cap.is_invalid() {
                    let _ = UnhookWinEvent(hook_cap);
                }
                let _ = KillTimer(Some(hwnd), TIMER_REPOSITION);
                let _ = KillTimer(Some(hwnd), TIMER_ZORDER);
                let _ = KillTimer(Some(hwnd), TIMER_RAISE_FOLLOWUP);
                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_HUD_F24);
                let _ = DestroyWindow(hwnd);
            }

            if token != 0 {
                GdiplusShutdown(token);
            }
        });
    }

    pub fn update(new_state: WidgetRenderState) {
        if let Some(shared) = SHARED.get() {
            *shared.state.lock().unwrap() = new_state;
            let raw = *shared.hwnd.lock().unwrap();
            if raw != 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(raw as *mut c_void)),
                        WM_WIDGET_UPDATE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }
}

pub fn start_taskbar_widget(
    initial: WidgetRenderState,
    callback: impl Fn(WidgetAction) + Send + Sync + 'static,
) {
    #[cfg(windows)]
    win_widget::start(initial, callback);
    #[cfg(not(windows))]
    {
        let _ = (initial, callback);
    }
}

pub fn update_taskbar_widget(state: WidgetRenderState) {
    #[cfg(windows)]
    win_widget::update(state);
    #[cfg(not(windows))]
    {
        let _ = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menubar_title_formats_styles_and_disabled_state() {
        let mut st = WidgetRenderState {
            enabled: true,
            auto_start: false,
            start_hidden: false,
            close_to_tray: true,
            style: "pill".into(),
            theme: "auto".into(),
            offset_x: 10,
            scale: 1.0,
            connected: true,
            left: Some(84),
            right: Some(52),
        };
        assert_eq!(format_menubar_title(&st), "L 84% R 52%");

        st.style = "compact".into();
        assert_eq!(format_menubar_title(&st), "L84 R52");

        st.style = "bars".into();
        assert_eq!(format_menubar_title(&st), "L 84% · R 52%");

        st.left = None;
        assert_eq!(format_menubar_title(&st), "L -- · R 52%");

        st.enabled = false;
        assert_eq!(format_menubar_title(&st), "");
    }
}

/// 現在のタスクバーがライトテーマかを返す（トレイアイコンの明暗切替に使用）
pub fn is_taskbar_light() -> bool {
    #[cfg(windows)]
    {
        win_widget::is_windows_taskbar_light()
    }
    #[cfg(not(windows))]
    {
        true
    }
}
