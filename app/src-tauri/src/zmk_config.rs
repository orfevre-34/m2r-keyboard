//! firmware/zmk-config/config/boards/shields/m2r/ の読み書きパーサー。
//! キーマップ (m2r.keymap)、トラックボール (m2r_right.overlay)、
//! 起動時 LED・スリープ・Studio 設定 (m2r_left.conf / m2r_right.conf) を扱う。

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KeymapMacro {
    /// devicetree のラベル / ノード名 (例: "m2r_m1")
    pub id: String,
    /// UI・ZMK 上の表示名 (display-name)
    pub display_name: String,
    /// 各ステップ間の待機時間 (wait-ms)
    pub wait_ms: u32,
    /// キー押下時間 (tap-ms)
    pub tap_ms: u32,
    /// 実行する ZMK バインディング列 (例: ["&kp LANG2", "&kp A", "&kp RET"])
    pub bindings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeymapLayer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio_id: Option<u32>,
    pub id: String,
    pub display_name: String,
    /// 43 キー分の ZMK バインディング文字列 (例: "&kp Q", "&mo 1", "&mkp LCLK")
    pub bindings: Vec<String>,
    /// エンコーダ回転のバインディング (例: "&inc_dec_kp C_VOL_UP C_VOL_DN")
    pub sensor_bindings: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackballGestureConfig {
    /// trackball_listener 内の子ノード名 (例: "gesture_tab")
    pub id: String,
    /// 参照する input-processor 名 (例: "zip_gesture_tab")
    pub processor_id: String,
    /// 有効にするレイヤー番号一覧 (例: [7])
    pub layers: Vec<u32>,
    /// 発火ストローク量 (stroke-size)
    pub stroke_size: u32,
    /// 連続発火のクールダウン時間 (gesture-cooldown-ms)
    pub cooldown_ms: u32,
    /// 上方向ストロークの ZMK バインディング式
    pub up: String,
    /// 下方向ストロークの ZMK バインディング式
    pub down: String,
    /// 左方向ストロークの ZMK バインディング式
    pub left: String,
    /// 右方向ストロークの ZMK バインディング式
    pub right: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderConfig {
    /// 通常エンコーダースクロール量 (ZMK_POINTING_DEFAULT_SCRL_VAL)
    pub scroll_normal: u32,
    /// 高速エンコーダースクロール量 (M2R_ENCODER_SCROLL_FAST_VAL)
    pub scroll_fast: u32,
}

impl Default for EncoderConfig {
    fn default() -> Self {
        Self {
            scroll_normal: 100,
            scroll_fast: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackballConfig {
    /// PMW3610 センサー実解像度 (200〜3200、200 刻み)
    pub cpi: u32,
    /// 水平方向 (X) の実効 CPI (200〜3200)
    pub cpi_x: u32,
    /// 垂直方向 (Y) の実効 CPI (200〜3200)
    pub cpi_y: u32,
    pub swap_xy: bool,
    pub invert_x: bool,
    pub invert_y: bool,
    pub automouse_enabled: bool,
    pub automouse_layer: u32,
    pub automouse_timeout_ms: u32,
    /// トラックボールをスクロールにするレイヤー番号一覧 (例: [3, 6])
    #[serde(default)]
    pub scroll_layers: Vec<u32>,
    /// スクロールスケーラー分子 (zip_scroll_scaler mul div)
    #[serde(default = "default_scroll_mul")]
    pub scroll_scale_mul: u32,
    /// スクロールスケーラー分母 (zip_scroll_scaler mul div、小さいほど速い)
    #[serde(default = "default_scroll_div")]
    pub scroll_scale_div: u32,
    /// ボールスクロールの左右反転 (INPUT_TRANSFORM_X_INVERT)
    #[serde(default)]
    pub scroll_invert_x: bool,
    /// ボールスクロールの上下反転 (INPUT_TRANSFORM_Y_INVERT)
    #[serde(default)]
    pub scroll_invert_y: bool,
    /// トラックボールジェスチャ設定一覧
    #[serde(default)]
    pub gestures: Vec<TrackballGestureConfig>,
}

fn default_scroll_mul() -> u32 {
    1
}

fn default_scroll_div() -> u32 {
    12
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedConfig {
    pub enabled: bool,
    pub level_high: u8,
    pub level_low: u8,
    pub level_critical: u8,
    /// 0=消灯, 1=赤, 2=緑, 3=黄, 4=青, 5=マゼンタ, 6=シアン, 7=白
    pub color_high: u8,
    pub color_medium: u8,
    pub color_low: u8,
    pub blink_ms: u32,
    pub conn_blink_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZmkConfigBundle {
    pub config_root: String,
    pub layers: Vec<KeymapLayer>,
    #[serde(default)]
    pub macros: Vec<KeymapMacro>,
    pub trackball: TrackballConfig,
    #[serde(default)]
    pub encoder: EncoderConfig,
    pub led: LedConfig,
    pub sleep_enabled: bool,
    pub studio_enabled: bool,
}

fn shield_dir(root: &Path) -> PathBuf {
    root.join("config")
        .join("boards")
        .join("shields")
        .join("m2r")
}

/// 空白区切りで `&...` トークンを 1 つのバインディングとして分割する
pub fn split_zmk_bindings(raw: &str) -> Vec<String> {
    // ブロックコメント・行コメントを除去
    let re_block = Regex::new(r"/\*[\s\S]*?\*/").unwrap();
    let no_block = re_block.replace_all(raw, " ");
    let re_line = Regex::new(r"//[^\n]*").unwrap();
    let clean = re_line.replace_all(&no_block, " ");

    let mut out = Vec::new();
    let mut current = String::new();
    for tok in clean.split_whitespace() {
        if tok.starts_with('&') {
            if !current.is_empty() {
                out.push(current.trim().to_string());
                current.clear();
            }
            current.push_str(tok);
        } else if !current.is_empty() {
            current.push(' ');
            current.push_str(tok);
        }
    }
    if !current.is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// 指定されたブロック名（例: "keymap"）の `{ ... }` 内側文字列を取り出す
fn extract_named_block<'a>(content: &'a str, name: &str) -> Option<&'a str> {
    let (start, end) = find_named_block_span(content, name)?;
    Some(&content[start..end])
}

/// 指定されたブロック名（例: "keymap"）の `{` の直後から対応する `}` の直前までのバイト範囲を返す
fn find_named_block_span(content: &str, name: &str) -> Option<(usize, usize)> {
    let re = Regex::new(&format!(r"(?m)\b{name}\s*\{{")).unwrap();
    let m = re.find(content)?;
    let bytes = content.as_bytes();
    let start = m.end();
    let mut depth = 1i32;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((start, i));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// ブロック直下の `[label:] child_name { ... };` を順に列挙する（ラベルがあればラベル名を優先）
fn iter_child_blocks(block: &str) -> Vec<(String, &str)> {
    let re_head = Regex::new(r"(?:([a-zA-Z0-9_]+)\s*:\s*)?([a-zA-Z0-9_]+)\s*\{").unwrap();
    let bytes = block.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(cap) = re_head.captures(&block[pos..]) else {
            break;
        };
        let whole = cap.get(0).unwrap();
        let name = cap
            .get(1)
            .or_else(|| cap.get(2))
            .unwrap()
            .as_str()
            .to_string();
        let body_start = pos + whole.end();
        let mut depth = 1i32;
        let mut i = body_start;
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        out.push((name, &block[body_start..i]));
                        pos = i + 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if depth != 0 {
            break;
        }
    }
    out
}

pub fn parse_keymap(content: &str) -> Vec<KeymapLayer> {
    let re_disp = Regex::new(r#"display-name\s*=\s*"([^"]*)""#).unwrap();
    let re_bind = Regex::new(r"bindings\s*=\s*<([\s\S]*?)>\s*;").unwrap();
    let re_sensor = Regex::new(r"sensor-bindings\s*=\s*<([\s\S]*?)>\s*;").unwrap();

    let scope = extract_named_block(content, "keymap").unwrap_or(content);
    let mut layers = Vec::new();

    for (id, body) in iter_child_blocks(scope) {
        let Some(bcap) = re_bind.captures(body) else {
            continue;
        };
        let display_name = re_disp
            .captures(body)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| id.clone());
        let mut bindings = split_zmk_bindings(&bcap[1]);
        while bindings.len() < 43 {
            bindings.push("&trans".to_string());
        }
        bindings.truncate(43);

        let sensor_bindings = re_sensor
            .captures(body)
            .map(|sc| sc[1].split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_else(|| "&inc_dec_kp C_VOL_UP C_VOL_DN".to_string());

        layers.push(KeymapLayer {
            studio_id: None,
            id,
            display_name,
            bindings,
            sensor_bindings,
        });
    }
    layers
}

fn render_keymap_body(layers: &[KeymapLayer]) -> String {
    let mut s = String::new();
    s.push_str("\n        compatible = \"zmk,keymap\";\n");

    for (idx, layer) in layers.iter().enumerate() {
        let mut id = layer
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>();
        if id.is_empty() {
            id = format!("layer_{idx}");
        }
        let disp = layer.display_name.replace('"', "");
        let b = |i: usize| -> &str {
            layer
                .bindings
                .get(i)
                .map(|v| v.as_str())
                .unwrap_or("&trans")
        };

        s.push_str(&format!("\n        {id} {{\n"));
        s.push_str(&format!("            display-name = \"{disp}\";\n"));
        s.push_str("            bindings = <\n");
        // Row 0: 0..5 (L) + 5..10 (R)
        s.push_str(&format!(
            "{:<11} {:<11} {:<11} {:<11} {:<11}                         {:<11} {:<11} {:<11} {:<11} {}\n",
            b(0), b(1), b(2), b(3), b(4), b(5), b(6), b(7), b(8), b(9)
        ));
        // Row 1: 10..16 (L+ENC) + 16..22 (R)
        s.push_str(&format!(
            "{:<11} {:<11} {:<11} {:<11} {:<11} {:<11}     {:<11} {:<11} {:<11} {:<11} {:<11} {}\n",
            b(10), b(11), b(12), b(13), b(14), b(15), b(16), b(17), b(18), b(19), b(20), b(21)
        ));
        // Row 2: 22..28 (L) + 28..34 (R)
        s.push_str(&format!(
            "{:<11} {:<11} {:<11} {:<11} {:<11} {:<11}     {:<11} {:<11} {:<11} {:<11} {:<11} {}\n",
            b(22), b(23), b(24), b(25), b(26), b(27), b(28), b(29), b(30), b(31), b(32), b(33)
        ));
        // Row 3: 34..40 (L) + 40,41,42 (R)
        s.push_str(&format!(
            "{:<11} {:<11} {:<11} {:<11} {:<11} {:<11}     {:<11} {:<11}                                     {}\n",
            b(34), b(35), b(36), b(37), b(38), b(39), b(40), b(41), b(42)
        ));
        s.push_str("            >;\n");
        if !layer.sensor_bindings.trim().is_empty() {
            s.push_str(&format!(
                "\n            sensor-bindings = <{}>;\n",
                layer.sensor_bindings.trim()
            ));
        }
        s.push_str("        };\n");
    }

    s.push_str("    ");
    s
}

/// m2r.keymap からエンコーダーの通常/高速スクロール量を読み取る
pub fn parse_encoder(content: &str) -> EncoderConfig {
    let re_normal = Regex::new(r"(?m)^#define\s+ZMK_POINTING_DEFAULT_SCRL_VAL\s+(\d+)").unwrap();
    let re_fast = Regex::new(r"(?m)^#define\s+M2R_ENCODER_SCROLL_FAST_VAL\s+(\d+)").unwrap();
    let scroll_normal = re_normal
        .captures(content)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(100);
    let scroll_fast = re_fast
        .captures(content)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(300);
    EncoderConfig {
        scroll_normal,
        scroll_fast,
    }
}

/// m2r.keymap から `macros { ... };` ブロックの定義を読み取る
pub fn parse_macros(content: &str) -> Vec<KeymapMacro> {
    let Some(scope) = extract_named_block(content, "macros") else {
        return Vec::new();
    };
    let re_disp = Regex::new(r#"display-name\s*=\s*"([^"]*)""#).unwrap();
    let re_wait = Regex::new(r"wait-ms\s*=\s*<(\d+)>\s*;").unwrap();
    let re_tap = Regex::new(r"tap-ms\s*=\s*<(\d+)>\s*;").unwrap();
    let re_bind = Regex::new(r"bindings\s*=\s*([\s\S]*?);").unwrap();

    let mut out = Vec::new();
    for (id, body) in iter_child_blocks(scope) {
        let Some(bcap) = re_bind.captures(body) else {
            continue;
        };
        let display_name = re_disp
            .captures(body)
            .map(|c| c[1].to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let wait_ms = re_wait
            .captures(body)
            .and_then(|c| c[1].parse::<u32>().ok())
            .unwrap_or(10);
        let tap_ms = re_tap
            .captures(body)
            .and_then(|c| c[1].parse::<u32>().ok())
            .unwrap_or(10);
        let normalized = bcap[1].replace(['<', '>', ','], " ");
        let bindings = split_zmk_bindings(&normalized);
        out.push(KeymapMacro {
            id,
            display_name,
            wait_ms,
            tap_ms,
            bindings,
        });
    }
    out
}

fn sanitize_macro_id(raw: &str, idx: usize) -> String {
    let mut id: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if id.is_empty() {
        id = format!("m2r_m{}", idx + 1);
    }
    if id.as_bytes()[0].is_ascii_digit() {
        id.insert_str(0, "m_");
    }
    // Zephyr の Z_DEVICE_MAX_NAME_LEN 制限を超えないように短縮
    id.truncate(24);
    id
}

fn render_macros_body(macros: &[KeymapMacro]) -> String {
    let mut s = String::new();
    for (idx, m) in macros.iter().enumerate() {
        let id = sanitize_macro_id(&m.id, idx);
        let disp = m.display_name.replace('"', "").replace('\n', " ");
        let wait_ms = m.wait_ms.clamp(0, 500);
        let tap_ms = m.tap_ms.clamp(0, 500);
        let binds = if m.bindings.is_empty() {
            "&none".to_string()
        } else {
            m.bindings
                .iter()
                .map(|b| b.trim())
                .filter(|b| !b.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        s.push_str(&format!("\n        {id}: {id} {{\n"));
        s.push_str("            compatible = \"zmk,behavior-macro\";\n");
        s.push_str("            #binding-cells = <0>;\n");
        if !disp.is_empty() {
            s.push_str(&format!("            display-name = \"{disp}\";\n"));
        }
        s.push_str(&format!("            wait-ms = <{wait_ms}>;\n"));
        s.push_str(&format!("            tap-ms = <{tap_ms}>;\n"));
        s.push_str(&format!("            bindings = <{binds}>;\n"));
        s.push_str("        };\n");
    }
    s.push_str("    ");
    s
}

/// M2R 動的エンコーダービヘイビア一覧（m2r,behavior-encoder / m2r,behavior-encoder-var）。
/// 既存 m2r.keymap の保存時に不足していれば自動補完し、旧 zmk,behavior-sensor-rotate 定義も更新する。
const M2R_ENCODER_BEHAVIORS: &[(&str, &str)] = &[
    (
        "scroll_up_down",
        "\n        scroll_up_down: behavior_sensor_rotate_mouse_wheel_up_down {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <1>;\n            scroll-val = <ZMK_POINTING_DEFAULT_SCRL_VAL>;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "scroll_up_down_rev",
        "\n        scroll_up_down_rev: behavior_scroll_up_down_rev {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <1>;\n            invert;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "scroll_up_down_fast",
        "\n        scroll_up_down_fast: behavior_scroll_up_down_fast {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <2>;\n            scroll-val = <M2R_ENCODER_SCROLL_FAST_VAL>;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "scroll_up_down_fast_rev",
        "\n        scroll_up_down_fast_rev: behavior_scroll_up_down_fast_rev {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <2>;\n            invert;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "win_switcher",
        "\n        win_switcher: behavior_win_switcher {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <3>;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "win_switcher_rev",
        "\n        win_switcher_rev: behavior_win_switcher_rev {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <3>;\n            invert;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "enc_none",
        "\n        enc_none: behavior_enc_none {\n            compatible = \"m2r,behavior-encoder\";\n            #sensor-binding-cells = <0>;\n            default-mode = <12>;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "m2r_enc_kp",
        "\n        m2r_enc_kp: behavior_m2r_enc_kp {\n            compatible = \"m2r,behavior-encoder-var\";\n            #sensor-binding-cells = <2>;\n            tap-ms = <20>;\n            kp-behavior = <&kp>;\n            scroll-behavior = <&msc>;\n        };\n",
    ),
    (
        "os_kp",
        "\n        os_kp: behavior_m2r_os_kp {\n            compatible = \"m2r,behavior-os-kp\";\n            #binding-cells = <2>;\n        };\n",
    ),
    (
        "os_app_switch",
        "\n        os_app_switch: behavior_m2r_os_app_switch {\n            compatible = \"m2r,behavior-os-kp-preset\";\n            #binding-cells = <0>;\n            win-keycode = <LA(TAB)>;\n            mac-keycode = <LG(TAB)>;\n        };\n",
    ),
    (
        "lt_desk_gesture",
        "\n        lt_desk_gesture: behavior_lt_desk_gesture {\n            compatible = \"zmk,behavior-hold-tap\";\n            #binding-cells = <2>;\n            flavor = \"balanced\";\n            tapping-term-ms = <200>;\n            quick-tap-ms = <150>;\n            bindings = <&mo>, <&os_app_switch>;\n        };\n",
    ),
];

/// behaviors ブロック内の旧 scroll_up_down / scroll_up_down_fast (zmk,behavior-sensor-rotate) を
/// 動的制御対応の m2r,behavior-encoder へアップグレードし、不足ビヘイビアを補完する。
fn ensure_m2r_encoder_behaviors(text: &mut String) {
    // 1. behaviors ブロックが無ければ keymap ブロック直前に作成
    if find_named_block_span(text, "behaviors").is_none() {
        let re_keymap = Regex::new(r"(?m)^([ \t]*)keymap\s*\{").unwrap();
        if let Some(m) = re_keymap.find(text) {
            text.insert_str(m.start(), "    behaviors {\n    };\n\n");
        } else {
            return;
        }
    }

    // 2. 旧 scroll_up_down / scroll_up_down_fast の zmk,behavior-sensor-rotate 定義を置換
    if let Some((b_start, b_end)) = find_named_block_span(text, "behaviors") {
        let mut body = text[b_start..b_end].to_string();
        for (label, def) in [M2R_ENCODER_BEHAVIORS[0], M2R_ENCODER_BEHAVIORS[2]] {
            let re_old = Regex::new(&format!(
                r"(?s)[ \t]*{label}\s*:\s*[a-zA-Z0-9_]+\s*\{{[^{{}}]*zmk,behavior-sensor-rotate[^{{}}]*\}}\s*;"
            ))
            .unwrap();
            if re_old.is_match(&body) {
                let replacement = def.trim_start_matches('\n').trim_end_matches('\n');
                body = re_old.replace(&body, replacement).into_owned();
            }
        }

        // 3. 未定義の M2R エンコーダービヘイビアを末尾へ追加
        let mut additions = String::new();
        for (label, def) in M2R_ENCODER_BEHAVIORS {
            let needle = format!("{label}:");
            if !body.contains(&needle) {
                additions.push_str(def);
            }
        }
        if !additions.is_empty() {
            let trim_end = body.trim_end_matches(' ').len();
            body.replace_range(trim_end.., &format!("{additions}    "));
        }

        text.replace_range(b_start..b_end, &body);
    }
}

/// 既存 m2r.keymap のカスタム behaviors / combos / &mt / &lt 等を保持したまま
/// エンコーダー速度定数、`macros { ... }`、`keymap { ... }` を更新する
pub fn update_keymap_preserving_preamble(
    existing: &str,
    layers: &[KeymapLayer],
    encoder: &EncoderConfig,
    macros: &[KeymapMacro],
    studio_enabled: bool,
) -> String {
    let mut text = existing.to_string();

    // 1. 通常スクロール量マクロを更新 (無ければ pointing.h の直前に挿入)
    let normal_val = encoder.scroll_normal.clamp(10, 1000);
    let fast_val = encoder.scroll_fast.clamp(10, 1500);
    let re_normal =
        Regex::new(r"(?m)^(#define\s+ZMK_POINTING_DEFAULT_SCRL_VAL\s+)\d+").unwrap();
    if re_normal.is_match(&text) {
        text = re_normal
            .replace(&text, format!("${{1}}{normal_val}"))
            .into_owned();
    } else if text.contains("#include <dt-bindings/zmk/pointing.h>") {
        text = text.replacen(
            "#include <dt-bindings/zmk/pointing.h>",
            &format!(
                "#define ZMK_POINTING_DEFAULT_SCRL_VAL {normal_val}\n#include <dt-bindings/zmk/pointing.h>"
            ),
            1,
        );
    }

    // 2. 高速スクロール量マクロを更新 (無ければ通常スクロール量の直後に挿入)
    let re_fast = Regex::new(r"(?m)^(#define\s+M2R_ENCODER_SCROLL_FAST_VAL\s+)\d+").unwrap();
    if re_fast.is_match(&text) {
        text = re_fast
            .replace(&text, format!("${{1}}{fast_val}"))
            .into_owned();
    } else {
        let re_normal_line =
            Regex::new(r"(?m)^(#define\s+ZMK_POINTING_DEFAULT_SCRL_VAL\s+\d+)").unwrap();
        if re_normal_line.is_match(&text) {
            text = re_normal_line
                .replace(
                    &text,
                    format!("$1\n#define M2R_ENCODER_SCROLL_FAST_VAL {fast_val}"),
                )
                .into_owned();
        }
    }

    // 3. M2R 動的エンコーダービヘイビア一式 (scroll_up_down / win_switcher / m2r_enc_kp 等) を確保
    ensure_m2r_encoder_behaviors(&mut text);

    // 4. macros { ... }; ブロックの更新・挿入・削除
    if let Some((m_start, m_end)) = find_named_block_span(&text, "macros") {
        if macros.is_empty() {
            // `macros { ... };` ブロック全体を削除
            let re_macros_head = Regex::new(r"(?m)^[ \t]*macros\s*\{$").unwrap();
            let rm_start = re_macros_head
                .find(&text[..m_start])
                .map(|m| m.start())
                .unwrap_or_else(|| text[..m_start].rfind("macros").unwrap_or(m_start));
            let mut rm_end = m_end + 1;
            if text.as_bytes().get(rm_end) == Some(&b';') {
                rm_end += 1;
            }
            while matches!(text.as_bytes().get(rm_end), Some(b'\r' | b'\n')) {
                rm_end += 1;
            }
            text.replace_range(rm_start..rm_end, "");
        } else {
            text.replace_range(m_start..m_end, &render_macros_body(macros));
        }
    } else if !macros.is_empty() {
        let re_keymap = Regex::new(r"(?m)^([ \t]*)keymap\s*\{").unwrap();
        if let Some(m) = re_keymap.find(&text) {
            let block = format!("    macros {{{}}};\n\n", render_macros_body(macros));
            text.insert_str(m.start(), &block);
        }
    }

    if let Some((start, end)) = find_named_block_span(&text, "keymap") {
        let mut out = String::with_capacity(text.len() + 256);
        out.push_str(&text[..start]);
        out.push_str(&render_keymap_body(layers));
        out.push_str(&text[end..]);
        out
    } else {
        render_keymap(layers, studio_enabled)
    }
}

pub fn render_keymap(layers: &[KeymapLayer], studio_enabled: bool) -> String {
    let mut s = String::new();
    s.push_str("/*\n");
    s.push_str(" * M2R のキーマップ (M2R Console により管理)。\n");
    s.push_str(" * bindings の順は m2r.dtsi の default_transform の map の順 (43 キー)。\n");
    s.push_str(" */\n\n");
    s.push_str("#define ZMK_POINTING_DEFAULT_SCRL_VAL 100\n");
    s.push_str("#define M2R_ENCODER_SCROLL_FAST_VAL 300\n\n");
    s.push_str("#include <behaviors.dtsi>\n");
    s.push_str("#include <dt-bindings/zmk/keys.h>\n");
    s.push_str("#include <dt-bindings/zmk/pointing.h>\n");
    s.push_str("#include <dt-bindings/zmk/bt.h>\n");
    s.push_str("#include <dt-bindings/zmk/outputs.h>\n\n");

    s.push_str("/ {\n");
    if studio_enabled {
        // 左右親指の内側 2 キー同時押し等で Studio Unlock を呼べるコンボを自動付与
        s.push_str("    combos {\n");
        s.push_str("        compatible = \"zmk,combos\";\n");
        s.push_str("        combo_studio_unlock {\n");
        s.push_str("            timeout-ms = <200>;\n");
        s.push_str("            key-positions = <0 9>; /* Q + P 同時押しで Studio Unlock */\n");
        s.push_str("            bindings = <&studio_unlock>;\n");
        s.push_str("        };\n");
        s.push_str("    };\n\n");
    }

    s.push_str("    behaviors {");
    for (_, def) in M2R_ENCODER_BEHAVIORS {
        s.push_str(def);
    }
    s.push_str("    };\n\n");

    s.push_str("    keymap {");
    s.push_str(&render_keymap_body(layers));
    s.push_str("};\n");
    s.push_str("};\n");
    s
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

/// 水平・垂直の目標 CPI (200〜3200) から、センサー実 CPI (200 刻み切り上げ) と
/// 各軸の ZMK スケーラー分数 (mul, div) を計算する。等倍なら None。
pub fn compute_sensor_and_scalers(
    cpi_x: u32,
    cpi_y: u32,
) -> (u32, Option<(u32, u32)>, Option<(u32, u32)>) {
    let x = cpi_x.clamp(200, 3200);
    let y = cpi_y.clamp(200, 3200);
    // PMW3610 のネイティブ解像度は 200 CPI 刻み。高い軸に合わせて切り上げ、
    // 低い軸を端数保持スケーラーでダウンサンプリングする。
    let hw_cpi = (x.max(y).div_ceil(200) * 200).clamp(200, 3200);
    let scale_x = if x != hw_cpi {
        let g = gcd(x, hw_cpi);
        Some((x / g, hw_cpi / g))
    } else {
        None
    };
    let scale_y = if y != hw_cpi {
        let g = gcd(y, hw_cpi);
        Some((y / g, hw_cpi / g))
    } else {
        None
    };
    (hw_cpi, scale_x, scale_y)
}

fn parse_u32_list(raw: &str) -> Vec<u32> {
    raw.split_whitespace()
        .filter_map(|t| t.parse::<u32>().ok())
        .collect()
}

fn format_u32_list(nums: &[u32]) -> String {
    nums.iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// ブロック直下の `child_name { ... };` の名前と `{` の直後〜`}` の直前のバイト範囲を返す
fn iter_child_block_spans(block: &str) -> Vec<(String, usize, usize, usize)> {
    let re_head = Regex::new(r"([a-zA-Z0-9_]+)\s*\{").unwrap();
    let bytes = block.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(cap) = re_head.captures(&block[pos..]) else {
            break;
        };
        let whole = cap.get(0).unwrap();
        let node_start = pos + whole.start();
        let name = cap[1].to_string();
        let body_start = pos + whole.end();
        let mut depth = 1i32;
        let mut i = body_start;
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        out.push((name, node_start, body_start, i));
                        pos = i + 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if depth != 0 {
            break;
        }
    }
    out
}

pub fn parse_trackball(overlay: &str) -> TrackballConfig {
    let re_cpi = Regex::new(r"cpi\s*=\s*<(\d+)>\s*;").unwrap();
    let re_listener = Regex::new(
        r"device\s*=\s*<&trackball>\s*;(?:\s*input-processors\s*=\s*([^;]+);)?",
    )
    .unwrap();
    let re_temp = Regex::new(r"&zip_(?:m2r_)?temp_layer\s+(\d+)\s+(\d+)").unwrap();
    let re_x_scaler = Regex::new(r"&zip_x_scaler\s+(\d+)\s+(\d+)").unwrap();
    let re_y_scaler = Regex::new(r"&zip_y_scaler\s+(\d+)\s+(\d+)").unwrap();
    let re_layers = Regex::new(r"layers\s*=\s*<([^>]*)>\s*;").unwrap();
    let re_scroll_scaler = Regex::new(r"&zip_scroll_scaler\s+(\d+)\s+(\d+)").unwrap();
    let re_gesture_proc = Regex::new(r"&(zip_gesture_[a-zA-Z0-9_]+)").unwrap();
    let re_stroke = Regex::new(r"stroke-size\s*=\s*<(\d+)>\s*;").unwrap();
    let re_cooldown = Regex::new(r"gesture-cooldown-ms\s*=\s*<(\d+)>\s*;").unwrap();
    let re_pattern = Regex::new(r"pattern\s*=\s*<GESTURE_(UP|DOWN|LEFT|RIGHT)>\s*;").unwrap();
    let re_bind = Regex::new(r"bindings\s*=\s*<([^>]*)>\s*;").unwrap();

    let cpi = re_cpi
        .captures(overlay)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(600);
    let swap_xy = Regex::new(r"(?m)^\s*swap-xy\s*;").unwrap().is_match(overlay);
    let invert_x = Regex::new(r"(?m)^\s*invert-x\s*;").unwrap().is_match(overlay);
    let invert_y = Regex::new(r"(?m)^\s*invert-y\s*;").unwrap().is_match(overlay);

    let base_procs = re_listener
        .captures(overlay)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str())
        .unwrap_or("");

    let scale_axis = |re: &Regex| -> u32 {
        if let Some(cap) = re.captures(base_procs) {
            let mul = cap[1].parse::<u32>().unwrap_or(1);
            let div = cap[2].parse::<u32>().unwrap_or(1);
            if div > 0 {
                return ((cpi as u64 * mul as u64 + (div as u64) / 2) / div as u64) as u32;
            }
        }
        cpi
    };
    let cpi_x = scale_axis(&re_x_scaler);
    let cpi_y = scale_axis(&re_y_scaler);

    let (automouse_enabled, automouse_layer, automouse_timeout_ms) =
        if let Some(cap) = re_temp.captures(base_procs) {
            (
                true,
                cap[1].parse::<u32>().unwrap_or(1),
                cap[2].parse::<u32>().unwrap_or(600),
            )
        } else {
            (false, 1, 600)
        };

    // trackball_listener の子ノードからスクロール & ジェスチャ設定を読み取る
    let mut scroll_layers = Vec::new();
    let mut scroll_scale_mul = 1u32;
    let mut scroll_scale_div = 12u32;
    let mut scroll_invert_x = false;
    let mut scroll_invert_y = false;
    let mut gestures = Vec::new();

    if let Some(listener_body) = extract_named_block(overlay, "trackball_listener") {
        for (name, body) in iter_child_blocks(listener_body) {
            if name == "scroller" {
                if let Some(cap) = re_layers.captures(body) {
                    scroll_layers = parse_u32_list(&cap[1]);
                }
                if let Some(cap) = re_scroll_scaler.captures(body) {
                    scroll_scale_mul = cap[1].parse::<u32>().unwrap_or(1).max(1);
                    scroll_scale_div = cap[2].parse::<u32>().unwrap_or(12).max(1);
                }
                scroll_invert_x = body.contains("INPUT_TRANSFORM_X_INVERT");
                scroll_invert_y = body.contains("INPUT_TRANSFORM_Y_INVERT");
            } else if let Some(pcap) = re_gesture_proc.captures(body) {
                let processor_id = pcap[1].to_string();
                let layers = re_layers
                    .captures(body)
                    .map(|c| parse_u32_list(&c[1]))
                    .unwrap_or_default();
                let mut stroke_size = 220u32;
                let mut cooldown_ms = 400u32;
                let mut up = String::new();
                let mut down = String::new();
                let mut left = String::new();
                let mut right = String::new();

                if let Some(proc_body) = extract_named_block(overlay, &processor_id) {
                    if let Some(c) = re_stroke.captures(proc_body) {
                        stroke_size = c[1].parse::<u32>().unwrap_or(220);
                    }
                    if let Some(c) = re_cooldown.captures(proc_body) {
                        cooldown_ms = c[1].parse::<u32>().unwrap_or(400);
                    }
                    for (_, gbody) in iter_child_blocks(proc_body) {
                        let Some(pat) = re_pattern.captures(gbody) else {
                            continue;
                        };
                        let binding = re_bind
                            .captures(gbody)
                            .map(|b| b[1].trim().to_string())
                            .unwrap_or_default();
                        match &pat[1] {
                            "UP" => up = binding,
                            "DOWN" => down = binding,
                            "LEFT" => left = binding,
                            "RIGHT" => right = binding,
                            _ => {}
                        }
                    }
                }

                gestures.push(TrackballGestureConfig {
                    id: name,
                    processor_id,
                    layers,
                    stroke_size,
                    cooldown_ms,
                    up,
                    down,
                    left,
                    right,
                });
            }
        }
    }

    TrackballConfig {
        cpi,
        cpi_x,
        cpi_y,
        swap_xy,
        invert_x,
        invert_y,
        automouse_enabled,
        automouse_layer,
        automouse_timeout_ms,
        scroll_layers,
        scroll_scale_mul,
        scroll_scale_div,
        scroll_invert_x,
        scroll_invert_y,
        gestures,
    }
}

fn update_gesture_processor_block(proc_body: &str, g: &TrackballGestureConfig) -> String {
    let re_stroke = Regex::new(r"(stroke-size\s*=\s*<)\d+(>\s*;)").unwrap();
    let re_cooldown = Regex::new(r"(gesture-cooldown-ms\s*=\s*<)\d+(>\s*;)").unwrap();
    let re_pattern = Regex::new(r"pattern\s*=\s*<GESTURE_(UP|DOWN|LEFT|RIGHT)>\s*;").unwrap();
    let re_bind = Regex::new(r"(bindings\s*=\s*<)[^>]+(>\s*;)").unwrap();

    let mut body = re_stroke
        .replace(proc_body, format!("${{1}}{}${{2}}", g.stroke_size.clamp(60, 800)))
        .into_owned();
    body = re_cooldown
        .replace(&body, format!("${{1}}{}${{2}}", g.cooldown_ms.clamp(50, 2000)))
        .into_owned();

    // 各方向ノードの bindings を後ろから置換してバイトオフセットを維持
    let spans = iter_child_block_spans(&body);
    for (_, _, b_start, b_end) in spans.into_iter().rev() {
        let sub = &body[b_start..b_end];
        let Some(pat) = re_pattern.captures(sub) else {
            continue;
        };
        let next_bind = match &pat[1] {
            "UP" => g.up.trim(),
            "DOWN" => g.down.trim(),
            "LEFT" => g.left.trim(),
            "RIGHT" => g.right.trim(),
            _ => continue,
        };
        if next_bind.is_empty() {
            continue;
        }
        let replaced = re_bind
            .replace(sub, format!("${{1}}{next_bind}${{2}}"))
            .into_owned();
        body.replace_range(b_start..b_end, &replaced);
    }
    body
}

pub fn update_trackball_overlay(overlay: &str, cfg: &TrackballConfig) -> String {
    let mut text = overlay.to_string();

    let target_x = if cfg.cpi_x > 0 { cfg.cpi_x } else { cfg.cpi };
    let target_y = if cfg.cpi_y > 0 { cfg.cpi_y } else { cfg.cpi };
    let (hw_cpi, scale_x, scale_y) = compute_sensor_and_scalers(target_x, target_y);

    // input-processors / input_transform 用インクルードの整理
    let temp_inc = "#include <input/processors.dtsi>";
    if (cfg.automouse_enabled
        || scale_x.is_some()
        || scale_y.is_some()
        || !cfg.scroll_layers.is_empty())
        && !text.contains(temp_inc)
    {
        text = text.replacen(
            "#include <zephyr/dt-bindings/input/input-event-codes.h>",
            &format!("#include <zephyr/dt-bindings/input/input-event-codes.h>\n{temp_inc}"),
            1,
        );
    }
    let transform_inc = "#include <dt-bindings/zmk/input_transform.h>";
    if !cfg.scroll_layers.is_empty()
        && (cfg.scroll_invert_x || cfg.scroll_invert_y)
        && !text.contains(transform_inc)
    {
        text = text.replacen(temp_inc, &format!("{temp_inc}\n{transform_inc}"), 1);
    }

    // cpi 更新
    let re_cpi = Regex::new(r"cpi\s*=\s*<\d+>\s*;").unwrap();
    text = re_cpi
        .replace(&text, format!("cpi = <{hw_cpi}>;"))
        .to_string();

    // swap-xy / invert-x / invert-y 行を一旦除去して cpi の直後に整列出力
    let re_flags = Regex::new(r"(?m)^\s*(swap-xy|invert-x|invert-y)\s*;\r?\n?").unwrap();
    text = re_flags.replace_all(&text, "").to_string();

    let mut flag_lines = String::new();
    if cfg.swap_xy {
        flag_lines.push_str("\n        swap-xy;");
    }
    if cfg.invert_x {
        flag_lines.push_str("\n        invert-x;");
    }
    if cfg.invert_y {
        flag_lines.push_str("\n        invert-y;");
    }
    if !flag_lines.is_empty() {
        let needle = format!("cpi = <{hw_cpi}>;");
        text = text.replacen(&needle, &format!("{needle}{flag_lines}"), 1);
    }

    // device 直後の処理だけを更新する。子ノードの設定や独自プロセッサは維持する。
    let listener = Regex::new(
        r"(device\s*=\s*<&trackball>\s*;)(?:\s*input-processors\s*=\s*([^;]+);)?",
    )
    .unwrap();
    let temp = if text.contains("zip_m2r_temp_layer:") { "zip_m2r_temp_layer" } else { "zip_temp_layer" };
    text = listener
        .replace(&text, |caps: &regex::Captures| {
            let mut processors = Vec::new();
            if cfg.automouse_enabled {
                processors.push(format!(
                    "<&{temp} {} {}>",
                    cfg.automouse_layer, cfg.automouse_timeout_ms
                ));
            }
            if let Some((mul, div)) = scale_x {
                processors.push(format!("<&zip_x_scaler {mul} {div}>"));
            }
            if let Some((mul, div)) = scale_y {
                processors.push(format!("<&zip_y_scaler {mul} {div}>"));
            }
            if let Some(current) = caps.get(2) {
                for entry in current.as_str().split(',').map(str::trim) {
                    if !entry.contains("&zip_temp_layer") && !entry.contains("&zip_m2r_temp_layer")
                        && !entry.contains("&zip_x_scaler")
                        && !entry.contains("&zip_y_scaler")
                    {
                        processors.push(entry.to_owned());
                    }
                }
            }
            let mut result = caps[1].to_owned();
            if !processors.is_empty() {
                result.push_str(&format!(
                    "\n        input-processors = {};",
                    processors.join(", ")
                ));
            }
            result
        })
        .into_owned();

    // trackball_listener 内の scroller / gesture_* 子ノードを更新
    let re_layers = Regex::new(r"(layers\s*=\s*<)[^>]+(>\s*;)").unwrap();
    let re_scroll_procs = Regex::new(r"(input-processors\s*=\s*)[^;]+(;)").unwrap();

    if let Some((l_start, l_end)) = find_named_block_span(&text, "trackball_listener") {
        let mut l_body = text[l_start..l_end].to_string();
        let mut sorted_scroll = cfg.scroll_layers.clone();
        sorted_scroll.sort_unstable();
        sorted_scroll.dedup();
        let smul = cfg.scroll_scale_mul.max(1);
        let sdiv = cfg.scroll_scale_div.max(1);
        let mut scroll_proc_list = vec!["<&zip_xy_to_scroll_mapper>".to_string()];
        match (cfg.scroll_invert_x, cfg.scroll_invert_y) {
            (true, true) => scroll_proc_list.push(
                "<&zip_scroll_transform (INPUT_TRANSFORM_X_INVERT | INPUT_TRANSFORM_Y_INVERT)>"
                    .to_string(),
            ),
            (true, false) => {
                scroll_proc_list.push("<&zip_scroll_transform INPUT_TRANSFORM_X_INVERT>".to_string())
            }
            (false, true) => {
                scroll_proc_list.push("<&zip_scroll_transform INPUT_TRANSFORM_Y_INVERT>".to_string())
            }
            (false, false) => {}
        }
        scroll_proc_list.push("<&zip_m2r_os_scroll>".to_string());
        scroll_proc_list.push(format!("<&zip_scroll_scaler {smul} {sdiv}>"));
        let scroll_procs_joined = scroll_proc_list.join(", ");

        let spans = iter_child_block_spans(&l_body);
        let mut found_scroller = false;
        for (name, node_start, b_start, b_end) in spans.into_iter().rev() {
            if name == "scroller" {
                found_scroller = true;
                if sorted_scroll.is_empty() {
                    // ブロック末尾の `;` と直前のインデントを含めて削除
                    let mut rm_start = node_start;
                    while rm_start > 0 && l_body.as_bytes()[rm_start - 1] == b' ' {
                        rm_start -= 1;
                    }
                    let mut rm_end = b_end + 1;
                    if l_body.as_bytes().get(rm_end) == Some(&b';') {
                        rm_end += 1;
                    }
                    if l_body.as_bytes().get(rm_end) == Some(&b'\r') {
                        rm_end += 1;
                    }
                    if l_body.as_bytes().get(rm_end) == Some(&b'\n') {
                        rm_end += 1;
                    }
                    l_body.replace_range(rm_start..rm_end, "");
                } else {
                    let sub = &l_body[b_start..b_end];
                    let layers_str = format_u32_list(&sorted_scroll);
                    let mut updated = re_layers
                        .replace(sub, format!("${{1}}{layers_str}${{2}}"))
                        .into_owned();
                    if re_scroll_procs.is_match(&updated) {
                        updated = re_scroll_procs
                            .replace(&updated, format!("${{1}}{scroll_procs_joined}${{2}}"))
                            .into_owned();
                    }
                    l_body.replace_range(b_start..b_end, &updated);
                }
            } else if let Some(g) = cfg.gestures.iter().find(|g| g.id == name) {
                if !g.layers.is_empty() {
                    let mut gl = g.layers.clone();
                    gl.sort_unstable();
                    gl.dedup();
                    let sub = &l_body[b_start..b_end];
                    let updated = re_layers
                        .replace(sub, format!("${{1}}{}${{2}}", format_u32_list(&gl)))
                        .into_owned();
                    l_body.replace_range(b_start..b_end, &updated);
                }
            }
        }

        // scroller が無くて scroll_layers が指定された場合は新規挿入
        if !found_scroller && !sorted_scroll.is_empty() {
            let layers_str = format_u32_list(&sorted_scroll);
            let snippet = format!(
                "\n        scroller {{\n            layers = <{layers_str}>;\n            input-processors = {scroll_procs_joined};\n        }};\n    "
            );
            let trim_end = l_body.trim_end_matches(' ').len();
            l_body.replace_range(trim_end.., &snippet);
        }

        text.replace_range(l_start..l_end, &l_body);
    }

    // scroller で <&zip_m2r_os_scroll> を使う場合、未定義ならルートブロック先頭へ補完する
    if !cfg.scroll_layers.is_empty() && !text.contains("zip_m2r_os_scroll:") {
        let re_root = Regex::new(r"(?m)^/\s*\{\r?\n").unwrap();
        if let Some(m) = re_root.find(&text) {
            let def = "    /* macOS 接続かつ反転オプション有効時のみトラックボールのスクロール方向を反転 */\n    zip_m2r_os_scroll: zip_m2r_os_scroll {\n        compatible = \"m2r,input-processor-os-scroll\";\n        #input-processor-cells = <0>;\n    };\n\n";
            text.insert_str(m.end(), def);
        }
    }

    // ルート内の各 zip_gesture_* プロセッサ定義を更新
    for g in &cfg.gestures {
        if let Some((p_start, p_end)) = find_named_block_span(&text, &g.processor_id) {
            let updated_proc = update_gesture_processor_block(&text[p_start..p_end], g);
            text.replace_range(p_start..p_end, &updated_proc);
        }
    }

    text
}

fn get_conf_u32(text: &str, key: &str, default: u32) -> u32 {
    let re = Regex::new(&format!(r"(?m)^{key}=(\d+)\s*$")).unwrap();
    re.captures(text)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(default)
}

fn get_conf_bool(text: &str, key: &str, default: bool) -> bool {
    let re = Regex::new(&format!(r"(?m)^{key}=([yn])\s*$")).unwrap();
    re.captures(text)
        .map(|c| &c[1] == "y")
        .unwrap_or(default)
}

fn set_conf_kv(text: &str, key: &str, value: &str) -> String {
    let re = Regex::new(&format!(r"(?m)^{key}=.*$")).unwrap();
    let line = format!("{key}={value}");
    if re.is_match(text) {
        re.replace_all(text, line.as_str()).to_string()
    } else {
        let mut out = text.trim_end().to_string();
        out.push('\n');
        out.push_str(&line);
        out.push('\n');
        out
    }
}

pub fn load_bundle(root: &Path) -> Result<ZmkConfigBundle, String> {
    let dir = shield_dir(root);
    let keymap_txt = fs::read_to_string(dir.join("m2r.keymap"))
        .map_err(|e| format!("m2r.keymap の読み込みに失敗: {e}"))?;
    let right_ovl = fs::read_to_string(dir.join("m2r_right.overlay"))
        .map_err(|e| format!("m2r_right.overlay の読み込みに失敗: {e}"))?;
    let right_conf = fs::read_to_string(dir.join("m2r_right.conf"))
        .map_err(|e| format!("m2r_right.conf の読み込みに失敗: {e}"))?;

    let led = LedConfig {
        enabled: get_conf_bool(&right_conf, "CONFIG_RGBLED_WIDGET", true),
        level_high: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_HIGH", 80) as u8,
        level_low: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_LOW", 20) as u8,
        level_critical: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_CRITICAL", 5)
            as u8,
        color_high: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_HIGH", 2) as u8,
        color_medium: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_MEDIUM", 3)
            as u8,
        color_low: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_LOW", 1) as u8,
        blink_ms: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_BATTERY_BLINK_MS", 2000),
        conn_blink_ms: get_conf_u32(&right_conf, "CONFIG_RGBLED_WIDGET_CONN_BLINK_MS", 1000),
    };

    Ok(ZmkConfigBundle {
        config_root: root.to_string_lossy().to_string(),
        layers: parse_keymap(&keymap_txt),
        macros: parse_macros(&keymap_txt),
        trackball: parse_trackball(&right_ovl),
        encoder: parse_encoder(&keymap_txt),
        led,
        sleep_enabled: get_conf_bool(&right_conf, "CONFIG_ZMK_SLEEP", true),
        studio_enabled: get_conf_bool(&right_conf, "CONFIG_ZMK_STUDIO", false),
    })
}

pub fn save_bundle(root: &Path, bundle: &ZmkConfigBundle) -> Result<(), String> {
    let dir = shield_dir(root);

    // 1. m2r.keymap（既存の behaviors / combos 等を保持してエンコーダー定数・macros・keymap を更新）
    let km_path = dir.join("m2r.keymap");
    let km = match fs::read_to_string(&km_path) {
        Ok(existing) => update_keymap_preserving_preamble(
            &existing,
            &bundle.layers,
            &bundle.encoder,
            &bundle.macros,
            bundle.studio_enabled,
        ),
        Err(_) => render_keymap(&bundle.layers, bundle.studio_enabled),
    };
    fs::write(&km_path, km).map_err(|e| format!("m2r.keymap の保存に失敗: {e}"))?;

    // 2. m2r_right.overlay
    let ovl_path = dir.join("m2r_right.overlay");
    let orig_ovl = fs::read_to_string(&ovl_path)
        .map_err(|e| format!("m2r_right.overlay の読み込みに失敗: {e}"))?;
    let updated_ovl = update_trackball_overlay(&orig_ovl, &bundle.trackball);
    fs::write(&ovl_path, updated_ovl)
        .map_err(|e| format!("m2r_right.overlay の保存に失敗: {e}"))?;

    // 3. m2r_left.conf & m2r_right.conf
    let apply_common_conf = |mut txt: String| -> String {
        txt = set_conf_kv(
            &txt,
            "CONFIG_ZMK_SLEEP",
            if bundle.sleep_enabled { "y" } else { "n" },
        );
        txt = set_conf_kv(
            &txt,
            "CONFIG_RGBLED_WIDGET",
            if bundle.led.enabled { "y" } else { "n" },
        );
        if bundle.led.enabled {
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_HIGH",
                &bundle.led.level_high.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_LOW",
                &bundle.led.level_low.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_LEVEL_CRITICAL",
                &bundle.led.level_critical.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_HIGH",
                &bundle.led.color_high.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_MEDIUM",
                &bundle.led.color_medium.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_COLOR_LOW",
                &bundle.led.color_low.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_BATTERY_BLINK_MS",
                &bundle.led.blink_ms.to_string(),
            );
            txt = set_conf_kv(
                &txt,
                "CONFIG_RGBLED_WIDGET_CONN_BLINK_MS",
                &bundle.led.conn_blink_ms.to_string(),
            );
        }
        txt
    };

    let left_path = dir.join("m2r_left.conf");
    let left_txt = fs::read_to_string(&left_path).unwrap_or_default();
    fs::write(&left_path, apply_common_conf(left_txt))
        .map_err(|e| format!("m2r_left.conf の保存に失敗: {e}"))?;

    let right_path = dir.join("m2r_right.conf");
    let mut right_txt = apply_common_conf(fs::read_to_string(&right_path).unwrap_or_default());
    right_txt = set_conf_kv(
        &right_txt,
        "CONFIG_ZMK_STUDIO",
        if bundle.studio_enabled { "y" } else { "n" },
    );
    fs::write(&right_path, right_txt)
        .map_err(|e| format!("m2r_right.conf の保存に失敗: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_bindings_handles_multi_param_codes() {
        let raw = "&kp Q &lt 1 SPACE &mt LCTRL LANG2 &mo 1 &bt BT_SEL 0 /* comment */ &mkp LCLK &trans";
        let got = split_zmk_bindings(raw);
        assert_eq!(
            got,
            vec![
                "&kp Q",
                "&lt 1 SPACE",
                "&mt LCTRL LANG2",
                "&mo 1",
                "&bt BT_SEL 0",
                "&mkp LCLK",
                "&trans"
            ]
        );
    }

    #[test]
    fn studio_spares_survive_local_save_without_becoming_active() {
        let text = include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap");
        let layers = parse_keymap(text);
        assert_eq!(layers.len(), 9);
        assert_eq!(layers[5].display_name, "Mouse");
        let saved = update_keymap_preserving_preamble(text, &layers, &parse_encoder(text), &[], true);
        assert_eq!(saved.matches("    M2R_SPARE(").count(), 7);
        assert_eq!(parse_keymap(&saved).len(), 9);
    }

    #[test]
    fn keymap_render_and_parse_roundtrip() {
        let mut bindings = vec!["&kp A".to_string(); 43];
        bindings[0] = "&kp Q".to_string();
        bindings[15] = "&kp C_MUTE".to_string();
        let layers = vec![KeymapLayer {
            studio_id: None,
            id: "base_layer".into(),
            display_name: "Base".into(),
            bindings: bindings.clone(),
            sensor_bindings: "&inc_dec_kp C_VOL_UP C_VOL_DN".into(),
        }];
        let rendered = render_keymap(&layers, true);
        let parsed = parse_keymap(&rendered);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].display_name, "Base");
        assert_eq!(parsed[0].bindings, bindings);
        assert_eq!(parsed[0].sensor_bindings, "&inc_dec_kp C_VOL_UP C_VOL_DN");
    }

    #[test]
    fn trackball_overlay_update_roundtrip() {
        let sample = r#"
#include "m2r.dtsi"
#include <zephyr/dt-bindings/input/input-event-codes.h>
&spi1 {
    trackball: trackball@0 {
        cpi = <600>;
        swap-xy;
        invert-x;
        invert-y;
    };
};
/ {
    trackball_listener {
        compatible = "zmk,input-listener";
        device = <&trackball>;
    };
};
"#;
        let updated = update_trackball_overlay(
            sample,
            &TrackballConfig {
                cpi: 1000,
                cpi_x: 1000,
                cpi_y: 1000,
                swap_xy: false,
                invert_x: true,
                invert_y: false,
                automouse_enabled: true,
                automouse_layer: 2,
                automouse_timeout_ms: 800,
                scroll_layers: vec![],
                scroll_scale_mul: 1,
                scroll_scale_div: 12,
                scroll_invert_x: false,
                scroll_invert_y: false,
                gestures: vec![],
            },
        );
        let parsed = parse_trackball(&updated);
        assert_eq!(parsed.cpi, 1000);
        assert_eq!(parsed.cpi_x, 1000);
        assert_eq!(parsed.cpi_y, 1000);
        assert!(!updated.contains("zip_x_scaler"));
        assert!(!updated.contains("zip_y_scaler"));
        assert!(!parsed.swap_xy);
        assert!(parsed.invert_x);
        assert!(!parsed.invert_y);
        assert!(parsed.automouse_enabled);
        assert_eq!(parsed.automouse_layer, 2);
        assert_eq!(parsed.automouse_timeout_ms, 800);
    }

    #[test]
    fn trackball_independent_xy_cpi_roundtrip() {
        let sample = r#"
#include "m2r.dtsi"
#include <zephyr/dt-bindings/input/input-event-codes.h>
&spi1 {
    trackball: trackball@0 {
        cpi = <1000>;
        invert-y;
    };
};
/ {
    trackball_listener: trackball_listener {
        compatible = "zmk,input-listener";
        device = <&trackball>;
    };
};
"#;
        // 水平 1000 / 垂直 1400 -> センサー 1400 CPI + X だけ 5/7、オートマウス OFF でも processors.dtsi が入る
        let updated = update_trackball_overlay(
            sample,
            &TrackballConfig {
                cpi: 1000,
                cpi_x: 1000,
                cpi_y: 1400,
                swap_xy: false,
                invert_x: false,
                invert_y: true,
                automouse_enabled: false,
                automouse_layer: 5,
                automouse_timeout_ms: 10000,
                scroll_layers: vec![],
                scroll_scale_mul: 1,
                scroll_scale_div: 12,
                scroll_invert_x: false,
                scroll_invert_y: false,
                gestures: vec![],
            },
        );
        assert!(updated.contains("#include <input/processors.dtsi>"));
        assert!(updated.contains("cpi = <1400>;"));
        assert!(updated.contains("input-processors = <&zip_x_scaler 5 7>;"));
        assert!(!updated.contains("zip_y_scaler"));
        let parsed = parse_trackball(&updated);
        assert_eq!(parsed.cpi, 1400);
        assert_eq!(parsed.cpi_x, 1000);
        assert_eq!(parsed.cpi_y, 1400);

        // 水平 1000 / 垂直 1300 -> センサー 1400 CPI + X 5/7 + Y 13/14 + オートマウス ON
        let both = update_trackball_overlay(
            &updated,
            &TrackballConfig {
                cpi: 1400,
                cpi_x: 1000,
                cpi_y: 1300,
                swap_xy: false,
                invert_x: false,
                invert_y: true,
                automouse_enabled: true,
                automouse_layer: 5,
                automouse_timeout_ms: 8000,
                scroll_layers: vec![],
                scroll_scale_mul: 1,
                scroll_scale_div: 12,
                scroll_invert_x: false,
                scroll_invert_y: false,
                gestures: vec![],
            },
        );
        assert!(both.contains(
            "input-processors = <&zip_temp_layer 5 8000>, <&zip_x_scaler 5 7>, <&zip_y_scaler 13 14>;"
        ));
        let parsed_both = parse_trackball(&both);
        assert_eq!(parsed_both.cpi, 1400);
        assert_eq!(parsed_both.cpi_x, 1000);
        assert_eq!(parsed_both.cpi_y, 1300);

        // 等倍 1000 / 1000 に戻すとスケーラーが消える
        let equal = update_trackball_overlay(
            &both,
            &TrackballConfig {
                cpi: 1000,
                cpi_x: 1000,
                cpi_y: 1000,
                swap_xy: false,
                invert_x: false,
                invert_y: true,
                automouse_enabled: true,
                automouse_layer: 5,
                automouse_timeout_ms: 10000,
                scroll_layers: vec![],
                scroll_scale_mul: 1,
                scroll_scale_div: 12,
                scroll_invert_x: false,
                scroll_invert_y: false,
                gestures: vec![],
            },
        );
        assert!(equal.contains("cpi = <1000>;"));
        assert!(equal.contains("input-processors = <&zip_temp_layer 5 10000>;"));
        assert!(!equal.contains("zip_x_scaler"));
        assert!(!equal.contains("zip_y_scaler"));
    }

    #[test]
    fn keymap_update_preserves_custom_behaviors_and_combos() {
        let orig = r#"
#define ZMK_POINTING_DEFAULT_SCRL_VAL 100
/ {
    combos {
        compatible = "zmk,combos";
        combo_desk_gesture {
            timeout-ms = <60>;
            key-positions = <8 9>;
            bindings = <&lt 8 LA(TAB)>;
        };
    };
    behaviors {
        scroll_up_down: behavior_sensor_rotate_mouse_wheel_up_down {
            compatible = "zmk,behavior-sensor-rotate";
            #sensor-binding-cells = <0>;
            bindings = <&msc SCRL_UP>, <&msc SCRL_DOWN>;
        };
    };
    keymap {
        compatible = "zmk,keymap";
        default_layer {
            display-name = "Base";
            bindings = < &kp Q >;
            sensor-bindings = <&scroll_up_down>;
        };
    };
};
"#;
        let mut layers = parse_keymap(orig);
        layers[0].bindings[0] = "&kp W".to_string();
        layers[0].sensor_bindings = "&scroll_up_down_fast".to_string();
        let enc = EncoderConfig {
            scroll_normal: 120,
            scroll_fast: 360,
        };
        let macros = vec![KeymapMacro {
            id: "m2r_m1".into(),
            display_name: "Email".into(),
            wait_ms: 10,
            tap_ms: 15,
            bindings: vec![
                "&kp LANG2".into(),
                "&kp A".into(),
                "&kp AT".into(),
                "&kp B".into(),
                "&kp RET".into(),
            ],
        }];
        let updated = update_keymap_preserving_preamble(orig, &layers, &enc, &macros, true);
        assert!(updated.contains("scroll_up_down:"));
        assert!(updated.contains("scroll_up_down_fast:"));
        assert!(updated.contains("win_switcher:"));
        assert!(updated.contains("m2r_enc_kp:"));
        assert!(updated.contains("compatible = \"m2r,behavior-encoder\";"));
        assert!(!updated.contains("zmk,behavior-sensor-rotate"));
        assert!(updated.contains("combo_desk_gesture"));
        assert!(updated.contains("#define ZMK_POINTING_DEFAULT_SCRL_VAL 120"));
        assert!(updated.contains("#define M2R_ENCODER_SCROLL_FAST_VAL 360"));
        assert!(updated.contains("m2r_m1: m2r_m1"));
        assert!(updated.contains("compatible = \"zmk,behavior-macro\";"));
        let reparsed = parse_keymap(&updated);
        assert_eq!(reparsed[0].bindings[0], "&kp W");
        assert_eq!(reparsed[0].sensor_bindings, "&scroll_up_down_fast");
        assert_eq!(parse_encoder(&updated), enc);
        assert_eq!(parse_macros(&updated), macros);

        // 空配列で保存すると macros ブロックが綺麗に除去される
        let removed = update_keymap_preserving_preamble(&updated, &layers, &enc, &[], true);
        assert!(parse_macros(&removed).is_empty());
        assert!(!removed.contains("m2r_m1:"));
        assert!(removed.contains("keymap {"));
    }

    #[test]
    fn trackball_overlay_survives_save_and_automouse_toggle() {
        let overlay = include_str!(
            "../../../firmware/zmk-config/config/boards/shields/m2r/m2r_right.overlay"
        );
        let cfg = parse_trackball(overlay);
        assert!(cfg.cpi_x >= 200 && cfg.cpi_y >= 200);
        assert_eq!(cfg.scroll_layers, vec![3, 6]);
        assert_eq!(cfg.scroll_scale_mul, 1);
        assert_eq!(cfg.scroll_scale_div, 12);
        assert!(!cfg.scroll_invert_x);
        assert!(cfg.scroll_invert_y);
        assert_eq!(cfg.gestures.len(), 2);
        assert_eq!(cfg.gestures[0].id, "gesture_tab");
        assert_eq!(cfg.gestures[0].layers, vec![7]);
        assert_eq!(cfg.gestures[0].up, "&os_kp LC(T) LG(T)");
        assert_eq!(update_trackball_overlay(overlay, &cfg), overlay);

        // 水平 1200 / 垂直 800・スクロール設定・ジェスチャ設定を変更して往復検証
        let mut custom = cfg.clone();
        custom.cpi_x = 1200;
        custom.cpi_y = 800;
        custom.automouse_enabled = false;
        custom.scroll_layers = vec![3];
        custom.scroll_scale_mul = 1;
        custom.scroll_scale_div = 6;
        custom.scroll_invert_x = true;
        custom.scroll_invert_y = true;
        custom.gestures[0].stroke_size = 180;
        custom.gestures[0].cooldown_ms = 300;
        custom.gestures[0].up = "&kp LC(N)".to_string();
        let off = update_trackball_overlay(overlay, &custom);
        assert!(off.contains("cpi = <1200>;"));
        assert!(off.contains("input-processors = <&zip_y_scaler 2 3>;"));
        let parsed_off = parse_trackball(&off);
        assert!(!parsed_off.automouse_enabled);
        assert_eq!(parsed_off.cpi_x, 1200);
        assert_eq!(parsed_off.cpi_y, 800);
        assert_eq!(parsed_off.scroll_layers, vec![3]);
        assert_eq!(parsed_off.scroll_scale_div, 6);
        assert!(parsed_off.scroll_invert_x);
        assert!(parsed_off.scroll_invert_y);
        assert_eq!(parsed_off.gestures[0].stroke_size, 180);
        assert_eq!(parsed_off.gestures[0].cooldown_ms, 300);
        assert_eq!(parsed_off.gestures[0].up, "&kp LC(N)");

        custom.automouse_enabled = true;
        custom.automouse_timeout_ms = 4000;
        let on = update_trackball_overlay(&off, &custom);
        assert!(on.contains("<&zip_m2r_temp_layer 5 4000>, <&zip_y_scaler 2 3>;"));
        assert_eq!(parse_trackball(&on).automouse_timeout_ms, 4000);
        assert_eq!(update_trackball_overlay(&on, &custom), on);
        for name in [
            "zip_xy_to_scroll_mapper",
            "zip_gesture_tab",
            "zip_gesture_desk",
        ] {
            assert!(on.contains(&format!("<&{name}>")));
        }
    }

    #[test]
    fn trackball_overlay_preserves_child_input_processors() {
        let sample = r#"
&spi1 {
    trackball: trackball@0 {
        cpi = <600>;
    };
};
/ {
    trackball_listener: trackball_listener {
        compatible = "zmk,input-listener";
        device = <&trackball>;
        input-processors = <&zip_temp_layer 5 10000>;
        scroller {
            layers = <6>;
            input-processors = <&zip_xy_to_scroll_mapper>, <&zip_scroll_scaler 1 12>;
        };
        gesture_tab {
            layers = <7>;
            input-processors = <&zip_gesture_tab>;
        };
    };
};
"#;
        let updated = update_trackball_overlay(
            sample,
            &TrackballConfig {
                cpi: 800,
                cpi_x: 800,
                cpi_y: 800,
                swap_xy: true,
                invert_x: false,
                invert_y: false,
                automouse_enabled: true,
                automouse_layer: 5,
                automouse_timeout_ms: 5000,
                scroll_layers: vec![6],
                scroll_scale_mul: 1,
                scroll_scale_div: 12,
                scroll_invert_x: false,
                scroll_invert_y: false,
                gestures: vec![],
            },
        );
        assert!(updated.contains("&zip_temp_layer 5 5000"));
        assert!(updated.contains("&zip_xy_to_scroll_mapper"));
        assert!(updated.contains("&zip_gesture_tab"));
    }
}
