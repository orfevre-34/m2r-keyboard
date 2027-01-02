use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// アプリ本体に同梱する firmware/zmk-config の初期テンプレート一式。
/// リポジトリを clone していない別 PC でも %APPDATA%\m2r-console\zmk-config に自動展開して編集・ビルドできる。
const ZMK_TEMPLATE_FILES: &[(&str, &str)] = &[
    ("build.ps1", include_str!("../../../firmware/zmk-config/build.ps1")),
    ("config/m2r-layer-notify/src/m2r_game.c", include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_game.c")),
    ("config/m2r-layer-notify/src/m2r_layout.h", include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_layout.h")),
    ("config/m2r-layer-notify/src/m2r_ota.c", include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_ota.c")),
    ("config/m2r-layer-notify/src/m2r_ota.h", include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_ota.h")),
    ("config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-ota.yaml", include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-ota.yaml")),
    ("build.yaml", include_str!("../../../firmware/zmk-config/build.yaml")),
    ("config/west.yml", include_str!("../../../firmware/zmk-config/config/west.yml")),
    (
        "config/boards/shields/m2r/Kconfig.defconfig",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/Kconfig.defconfig"),
    ),
    (
        "config/boards/shields/m2r/Kconfig.shield",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/Kconfig.shield"),
    ),
    (
        "config/boards/shields/m2r/m2r.dtsi",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.dtsi"),
    ),
    (
        "config/boards/shields/m2r/m2r.keymap",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap"),
    ),
    (
        "config/boards/shields/m2r/m2r_left.conf",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r_left.conf"),
    ),
    (
        "config/boards/shields/m2r/m2r_left.overlay",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r_left.overlay"),
    ),
    (
        "config/boards/shields/m2r/m2r_right.conf",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r_right.conf"),
    ),
    (
        "config/boards/shields/m2r/m2r_right.overlay",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r_right.overlay"),
    ),
    (
        "config/m2r-layer-notify/CMakeLists.txt",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/CMakeLists.txt"),
    ),
    (
        "config/m2r-layer-notify/zephyr/module.yml",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/zephyr/module.yml"),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-encoder.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-encoder.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-encoder-var.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-encoder-var.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-os-kp.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-os-kp.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-os-kp-preset.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-os-kp-preset.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-automouse.yaml",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-automouse.yaml"),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-os-scroll.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-os-scroll.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-cursor-scale.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-cursor-scale.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-scroll-scale.yaml",
        include_str!(
            "../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-scroll-scale.yaml"
        ),
    ),
    (
        "config/m2r-layer-notify/src/m2r_trackball.h",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_trackball.h"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_trackball.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_trackball.c"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_host_os.h",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_host_os.h"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_host_os.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_host_os.c"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_output.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_output.c"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_encoder.h",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_encoder.h"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_encoder.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_encoder.c"),
    ),
    (
        "config/m2r-layer-notify/src/m2r_library.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/m2r_library.c"),
    ),
    (
        "config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-live-macro.yaml",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/dts/bindings/behaviors/m2r,behavior-live-macro.yaml"),
    ),
    (
        "config/boards/shields/m2r/m2r-live.dtsi",
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r-live.dtsi"),
    ),
    (
        "config/m2r-layer-notify/src/layer_gatt.c",
        include_str!("../../../firmware/zmk-config/config/m2r-layer-notify/src/layer_gatt.c"),
    ),
];

/// 2.4GHz ドングル対応のモジュール (左右のビルドに必要なファイルだけ)。
/// ビルドのたびに作業フォルダへ展開し、ユーザーの zmk-config には置かない。
const RF_MODULE_FILES: &[(&str, &str)] = &[
    ("CMakeLists.txt", include_str!("../../../firmware/zmk-config/m2r-rf/CMakeLists.txt")),
    ("Kconfig", include_str!("../../../firmware/zmk-config/m2r-rf/Kconfig")),
    ("core/rf_boot.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_boot.c")),
    ("core/rf_boot.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_boot.h")),
    ("core/rf_crypto.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_crypto.c")),
    ("core/rf_crypto.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_crypto.h")),
    ("core/rf_host.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_host.c")),
    ("core/rf_host.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_host.h")),
    ("core/rf_ota.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_ota.c")),
    ("core/rf_ota.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_ota.h")),
    ("core/rf_proto.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_proto.c")),
    ("core/rf_proto.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_proto.h")),
    ("core/rf_prx.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_prx.c")),
    ("core/rf_prx.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_prx.h")),
    ("core/rf_order.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_order.h")),
    ("core/rf_ptx.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_ptx.c")),
    ("core/rf_ptx.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_ptx.h")),
    ("core/rf_queue.c", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_queue.c")),
    ("core/rf_queue.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_queue.h")),
    ("core/rf_swap.h", include_str!("../../../firmware/zmk-config/m2r-rf/core/rf_swap.h")),
    ("dts/bindings/behaviors/m2r,behavior-rf.yaml", include_str!("../../../firmware/zmk-config/m2r-rf/dts/bindings/behaviors/m2r,behavior-rf.yaml")),
    ("m2r_rf.overlay", include_str!("../../../firmware/zmk-config/m2r-rf/m2r_rf.overlay")),
    ("src/m2r_rf.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf.c")),
    ("src/m2r_rf.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf.h")),
    ("src/m2r_rf_cmd.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_cmd.h")),
    ("src/m2r_rf_left.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_left.c")),
    ("src/m2r_rf_live.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_live.c")),
    ("src/m2r_rf_link.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_link.c")),
    ("src/m2r_rf_ota.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_ota.c")),
    ("src/m2r_rf_right.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_right.c")),
    ("src/m2r_rf_swap.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/m2r_rf_swap.c")),
    ("src/rf_crypto_port.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_crypto_port.c")),
    ("src/rf_crypto_port.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_crypto_port.h")),
    ("src/rf_led_color.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_led_color.h")),
    ("src/rf_pair.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_pair.c")),
    ("src/rf_pair.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_pair.h")),
    ("src/rf_radio.c", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_radio.c")),
    ("src/rf_radio.h", include_str!("../../../firmware/zmk-config/m2r-rf/src/rf_radio.h")),
    ("zephyr/module.yml", include_str!("../../../firmware/zmk-config/m2r-rf/zephyr/module.yml")),
];

/// アプリ同梱の build.ps1 と 2.4GHz モジュールを dir へ展開する。
/// overlay にはユーザーのキーマップから作った m2r_rf.overlay を渡す。
pub fn write_rf_build_files(dir: &Path, overlay: &str) -> Result<(), String> {
    let script = ZMK_TEMPLATE_FILES
        .iter()
        .find(|(rel, _)| *rel == "build.ps1")
        .ok_or("build.ps1 が同梱されていません")?;
    let module = RF_MODULE_FILES.iter().map(|(rel, content)| {
        let content = if *rel == "m2r_rf.overlay" { overlay } else { *content };
        (format!("m2r-rf/{rel}"), content)
    });
    for (rel, content) in std::iter::once((script.0.to_string(), script.1)).chain(module) {
        let dst = dir.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{rel} のフォルダを作れません: {e}"))?;
        }
        fs::write(&dst, content).map_err(|e| format!("{rel} を書き込めません: {e}"))?;
    }
    Ok(())
}

/// write_rf_build_files の展開先
pub fn rf_build_dir() -> PathBuf {
    app_data_dir().join("build")
}

fn default_true() -> bool {
    true
}

/// アプリ全体の設定（%APPDATA%\m2r-console\settings.json に永続化）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// UI テーマ: "light" | "system" | "dark"（既定はライトモード）
    pub theme: String,
    /// タスクバーウィジェットの有効/無効
    pub widget_enabled: bool,
    /// ウィジェット表示スタイル: "pill" | "compact" | "bars"
    pub widget_style: String,
    /// ウィジェット配色: "auto" | "light" | "dark"
    pub widget_theme: String,
    /// TrayNotifyWnd 左端からの横オフセット (px)
    pub widget_offset_x: i32,
    /// ウィジェット高さ倍率 (0.85〜1.15)
    pub widget_scale: f32,
    /// バッテリー監視対象の BLE デバイス名フィルタ
    pub device_name_filter: String,
    /// バッテリー定期ポーリング間隔 (秒)
    pub poll_interval_sec: u64,
    /// firmware/zmk-config のパス（空なら自動検出）
    pub zmk_config_path: String,
    /// ウィンドウを閉じたときにトレイ・ウィジェット常駐を続けるか
    pub close_to_tray: bool,
    /// Windows サインイン時に自動起動するか（HKCU\...\Run）
    #[serde(default)]
    pub auto_start: bool,
    pub start_hidden: bool,
    /// BT プロファイルスロット ("0".."4") に対するローカル表示メモ名
    #[serde(default)]
    pub bt_profile_labels: HashMap<String, String>,
    /// 未設定 (Auto) スロット接続時にこの PC の OS (Windows / macOS) をキーボードへ自動記憶させるか
    #[serde(default = "default_true")]
    pub auto_sync_host_os: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "light".to_string(),
            widget_enabled: true,
            widget_style: "pill".to_string(),
            widget_theme: "auto".to_string(),
            widget_offset_x: 10,
            widget_scale: 1.0,
            device_name_filter: "M2R".to_string(),
            poll_interval_sec: 30,
            zmk_config_path: ensure_default_zmk_config()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            close_to_tray: true,
            auto_start: false,
            start_hidden: false,
            bt_profile_labels: HashMap::new(),
            auto_sync_host_os: true,
        }
    }
}

#[cfg(windows)]
const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const AUTOSTART_VALUE_NAME: &str = "M2R Console";

/// 現在の実行ファイルに対するログイン時自動起動コマンドラインを作る
#[cfg(windows)]
fn autostart_command_line() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed to locate current executable: {e}"))?;
    Ok(format!("\"{}\" --autostart", exe.to_string_lossy()))
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "macos")]
fn macos_launch_agent_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| {
        PathBuf::from(h)
            .join("Library")
            .join("LaunchAgents")
            .join("dev.m2r.console.plist")
    })
}

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// ログイン時自動起動が登録されているか確認する（Windows: HKCU\...\Run / macOS: LaunchAgents plist）
pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        };

        let subkey = to_wide_null(AUTOSTART_RUN_SUBKEY);
        let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
        let mut hkey = HKEY::default();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return false;
            }
            let mut size = 0u32;
            let res = RegQueryValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                None,
                None,
                None,
                Some(&mut size),
            );
            let _ = RegCloseKey(hkey);
            res == ERROR_SUCCESS && size > 0
        }
    }
    #[cfg(target_os = "macos")]
    {
        macos_launch_agent_path().map(|p| p.exists()).unwrap_or(false)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

/// ログイン時自動起動登録を更新する（Windows: HKCU\...\Run / macOS: LaunchAgents plist）
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        };

        let subkey = to_wide_null(AUTOSTART_RUN_SUBKEY);
        let val_name = to_wide_null(AUTOSTART_VALUE_NAME);
        let mut hkey = HKEY::default();
        let open_res = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
        };
        if open_res != ERROR_SUCCESS {
            return Err(format!("レジストリのオープンに失敗しました: {:?}", open_res));
        }

        let result = if enabled {
            let cmd = autostart_command_line()?;
            let wide = to_wide_null(&cmd);
            let bytes: &[u8] = unsafe {
                std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
            };
            let set_res = unsafe {
                RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), Some(0), REG_SZ, Some(bytes))
            };
            if set_res == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("自動起動の登録に失敗しました: {:?}", set_res))
            }
        } else {
            let del_res = unsafe { RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())) };
            if del_res == ERROR_SUCCESS || del_res == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("自動起動の解除に失敗しました: {:?}", del_res))
            }
        };

        unsafe {
            let _ = RegCloseKey(hkey);
        }
        result
    }
    #[cfg(target_os = "macos")]
    {
        let plist_path = macos_launch_agent_path()
            .ok_or_else(|| "HOME ディレクトリを取得できませんでした。".to_string())?;
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to locate current executable: {e}"))?;
            let exe_escaped = xml_escape(&exe.to_string_lossy());
            if let Some(parent) = plist_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("LaunchAgents フォルダ作成に失敗しました: {e}"))?;
            }
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.m2r.console</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_escaped}</string>
    <string>--autostart</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
            );
            fs::write(&plist_path, plist)
                .map_err(|e| format!("自動起動 plist の書き込みに失敗しました: {e}"))?;
        } else if plist_path.exists() {
            fs::remove_file(&plist_path)
                .map_err(|e| format!("自動起動 plist の削除に失敗しました: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = enabled;
        Ok(())
    }
}

pub fn app_data_dir() -> PathBuf {
    // テストが利用者の本物の設定を書き換えないようにする
    if cfg!(test) {
        return std::env::temp_dir().join(format!("m2r-console-test-{}", std::process::id()));
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("m2r-console")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Library").join("Application Support").join("m2r-console"))
            .unwrap_or_else(|| PathBuf::from(".").join("m2r-console"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("m2r-console")
    }
}

pub fn settings_file_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// 個人用 zmk-config の既定保存先 (%APPDATA%\m2r-console\zmk-config)
pub fn default_zmk_config_dir() -> PathBuf {
    app_data_dir().join("zmk-config")
}

/// 指定フォルダへ不足しているテンプレートファイルを展開する。
/// アプリ内蔵の Zephyr モジュール (config/m2r-layer-notify/) と m2r-live.dtsi は常に最新版へ同期する。
/// conf はユーザーが変えた値を残して merge_conf で新しくする。keymap と overlay は上書きせず、
/// 足りない機能だけを zmk_config::prepare_for_build で補う。
pub fn ensure_zmk_config_template(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("zmk-config フォルダの作成に失敗しました: {e}"))?;
    for (rel, content) in ZMK_TEMPLATE_FILES {
        let dst = dir.join(rel);
        // m2r-live.dtsi はモジュールが使うノードの定義なので、モジュールと同じ版にそろえる
        let is_internal_module =
            rel.starts_with("config/m2r-layer-notify/") || rel.ends_with("/m2r-live.dtsi");
        if dst.exists() && rel.ends_with("/m2r.dtsi") {
            let text = fs::read_to_string(&dst).map_err(|e| e.to_string())?;
            if !text.contains("#include \"m2r-live.dtsi\"") {
                fs::write(&dst, format!("{text}\n#include \"m2r-live.dtsi\"\n"))
                    .map_err(|e| e.to_string())?;
            }
        }
        if rel.ends_with(".conf") {
            sync_conf(dir, rel, content)?;
            continue;
        }
        if dst.exists() && rel.ends_with("/m2r_right.overlay") {
            let text = fs::read_to_string(&dst).map_err(|e| e.to_string())?;
            if !text.contains("M2R USB live") {
                let start = content.find("M2R USB live").ok_or("USB template missing")?;
                let usb = &content[content[..start].rfind('\n').map_or(0, |i| i + 1)..];
                fs::write(&dst, format!("{text}\n\n{usb}")).map_err(|e| e.to_string())?;
            }
        }
        if dst.exists() && !is_internal_module {
            continue;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("サブフォルダ作成に失敗しました ({rel}): {e}"))?;
        }
        if !dst.exists() || fs::read_to_string(&dst).ok().as_deref() != Some(*content) {
            fs::write(&dst, content)
                .map_err(|e| format!("テンプレートの展開に失敗しました ({rel}): {e}"))?;
        }
    }
    Ok(())
}

/// 前回配った conf の控えを置くフォルダ。ユーザーが変えた値かどうかを、これとの比較で判断する
const CONF_BASE_DIR: &str = ".m2r-base";

/// conf の有効な行のキーと値。`# CONFIG_X is not set` は n とみなす
fn conf_entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if let Some(key) = line.strip_prefix("# ").and_then(|l| l.strip_suffix(" is not set")) {
        return key.starts_with("CONFIG_").then_some((key, "n"));
    }
    let (key, value) = line.split_once('=')?;
    key.starts_with("CONFIG_").then_some((key.trim(), value.trim()))
}

fn conf_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    // 同じキーが複数あれば、Kconfig と同じく後の行が有効
    text.lines().filter_map(conf_entry).filter(|(k, _)| *k == key).last().map(|(_, v)| v)
}

/// 1 つだけ選ぶ設定 (送信出力) の接頭辞。別の値が選ばれていれば、テンプレートの値を加えない
const CONF_CHOICES: &[&str] = &["CONFIG_BT_CTLR_TX_PWR_"];

/// ユーザーの conf へ、テンプレートの変更を取り込む。base は前回取り込んだテンプレート。
///   - base と同じ値のキーは、新しい値にする。テンプレートからなくなったキーは消す
///   - base と違う値のキーは、ユーザーが変えたものとして残す
///   - ユーザーの conf にないキーは加える。base にあったキーは、ユーザーが消したものとして加えない
/// base がない (この仕組みより前に作られた) ときは、ある値をすべて残し、ないキーだけを加える。
fn merge_conf(user: &str, base: Option<&str>, template: &str) -> String {
    let base = base.unwrap_or("");
    let mut out = String::with_capacity(user.len() + 256);
    for line in user.split_inclusive('\n') {
        if let Some((key, value)) = conf_entry(line) {
            if conf_value(base, key) == Some(value) {
                match conf_value(template, key) {
                    None => continue,
                    Some(new) if new != value => {
                        let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                        out.push_str(&format!("{key}={new}{eol}"));
                        continue;
                    }
                    Some(_) => {}
                }
            }
        }
        out.push_str(line);
    }

    let chosen = |key: &str| {
        CONF_CHOICES.iter().any(|prefix| {
            key.starts_with(prefix)
                && out.lines().filter_map(conf_entry).any(|(k, v)| k.starts_with(prefix) && v == "y")
        })
    };
    let missing: Vec<String> = template
        .lines()
        .filter_map(conf_entry)
        .filter(|(key, _)| {
            conf_value(&out, key).is_none() && conf_value(base, key).is_none() && !chosen(key)
        })
        .map(|(key, value)| format!("{key}={value}\n"))
        .collect();
    if !missing.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\n# M2R Console が追加した設定\n");
        out.push_str(&missing.concat());
    }
    out
}

fn sync_conf(dir: &Path, rel: &str, template: &str) -> Result<(), String> {
    let dst = dir.join(rel);
    let name = dst.file_name().ok_or("conf のファイル名がありません")?;
    let base_path = dir.join(CONF_BASE_DIR).join(name);
    let write = |path: &Path, text: &str| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{rel} のフォルダを作れません: {e}"))?;
        }
        fs::write(path, text).map_err(|e| format!("{rel} を更新できません: {e}"))
    };
    if dst.exists() {
        let user = fs::read_to_string(&dst).map_err(|e| format!("{rel} を読めません: {e}"))?;
        let base = fs::read_to_string(&base_path).ok();
        let merged = merge_conf(&user, base.as_deref(), template);
        if merged != user {
            write(&dst, &merged)?;
        }
        if base.as_deref() == Some(template) {
            return Ok(());
        }
    } else {
        write(&dst, template)?;
    }
    // conf を書けたときだけ控えを進める
    write(&base_path, template)
}

/// 既定の %APPDATA%\m2r-console\zmk-config を用意してパスを返す
pub fn ensure_default_zmk_config() -> Option<PathBuf> {
    let dir = default_zmk_config_dir();
    if ensure_zmk_config_template(&dir).is_ok() {
        Some(dir)
    } else {
        None
    }
}

fn parse_settings(json: &str) -> serde_json::Result<AppSettings> {
    let mut value: serde_json::Value = serde_json::from_str(json)?;
    // 旧設定ではログイン時に自動起動する場合だけ非表示でした。
    if let Some(fields) = value.as_object_mut() {
        let hidden = fields.get("autoStart").and_then(|v| v.as_bool()).unwrap_or(false);
        fields.entry("startHidden").or_insert(hidden.into());
    }
    serde_json::from_value(value)
}

pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| parse_settings(&s).ok())
        .unwrap_or_default();

    // zmk_config_path が未設定または build.ps1 が存在しない場合は %APPDATA%\m2r-console\zmk-config を使う
    let saved_path = PathBuf::from(&cfg.zmk_config_path);
    if cfg.zmk_config_path.is_empty() || !saved_path.join("build.ps1").exists() {
        if let Some(default_dir) = ensure_default_zmk_config() {
            cfg.zmk_config_path = default_dir.to_string_lossy().to_string();
        }
    } else if saved_path == default_zmk_config_dir() {
        // 既定フォルダの場合は不足している新規ファイルだけ補完する
        let _ = ensure_zmk_config_template(&saved_path);
    }

    // 実際のレジストリ状態と同期する（インストール後に exe パスが変わった場合も追従）
    let reg_enabled = is_autostart_enabled();
    cfg.auto_start = reg_enabled;
    if reg_enabled {
        let _ = set_autostart(true);
    }
    cfg
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create settings dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write settings: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_visibility_migrates_and_can_be_changed_independently() {
        let mut data = serde_json::to_value(AppSettings::default()).unwrap();
        data.as_object_mut().unwrap().remove("startHidden");
        assert!(!parse_settings(&data.to_string()).unwrap().start_hidden);
        data["autoStart"] = true.into();
        assert!(parse_settings(&data.to_string()).unwrap().start_hidden);
        data["startHidden"] = false.into();
        assert!(!parse_settings(&data.to_string()).unwrap().start_hidden);
    }

    /// firmware/zmk-config の config/ 以下のファイルがすべて ZMK_TEMPLATE_FILES に入っていること。
    /// 漏れると、インストール版 (リポジトリなし) でビルドに必要なファイルが足りなくなる。
    #[test]
    fn template_files_cover_every_file_under_config() {
        fn collect(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    collect(&path, base, out);
                } else {
                    let rel = path.strip_prefix(base).unwrap();
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/zmk-config");
        let mut actual = Vec::new();
        collect(&base.join("config"), &base, &mut actual);
        actual.push("build.ps1".to_string());
        actual.push("build.yaml".to_string());
        let mut listed: Vec<String> = ZMK_TEMPLATE_FILES.iter().map(|(rel, _)| rel.to_string()).collect();
        actual.sort();
        listed.sort();
        assert_eq!(listed, actual);
    }

    /// m2r-rf のうち、左右のビルドに使うファイルがすべて同梱されていること (tests と dongle は対象外)
    #[test]
    fn rf_files_cover_the_keyboard_module() {
        fn collect(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                if path.is_dir() {
                    if rel != "tests" && rel != "dongle" {
                        collect(&path, base, out);
                    }
                } else {
                    out.push(rel);
                }
            }
        }
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/zmk-config/m2r-rf");
        let mut actual = Vec::new();
        collect(&base, &base, &mut actual);
        let mut listed: Vec<String> = RF_MODULE_FILES.iter().map(|(rel, _)| rel.to_string()).collect();
        actual.sort();
        listed.sort();
        assert_eq!(listed, actual);
    }

    #[test]
    fn conf_merge_keeps_user_values_and_follows_the_template() {
        // 控えがないとき: ある値は残し、ないキーだけを加える
        let first = merge_conf("CONFIG_A=1\r\n# CONFIG_B is not set", None, "CONFIG_A=2\nCONFIG_B=y\nCONFIG_C=y\n");
        assert_eq!(first, "CONFIG_A=1\r\n# CONFIG_B is not set\n\n# M2R Console が追加した設定\nCONFIG_C=y\n");
        // 控えがあるとき: 変えていない値は新しくし、変えた値 (B) と消したキー (C) はそのままにする
        let base = "CONFIG_A=1\nCONFIG_B=1\nCONFIG_C=1\nCONFIG_D=1\n";
        let user = "# note\nCONFIG_A=1\nCONFIG_B=9\nCONFIG_D=1\nCONFIG_MINE=y\n";
        let next = "CONFIG_A=2\nCONFIG_B=2\nCONFIG_C=2\n";
        let merged = merge_conf(user, Some(base), next);
        assert_eq!(merged, "# note\nCONFIG_A=2\nCONFIG_B=9\nCONFIG_MINE=y\n");
        assert_eq!(merge_conf(&merged, Some(next), next), merged);
        // 送信出力は 1 つだけ選ぶ。ユーザーが選んだ値を優先する
        let plus8 = "CONFIG_BT_CTLR_TX_PWR_PLUS_8=y\n";
        let zero = "CONFIG_BT_CTLR_TX_PWR_0=y\n";
        assert_eq!(merge_conf(zero, None, plus8), zero);
        assert!(merge_conf(plus8, Some(plus8), zero).ends_with(zero));
        assert!(!merge_conf(plus8, Some(plus8), zero).contains("PLUS_8"));
    }

    /// 最初の版で作られた conf が、今のテンプレートと同じ設定になること
    #[test]
    fn first_release_conf_catches_up_with_the_template() {
        for (old, rel) in [
            (include_str!("../tests/fixtures/v0.1/m2r_right.conf"), "config/boards/shields/m2r/m2r_right.conf"),
            (include_str!("../tests/fixtures/v0.1/m2r_left.conf"), "config/boards/shields/m2r/m2r_left.conf"),
        ] {
            let template = ZMK_TEMPLATE_FILES.iter().find(|(r, _)| *r == rel).unwrap().1;
            let merged = merge_conf(old, None, template);
            for (key, value) in template.lines().filter_map(conf_entry) {
                assert_eq!(conf_value(&merged, key), Some(value), "{rel}: {key}");
            }
            assert_eq!(merge_conf(&merged, Some(template), template), merged);
        }
    }

    #[test]
    fn template_extraction_creates_files_and_preserves_existing() {
        let tmp = std::env::temp_dir().join(format!(
            "m2r-template-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);

        ensure_zmk_config_template(&tmp).expect("first extract ok");
        assert!(tmp.join("build.ps1").exists());
        assert!(tmp.join("config/boards/shields/m2r/m2r.keymap").exists());
        assert!(tmp.join("config/m2r-layer-notify/src/layer_gatt.c").exists());

        // ユーザーの既存編集は上書きされないこと
        let km_path = tmp.join("config/boards/shields/m2r/m2r.keymap");
        fs::write(&km_path, "/* custom user keymap */").unwrap();
        let conf = tmp.join("config/boards/shields/m2r/m2r_right.conf");
        fs::write(&conf, "# custom").unwrap();
        // 控えを作る前の版で展開されたフォルダを再現する
        fs::remove_dir_all(tmp.join(CONF_BASE_DIR)).unwrap();
        // 以前の版の m2r-live.dtsi (Bluetooth OTA のノードがない) は、モジュールと一緒に更新する
        let live = tmp.join("config/boards/shields/m2r/m2r-live.dtsi");
        fs::write(&live, "/ { };").unwrap();
        ensure_zmk_config_template(&tmp).expect("second extract ok");
        ensure_zmk_config_template(&tmp).unwrap();
        let migrated = fs::read_to_string(conf).unwrap();
        assert!(migrated.starts_with("# custom"));
        assert_eq!(migrated.matches("CONFIG_USB_CDC_ACM=y").count(), 1);
        assert!(fs::read_to_string(live).unwrap().contains("m2r_ota"));
        assert_eq!(
            fs::read_to_string(&km_path).unwrap(),
            "/* custom user keymap */"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
