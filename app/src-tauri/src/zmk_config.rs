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

/// DT のノード名 (`label: node_name {`) で定義された behavior の、キーマップから見た性質
struct RenamedBehavior {
    label: String,
    /// `#binding-cells` の値 (キーに置ける behavior だけ)
    binding_cells: Option<usize>,
    /// `#sensor-binding-cells` を持つ (ロータリーエンコーダー専用)
    is_sensor: bool,
}

/// 文字列中のコメントを除き、空白で区切ったトークンのバイト範囲を返す
fn bindings_tokens(content: &str, base: usize) -> Vec<(usize, usize)> {
    let bytes = content.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = content[i + 2..]
                .find("*/")
                .map(|n| i + 2 + n + 2)
                .unwrap_or(bytes.len());
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i = content[i..].find('\n').map(|n| i + n).unwrap_or(bytes.len());
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !(bytes[i] == b'/' && matches!(bytes.get(i + 1), Some(b'*') | Some(b'/')))
            {
                i += 1;
            }
            out.push((base + start, base + i));
        }
    }
    out
}

/// 存在しない DT ラベルを参照している既存のキーマップを直します。
///
/// 旧バージョンは display-name のない behavior を Studio が返すノード名のまま書き込み、
/// `undefined node label` でビルドが失敗していました。`keymap {}` 内の `bindings = <...>` で、
/// ファイル内の `label: node {` のノード名を参照している binding だけを置き換えます。
///   - `#binding-cells` が 0 → `&label`
///   - `#binding-cells` が 1 以上で引数が足りない → `&trans` (足りていれば `&label` と引数)
///   - `#sensor-binding-cells` を持つ (キーには置けない) → `&trans`
/// それ以外の部分は、改行コードを含めて 1 バイトも変えません。
pub fn repair_keymap_binding_labels(text: &str) -> String {
    let re_def = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([A-Za-z_][A-Za-z0-9_]*)\s*\{").unwrap();
    let re_cells = Regex::new(r"#binding-cells\s*=\s*<\s*(\d+)\s*>").unwrap();
    let re_sensor = Regex::new(r"#sensor-binding-cells\s*=\s*<\s*\d+\s*>").unwrap();

    let mut renamed: std::collections::HashMap<String, RenamedBehavior> =
        std::collections::HashMap::new();
    for cap in re_def.captures_iter(text) {
        let (label, node) = (&cap[1], &cap[2]);
        if label == node {
            continue;
        }
        let body_start = cap.get(0).unwrap().end();
        let mut depth = 1i32;
        let mut body_end = text.len();
        for (i, b) in text.as_bytes()[body_start..].iter().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        body_end = body_start + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let body = &text[body_start..body_end];
        let binding_cells = re_cells
            .captures(body)
            .and_then(|c| c[1].parse::<usize>().ok());
        let is_sensor = re_sensor.is_match(body);
        if binding_cells.is_some() || is_sensor {
            renamed.insert(
                node.to_string(),
                RenamedBehavior {
                    label: label.to_string(),
                    binding_cells,
                    is_sensor,
                },
            );
        }
    }
    if renamed.is_empty() {
        return text.to_string();
    }

    let Some((km_start, km_end)) = find_named_block_span(text, "keymap") else {
        return text.to_string();
    };
    // `sensor-bindings` を除くため、直前が識別子の文字・ハイフンでない `bindings` だけを対象にします
    let re_bindings = Regex::new(r"(^|[^A-Za-z0-9_\-])bindings\s*=\s*<([^>]*)>").unwrap();
    let keymap_body = &text[km_start..km_end];

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for cap in re_bindings.captures_iter(keymap_body) {
        let content = cap.get(2).unwrap();
        let base = km_start + content.start();
        let tokens = bindings_tokens(content.as_str(), base);
        // `&name` で始まるトークンから、次の `&` までを 1 つの binding とみなす
        let mut groups: Vec<Vec<(usize, usize)>> = Vec::new();
        for tok in tokens {
            if text[tok.0..tok.1].starts_with('&') {
                groups.push(vec![tok]);
            } else if let Some(last) = groups.last_mut() {
                last.push(tok);
            }
        }
        for group in groups {
            let (r_start, r_end) = group[0];
            let Some(def) = renamed.get(&text[r_start + 1..r_end]) else {
                continue;
            };
            let arg_count = group.len() - 1;
            let whole_end = group[group.len() - 1].1;
            match def.binding_cells {
                Some(cells) if arg_count >= cells => {
                    edits.push((r_start, r_end, format!("&{}", def.label)));
                }
                Some(_) => edits.push((r_start, whole_end, "&trans".to_string())),
                None if def.is_sensor => edits.push((r_start, whole_end, "&trans".to_string())),
                None => {}
            }
        }
    }

    let mut out = text.to_string();
    for (start, end, replacement) in edits.into_iter().rev() {
        out.replace_range(start..end, &replacement);
    }
    out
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
    let re_cursor_scale = Regex::new(r"&zip_m2r_cursor_scale\s+(\d+)\s+(\d+)").unwrap();
    let re_x_scaler = Regex::new(r"&zip_x_scaler\s+(\d+)\s+(\d+)").unwrap();
    let re_y_scaler = Regex::new(r"&zip_y_scaler\s+(\d+)\s+(\d+)").unwrap();
    let re_layers = Regex::new(r"layers\s*=\s*<([^>]*)>\s*;").unwrap();
    let re_scroll_scaler =
        Regex::new(r"&zip_(?:m2r_scroll_scale|scroll_scaler)\s+(\d+)\s+(\d+)").unwrap();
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
    // 新形式 (zip_m2r_cursor_scale) は実効 CPI をそのまま持つ。旧形式はセンサー CPI に分数を掛けて求める
    let (cpi_x, cpi_y) = match re_cursor_scale.captures(base_procs) {
        Some(cap) => (
            cap[1].parse::<u32>().unwrap_or(cpi),
            cap[2].parse::<u32>().unwrap_or(cpi),
        ),
        None => (scale_axis(&re_x_scaler), scale_axis(&re_y_scaler)),
    };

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

/// m2r_right.overlay の感度まわりの出力形式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayFormat {
    /// 旧形式: ZMK 標準の zip_x_scaler / zip_y_scaler / zip_scroll_scaler
    Legacy,
    /// 新形式: zip_m2r_cursor_scale / zip_m2r_scroll_scale (BLE ライブ変更に対応)
    Scale,
}

const CURSOR_SCALE_NODE_DEF: &str = "    zip_m2r_cursor_scale: zip_m2r_cursor_scale {\n        compatible = \"m2r,input-processor-cursor-scale\";\n        #input-processor-cells = <2>;\n    };\n\n";
const SCROLL_SCALE_NODE_DEF: &str = "    zip_m2r_scroll_scale: zip_m2r_scroll_scale {\n        compatible = \"m2r,input-processor-scroll-scale\";\n        #input-processor-cells = <2>;\n    };\n\n";

/// 新形式のプロセッサ定義 (ルートノード内) が無ければ、ルートブロックの先頭へ補う
fn ensure_scale_processor_nodes(text: &mut String) {
    let mut defs = String::new();
    for (label, def) in [
        ("zip_m2r_cursor_scale", CURSOR_SCALE_NODE_DEF),
        ("zip_m2r_scroll_scale", SCROLL_SCALE_NODE_DEF),
    ] {
        let re = Regex::new(&format!(r"{label}\s*:\s*{label}\s*\{{")).unwrap();
        if !re.is_match(text) {
            defs.push_str(def);
        }
    }
    if defs.is_empty() {
        return;
    }
    let re_root = Regex::new(r"(?m)^/\s*\{\r?\n").unwrap();
    if let Some(m) = re_root.find(text) {
        text.insert_str(m.end(), &defs);
    }
}

const OS_SCROLL_NODE_DEF: &str = "    /* macOS 接続かつ反転オプション有効時のみトラックボールのスクロール方向を反転 */\n    zip_m2r_os_scroll: zip_m2r_os_scroll {\n        compatible = \"m2r,input-processor-os-scroll\";\n        #input-processor-cells = <0>;\n    };\n\n";

/// trackball_listener 直下の input-processors に入れる感度プロセッサ
enum ListenerScale {
    Legacy {
        x: Option<(u32, u32)>,
        y: Option<(u32, u32)>,
    },
    Cursor {
        x: u32,
        y: u32,
    },
}

/// `device = <&trackball>;` 直後の input-processors だけを作り直す。
/// 自動マウスと感度プロセッサは引数から再生成し、それ以外 (独自プロセッサ) は順序ごと保持する。
fn rewrite_listener_processors(
    text: &str,
    automouse: Option<(&str, u32, u32)>,
    scale: &ListenerScale,
) -> String {
    let listener = Regex::new(
        r"(device\s*=\s*<&trackball>\s*;)(?:\s*input-processors\s*=\s*([^;]+);)?",
    )
    .unwrap();
    listener
        .replace(text, |caps: &regex::Captures| {
            let mut processors = Vec::new();
            if let Some((temp, layer, timeout)) = automouse {
                processors.push(format!("<&{temp} {layer} {timeout}>"));
            }
            match scale {
                ListenerScale::Legacy { x, y } => {
                    if let Some((mul, div)) = x {
                        processors.push(format!("<&zip_x_scaler {mul} {div}>"));
                    }
                    if let Some((mul, div)) = y {
                        processors.push(format!("<&zip_y_scaler {mul} {div}>"));
                    }
                }
                ListenerScale::Cursor { x, y } => {
                    processors.push(format!("<&zip_m2r_cursor_scale {x} {y}>"));
                }
            }
            if let Some(current) = caps.get(2) {
                for entry in current.as_str().split(',').map(str::trim) {
                    // どちらの形式のスケーラーも独自プロセッサとして残さない
                    if !entry.contains("&zip_temp_layer")
                        && !entry.contains("&zip_m2r_temp_layer")
                        && !entry.contains("&zip_x_scaler")
                        && !entry.contains("&zip_y_scaler")
                        && !entry.contains("&zip_m2r_cursor_scale")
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
        .into_owned()
}

/// 常に新形式 (zip_m2r_cursor_scale / zip_m2r_scroll_scale) で出力する。
/// 保存処理はモジュールの対応状況に応じて update_trackball_overlay_as を使うため、テストが主な呼び出し元
#[cfg_attr(not(test), allow(dead_code))]
pub fn update_trackball_overlay(overlay: &str, cfg: &TrackballConfig) -> String {
    update_trackball_overlay_as(overlay, cfg, OverlayFormat::Scale)
}

/// 出力形式を指定して更新する。ファームウェアのモジュールが古い外部フォルダでは Legacy を選ぶ。
pub fn update_trackball_overlay_as(
    overlay: &str,
    cfg: &TrackballConfig,
    format: OverlayFormat,
) -> String {
    let mut text = overlay.to_string();

    let target_x = if cfg.cpi_x > 0 { cfg.cpi_x } else { cfg.cpi };
    let target_y = if cfg.cpi_y > 0 { cfg.cpi_y } else { cfg.cpi };
    let (hw_cpi, scale_x, scale_y) = compute_sensor_and_scalers(target_x, target_y);

    // input-processors / input_transform 用インクルードの整理
    let temp_inc = "#include <input/processors.dtsi>";
    let legacy_scalers = format == OverlayFormat::Legacy && (scale_x.is_some() || scale_y.is_some());
    if (cfg.automouse_enabled || legacy_scalers || !cfg.scroll_layers.is_empty())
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
    let temp = if text.contains("zip_m2r_temp_layer:") { "zip_m2r_temp_layer" } else { "zip_temp_layer" };
    let automouse = cfg
        .automouse_enabled
        .then_some((temp, cfg.automouse_layer, cfg.automouse_timeout_ms));
    let listener_scale = match format {
        OverlayFormat::Legacy => ListenerScale::Legacy {
            x: scale_x,
            y: scale_y,
        },
        // 等倍でも必ず書く (BLE ライブ変更はこのプロセッサを通して反映するため)
        OverlayFormat::Scale => ListenerScale::Cursor {
            x: target_x.clamp(200, 3200),
            y: target_y.clamp(200, 3200),
        },
    };
    text = rewrite_listener_processors(&text, automouse, &listener_scale);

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
        scroll_proc_list.push(match format {
            OverlayFormat::Scale => format!("<&zip_m2r_scroll_scale {smul} {sdiv}>"),
            OverlayFormat::Legacy => format!("<&zip_scroll_scaler {smul} {sdiv}>"),
        });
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
            text.insert_str(m.end(), OS_SCROLL_NODE_DEF);
        }
    }

    if format == OverlayFormat::Scale {
        ensure_scale_processor_nodes(&mut text);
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

/// m2r_right.overlay がすでに新形式 (zip_m2r_cursor_scale / zip_m2r_scroll_scale) かどうか
fn overlay_uses_scale_processors(overlay: &str) -> bool {
    let Some(listener) = extract_named_block(overlay, "trackball_listener") else {
        return false;
    };
    let has_node = |label: &str| {
        Regex::new(&format!(r"{label}\s*:\s*{label}\s*\{{"))
            .unwrap()
            .is_match(overlay)
    };
    listener.contains("&zip_m2r_cursor_scale")
        && !listener.contains("&zip_x_scaler")
        && !listener.contains("&zip_y_scaler")
        && !listener.contains("&zip_scroll_scaler")
        && has_node("zip_m2r_cursor_scale")
        && has_node("zip_m2r_scroll_scale")
}

/// 旧形式の m2r_right.overlay (zip_x_scaler / zip_y_scaler / zip_scroll_scaler) を新形式へ変換する。
/// 感度は変えず、レイヤー設定・ジェスチャ・独自プロセッサなどそれ以外の記述は保つ。
/// すでに新形式なら 1 バイトも変えない。
pub fn migrate_trackball_overlay(overlay: &str) -> String {
    if overlay_uses_scale_processors(overlay)
        || extract_named_block(overlay, "trackball_listener").is_none()
    {
        return overlay.to_string();
    }
    let cfg = parse_trackball(overlay);
    let temp = if overlay.contains("zip_m2r_temp_layer:") {
        "zip_m2r_temp_layer"
    } else {
        "zip_temp_layer"
    };
    let automouse = cfg
        .automouse_enabled
        .then_some((temp, cfg.automouse_layer, cfg.automouse_timeout_ms));
    let mut text = rewrite_listener_processors(
        overlay,
        automouse,
        &ListenerScale::Cursor {
            x: cfg.cpi_x,
            y: cfg.cpi_y,
        },
    );
    if let Some((start, end)) = find_named_block_span(&text, "trackball_listener") {
        let body = text[start..end].replace("&zip_scroll_scaler", "&zip_m2r_scroll_scale");
        text.replace_range(start..end, &body);
    }
    ensure_scale_processor_nodes(&mut text);
    text
}

/// zmk-config の config/m2r-layer-notify が、感度プロセッサ (新形式) に対応しているか
pub fn module_supports_scale_processors(root: &Path) -> bool {
    let module = root.join("config").join("m2r-layer-notify");
    [
        "dts/bindings/input_processors/m2r,input-processor-cursor-scale.yaml",
        "dts/bindings/input_processors/m2r,input-processor-scroll-scale.yaml",
        "src/m2r_trackball.c",
    ]
    .iter()
    .all(|rel| module.join(rel).is_file())
}

/// upgrade_overlay と補完するビヘイビアの binding が、すべてモジュールにあるか
fn module_is_current(root: &Path) -> bool {
    let bindings = root.join("config/m2r-layer-notify/dts/bindings");
    module_supports_scale_processors(root)
        && [
            "input_processors/m2r,input-processor-automouse.yaml",
            "input_processors/m2r,input-processor-os-scroll.yaml",
            "behaviors/m2r,behavior-encoder.yaml",
            "behaviors/m2r,behavior-encoder-var.yaml",
            "behaviors/m2r,behavior-os-kp.yaml",
            "behaviors/m2r,behavior-os-kp-preset.yaml",
        ]
        .iter()
        .all(|rel| bindings.join(rel).is_file())
}

fn write_if_changed(path: &Path, original: &str, updated: &str, what: &str) -> Result<(), String> {
    if original == updated {
        return Ok(());
    }
    fs::write(path, updated).map_err(|e| format!("{what} の保存に失敗: {e}"))
}

// Migrate only the two shipped O+P bindings. A custom combo or an explicitly
// assigned Studio behavior must not change. ZMK cannot use an empty combos node.
fn remove_legacy_desk_combo(text: &str) -> String {
    let legacy = Regex::new(concat!(
        r"(?m)^[ \t]*(?:/\* O\(8\) \+ P\(9\) 同時押し:[^*\n]*\*/\s*)?",
        r"combo_desk_gesture\s*\{\s*timeout-ms\s*=\s*<60>;\s*",
        r"key-positions\s*=\s*<8\s+9>;\s*bindings\s*=\s*",
        r"<&(?:lt_desk_gesture\s+8\s+0|lt\s+8\s+LA\(TAB\))>;\s*\};",
    )).unwrap();
    let Some((start, end)) = find_named_block_span(text, "combos") else { return text.into() };
    let body = &text[start..end];
    if !legacy.is_match(body) { return text.into(); }
    let mut result = text.to_owned();
    result.replace_range(start..end, &legacy.replace(body, ""));
    let empty = Regex::new(r#"(?m)^[ \t]*combos\s*\{\s*compatible\s*=\s*"zmk,combos";\s*\};"#).unwrap();
    empty.replace(&result, "").replace(
        "DeskGest (O+P コンボ: タップ=Alt+Tab / ホールド+ボールで仮想デスクトップ・タスクビュー)",
        "DeskGest (仮想デスクトップ・タスクビュー)",
    )
}

const AUTOMOUSE_NODE_DEF: &str = "    zip_m2r_temp_layer: zip_m2r_temp_layer {\n        compatible = \"m2r,input-processor-automouse\";\n        processor = <&zip_temp_layer>;\n        #input-processor-cells = <2>;\n    };\n\n";

/// 以前の版で作られた overlay に、後から加わった機能を補う。
/// 感度・レイヤー・ジェスチャ・独自プロセッサは変えない。
///   - オートマウスのライブ設定 (v0.6.0): 使っているときだけ、対応するプロセッサへ替える
///   - macOS のスクロール反転 (v0.4.0)
///
/// テンプレートの overlay に機能を加えたら、ここで既存のファイルにも補うこと
/// (first_release_files_gain_every_feature が確かめる)
fn upgrade_overlay(overlay: &str) -> String {
    let mut text = migrate_trackball_overlay(overlay);
    let Some((start, end)) = find_named_block_span(&text, "trackball_listener") else {
        return text;
    };
    let mut body = text[start..end].replace("<&zip_temp_layer ", "<&zip_m2r_temp_layer ");
    if !body.contains("&zip_m2r_os_scroll") {
        body = body.replace("<&zip_m2r_scroll_scale ", "<&zip_m2r_os_scroll>, <&zip_m2r_scroll_scale ");
    }
    text.replace_range(start..end, &body);
    let mut defs = String::new();
    for (label, def) in [
        ("zip_m2r_os_scroll", OS_SCROLL_NODE_DEF),
        ("zip_m2r_temp_layer", AUTOMOUSE_NODE_DEF),
    ] {
        if body.contains(&format!("&{label}")) && !text.contains(&format!("{label}:")) {
            defs.push_str(def);
        }
    }
    if let Some(m) = Regex::new(r"(?m)^/\s*\{\r?\n").unwrap().find(&text) {
        let at = m.end();
        text.insert_str(at, &defs);
    }
    text
}

/// 本体で追加できるレイヤーの枠 (v0.6.0) がないキーマップに、テンプレートと同じ合計になる数だけ補う。
/// 枠がないファームウェアでは、Studio でレイヤーを追加できない。
fn ensure_spare_layers(text: &str) -> String {
    let template =
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap");
    let layers = parse_keymap(text).len();
    if text.contains("M2R_SPARE") || layers == 0 {
        return text.into();
    }
    let block = &template[template.find("// Studio で有効化する追加レイヤー").expect("spare layers")..];
    let is_spare = |line: &&str| line.trim_start().starts_with("M2R_SPARE(");
    let total = parse_keymap(template).len() + block.lines().filter(is_spare).count();
    let count = total.saturating_sub(layers);
    if count == 0 {
        return text.into();
    }
    let mut left = count;
    let mut out = format!("{}\n\n", text.trim_end());
    for line in block.lines() {
        if is_spare(&line) {
            if left == 0 {
                continue;
            }
            left -= 1;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// ビルドの直前に、設定が変更されていなくても毎回行う準備。失敗したらビルドを始めない。
///   1. 内蔵モジュールと conf を同期 (既定の zmk-config フォルダのみ)
///   2. キーマップの不正なラベル (ノード名) を修復
///   3. モジュールが対応していれば、キーマップと overlay に後から加わった機能を補う
/// ファイルの内容が変わらないときは書き込まない。
pub fn prepare_for_build(root: &Path) -> Result<(), String> {
    if root == crate::settings::default_zmk_config_dir() {
        crate::settings::ensure_zmk_config_template(root)?;
    }
    let dir = shield_dir(root);

    let km_path = dir.join("m2r.keymap");
    let km = fs::read_to_string(&km_path)
        .map_err(|e| format!("m2r.keymap の読み込みに失敗: {e}"))?;
    let mut repaired = remove_legacy_desk_combo(&repair_keymap_binding_labels(&km));
    if module_is_current(root) {
        ensure_m2r_encoder_behaviors(&mut repaired);
        repaired = ensure_spare_layers(&repaired);
    }
    write_if_changed(&km_path, &km, &repaired, "m2r.keymap")?;

    if module_supports_scale_processors(root) {
        let ovl_path = dir.join("m2r_right.overlay");
        let ovl = fs::read_to_string(&ovl_path)
            .map_err(|e| format!("m2r_right.overlay の読み込みに失敗: {e}"))?;
        let updated = if module_is_current(root) {
            upgrade_overlay(&ovl)
        } else {
            migrate_trackball_overlay(&ovl)
        };
        write_if_changed(&ovl_path, &ovl, &updated, "m2r_right.overlay")?;
    }
    Ok(())
}

/// BT レイヤーでドングル 1〜5 を置く位置 (下段、BT 1〜5 の真下)
const RF_KEYS: [(usize, &str); 5] = [
    (29, "&m2r_rf 2"), (30, "&m2r_rf 3"), (31, "&m2r_rf 4"), (32, "&m2r_rf 5"), (33, "&m2r_rf 6"),
];
/// v0.20 までの初期配列の BT_CLR はドングル 5 の位置にあるので、空いていれば 1 つ上へ移す
const BT_CLEAR_MOVE: (usize, usize) = (33, 21);

/// 2.4GHz 対応ビルドに加える overlay を、ユーザーのキーマップから作る。
/// 戻り値の 2 つ目は、切り替えキーを置けなかったときにビルドログへ出す注意。
///
/// overlay の bindings は配列全体の置き換えになるため、今の BT レイヤーを写したうえで、
/// 空いている (&trans / &none) 位置だけを変える。BT_CLR のほかは、割り当て済みのキーを変えない。
pub fn rf_overlay(keymap: &str) -> (String, Option<String>) {
    let re_comment = Regex::new(r"/\*[\s\S]*?\*/|//[^\n]*").unwrap();
    let layers = parse_keymap(&re_comment.replace_all(keymap, ""));
    let has = |code: &str| layers.iter().any(|l| l.bindings.iter().any(|b| b == code));

    let mut keymap_block = String::new();
    // どれか 1 つあれば、ドングル接続に切り替えられる
    let mut placed = has("&m2r_rf 0") || RF_KEYS.iter().any(|(_, code)| has(code));
    if let Some(bt) = layers.iter().find(|l| l.id == "bt_layer") {
        let mut bindings = bt.bindings.clone();
        let free = |b: &str| matches!(b, "&trans" | "&none");
        let (from, to) = BT_CLEAR_MOVE;
        if !has(RF_KEYS[4].1) && bindings[from] == "&bt BT_CLR" && free(&bindings[to]) {
            bindings.swap(from, to);
        }
        for (pos, code) in RF_KEYS {
            if !has(code) && free(&bindings[pos]) {
                bindings[pos] = code.to_string();
                placed = true;
            }
        }
        if bindings != bt.bindings {
            keymap_block = format!(
                "\n    keymap {{\n        bt_layer {{\n            bindings = <\n{}\n            >;\n        }};\n    }};\n",
                bindings.join("\n")
            );
        }
    }
    let overlay = format!(
        "/* M2R Console がビルドのたびに m2r.keymap から作る */\n/ {{\n    behaviors {{\n        m2r_rf: m2r_rf {{\n            compatible = \"m2r,behavior-rf\";\n            #binding-cells = <1>;\n        }};\n    }};\n{keymap_block}}};\n"
    );
    let warning = (!placed).then(|| {
        "注意: BT レイヤーの下段が使用中か、BT レイヤーがないため、ドングルに切り替えるキーを置けませんでした。キーマップで「ドングル 1」などを空きキーに割り当ててください。".to_string()
    });
    (overlay, warning)
}

/// 2.4GHz 対応ビルドに使うファイルを dir へ用意する。戻り値は rf_overlay の注意。
pub fn prepare_rf_build(root: &Path, dir: &Path) -> Result<Option<String>, String> {
    let keymap = fs::read_to_string(shield_dir(root).join("m2r.keymap"))
        .map_err(|e| format!("m2r.keymap の読み込みに失敗: {e}"))?;
    let (overlay, warning) = rf_overlay(&keymap);
    crate::settings::write_rf_build_files(dir, &overlay)?;
    Ok(warning)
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
    // モジュールが古い外部フォルダでは、旧形式のまま出力する (新形式は未対応のためビルドできない)
    let format = if module_supports_scale_processors(root) {
        OverlayFormat::Scale
    } else {
        OverlayFormat::Legacy
    };
    let updated_ovl = update_trackball_overlay_as(&orig_ovl, &bundle.trackball, format);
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
        // 水平 1000 / 垂直 1400 -> センサー 1400 CPI。実効 CPI は zip_m2r_cursor_scale へそのまま書く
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
        assert!(updated.contains("cpi = <1400>;"));
        assert!(updated.contains("input-processors = <&zip_m2r_cursor_scale 1000 1400>;"));
        assert!(!updated.contains("zip_x_scaler"));
        assert!(!updated.contains("zip_y_scaler"));
        assert!(updated.contains("zip_m2r_cursor_scale: zip_m2r_cursor_scale {"));
        assert!(updated.contains("zip_m2r_scroll_scale: zip_m2r_scroll_scale {"));
        let parsed = parse_trackball(&updated);
        assert_eq!(parsed.cpi, 1400);
        assert_eq!(parsed.cpi_x, 1000);
        assert_eq!(parsed.cpi_y, 1400);

        // 水平 1000 / 垂直 1300 -> センサー 1400 CPI + オートマウス ON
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
            "input-processors = <&zip_temp_layer 5 8000>, <&zip_m2r_cursor_scale 1000 1300>;"
        ));
        let parsed_both = parse_trackball(&both);
        assert_eq!(parsed_both.cpi, 1400);
        assert_eq!(parsed_both.cpi_x, 1000);
        assert_eq!(parsed_both.cpi_y, 1300);

        // 等倍 1000 / 1000 でもカーソル用プロセッサは必ず書く (ライブ変更に必要)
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
        assert!(equal.contains(
            "input-processors = <&zip_temp_layer 5 10000>, <&zip_m2r_cursor_scale 1000 1000>;"
        ));
        assert!(!equal.contains("zip_x_scaler"));
        assert!(!equal.contains("zip_y_scaler"));
        // ノード定義は 1 回だけ
        assert_eq!(equal.matches("zip_m2r_cursor_scale: zip_m2r_cursor_scale {").count(), 1);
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
        assert_eq!((cfg.cpi, cfg.cpi_x, cfg.cpi_y), (1600, 1500, 1500));
        assert_eq!(cfg.scroll_layers, vec![3, 6]);
        assert_eq!(cfg.scroll_scale_mul, 1);
        assert_eq!(cfg.scroll_scale_div, 12);
        assert!(!cfg.scroll_invert_x);
        assert!(cfg.scroll_invert_y);
        assert_eq!(cfg.gestures.len(), 2);
        assert_eq!(cfg.gestures[0].id, "gesture_tab");
        assert_eq!(cfg.gestures[0].layers, vec![7]);
        assert_eq!(cfg.gestures[0].up, "&kp LC(LS(TAB))");
        assert_eq!(cfg.gestures[0].right, "&os_kp LC(T) LG(T)");
        assert!(!cfg.automouse_enabled);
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
        assert!(off.contains("input-processors = <&zip_m2r_cursor_scale 1200 800>;"));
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
        custom.automouse_layer = 5;
        custom.automouse_timeout_ms = 4000;
        let on = update_trackball_overlay(&off, &custom);
        assert!(on.contains("<&zip_m2r_temp_layer 5 4000>, <&zip_m2r_cursor_scale 1200 800>;"));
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

    const BROKEN_KEYMAP: &str = r#"/ {
    behaviors {
        scroll_up_down: behavior_sensor_rotate_mouse_wheel_up_down {
            compatible = "m2r,behavior-encoder";
            #sensor-binding-cells = <0>;
        };
        os_kp: behavior_m2r_os_kp {
            compatible = "m2r,behavior-os-kp";
            #binding-cells = <2>;
        };
        os_app_switch: behavior_m2r_os_app_switch {
            compatible = "m2r,behavior-os-kp-preset";
            #binding-cells = <0>;
        };
        lt_desk_gesture: behavior_lt_desk_gesture {
            compatible = "zmk,behavior-hold-tap";
            #binding-cells = <2>;
        };
        m2r_m1: m2r_m1 {
            compatible = "zmk,behavior-macro";
            #binding-cells = <0>;
        };
    };
    combos {
        compatible = "zmk,combos";
        combo_x {
            key-positions = <8 9>;
            bindings = <&behavior_m2r_os_app_switch>;
        };
    };
    keymap {
        compatible = "zmk,keymap";
        bt_layer {
            bindings = <
&kp A  &behavior_sensor_rotate_mouse_wheel_up_down  &behavior_m2r_os_app_switch /* &behavior_m2r_os_app_switch */ &behavior_m2r_os_kp
&behavior_m2r_os_kp LC(T) LG(T) &behavior_lt_desk_gesture 8 0 &behavior_lt_desk_gesture // &behavior_lt_desk_gesture 8 0
&m2r_m1 &kp B &lt 1 SPACE
            >;

            sensor-bindings = <&behavior_sensor_rotate_mouse_wheel_up_down>;
        };
    };
};
"#;

    const REPAIRED_KEYMAP: &str = r#"/ {
    behaviors {
        scroll_up_down: behavior_sensor_rotate_mouse_wheel_up_down {
            compatible = "m2r,behavior-encoder";
            #sensor-binding-cells = <0>;
        };
        os_kp: behavior_m2r_os_kp {
            compatible = "m2r,behavior-os-kp";
            #binding-cells = <2>;
        };
        os_app_switch: behavior_m2r_os_app_switch {
            compatible = "m2r,behavior-os-kp-preset";
            #binding-cells = <0>;
        };
        lt_desk_gesture: behavior_lt_desk_gesture {
            compatible = "zmk,behavior-hold-tap";
            #binding-cells = <2>;
        };
        m2r_m1: m2r_m1 {
            compatible = "zmk,behavior-macro";
            #binding-cells = <0>;
        };
    };
    combos {
        compatible = "zmk,combos";
        combo_x {
            key-positions = <8 9>;
            bindings = <&behavior_m2r_os_app_switch>;
        };
    };
    keymap {
        compatible = "zmk,keymap";
        bt_layer {
            bindings = <
&kp A  &trans  &os_app_switch /* &behavior_m2r_os_app_switch */ &trans
&os_kp LC(T) LG(T) &lt_desk_gesture 8 0 &trans // &behavior_lt_desk_gesture 8 0
&m2r_m1 &kp B &lt 1 SPACE
            >;

            sensor-bindings = <&behavior_sensor_rotate_mouse_wheel_up_down>;
        };
    };
};
"#;

    #[test]
    fn repair_replaces_node_names_with_labels_and_keeps_everything_else() {
        assert_eq!(repair_keymap_binding_labels(BROKEN_KEYMAP), REPAIRED_KEYMAP);
        // 修復済みのファイルは 1 バイトも変わらない
        assert_eq!(repair_keymap_binding_labels(REPAIRED_KEYMAP), REPAIRED_KEYMAP);
        // 改行コードも保つ
        let crlf = BROKEN_KEYMAP.replace('\n', "\r\n");
        assert_eq!(
            repair_keymap_binding_labels(&crlf),
            REPAIRED_KEYMAP.replace('\n', "\r\n")
        );
    }

    #[test]
    fn repair_leaves_the_bundled_keymap_untouched() {
        let text = include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap");
        assert_eq!(repair_keymap_binding_labels(text), text);
    }

    /// 旧形式 (ZMK 標準スケーラー) の m2r_right.overlay
    const OLD_FORMAT_OVERLAY: &str = r#"
#include <input/processors.dtsi>
#include <dt-bindings/zmk/input_transform.h>
&spi1 {
    trackball: trackball@0 {
        cpi = <1000>;
        swap-xy;
        invert-y;
    };
};
/ {
    zip_m2r_os_scroll: zip_m2r_os_scroll {
        compatible = "m2r,input-processor-os-scroll";
        #input-processor-cells = <0>;
    };

    zip_gesture_tab: zip_gesture_tab {
        compatible = "zmk,input-processor-mouse-gesture";
        #input-processor-cells = <0>;
    };

    trackball_listener: trackball_listener {
        compatible = "zmk,input-listener";
        device = <&trackball>;
        input-processors = <&zip_temp_layer 5 10000>;

        scroller {
            layers = <3 6>;
            input-processors = <&zip_xy_to_scroll_mapper>, <&zip_scroll_transform INPUT_TRANSFORM_Y_INVERT>, <&zip_m2r_os_scroll>, <&zip_scroll_scaler 1 12>;
        };

        gesture_tab {
            layers = <7>;
            input-processors = <&zip_gesture_tab>;
        };
    };
};
"#;

    #[test]
    fn old_format_overlay_migrates_without_changing_settings() {
        let before = parse_trackball(OLD_FORMAT_OVERLAY);
        assert_eq!((before.cpi, before.cpi_x, before.cpi_y), (1000, 1000, 1000));
        let migrated = migrate_trackball_overlay(OLD_FORMAT_OVERLAY);
        let after = parse_trackball(&migrated);

        assert!(migrated.contains("<&zip_temp_layer 5 10000>, <&zip_m2r_cursor_scale 1000 1000>;"));
        assert!(migrated.contains("<&zip_m2r_scroll_scale 1 12>;"));
        assert!(!migrated.contains("zip_scroll_scaler"));
        assert!(migrated.contains("zip_m2r_cursor_scale: zip_m2r_cursor_scale {"));
        assert!(migrated.contains("zip_m2r_scroll_scale: zip_m2r_scroll_scale {"));
        // 感度・レイヤー・ジェスチャ・向きの設定が保たれる
        assert_eq!((after.cpi, after.cpi_x, after.cpi_y), (1000, 1000, 1000));
        assert_eq!((after.scroll_scale_mul, after.scroll_scale_div), (1, 12));
        assert_eq!(after.scroll_layers, before.scroll_layers);
        assert_eq!(after.scroll_layers, vec![3, 6]);
        assert!(after.scroll_invert_y && !after.scroll_invert_x);
        assert!(after.swap_xy && after.invert_y && !after.invert_x);
        assert!(after.automouse_enabled);
        assert_eq!((after.automouse_layer, after.automouse_timeout_ms), (5, 10000));
        assert_eq!(after.gestures.len(), 1);
        assert_eq!(after.gestures[0].layers, vec![7]);
        // 感度以外の行は変わらない
        assert!(migrated.contains("<&zip_xy_to_scroll_mapper>, <&zip_scroll_transform INPUT_TRANSFORM_Y_INVERT>, <&zip_m2r_os_scroll>, <&zip_m2r_scroll_scale 1 12>"));
        assert!(migrated.contains("swap-xy;\n        invert-y;"));
        // 2 回目の移行では変化しない
        assert_eq!(migrate_trackball_overlay(&migrated), migrated);
        // 移行後のファイルを保存し直しても、感度は同じ
        assert_eq!(update_trackball_overlay(&migrated, &after), migrated);
    }

    #[test]
    fn old_format_scalers_become_effective_cpi() {
        let overlay = OLD_FORMAT_OVERLAY
            .replace("cpi = <1000>;", "cpi = <1200>;")
            .replace(
                "<&zip_temp_layer 5 10000>;",
                "<&zip_temp_layer 5 10000>, <&zip_x_scaler 2 3>, <&zip_y_scaler 11 12>, <&zip_custom_proc 7>;",
            );
        let migrated = migrate_trackball_overlay(&overlay);
        assert!(migrated.contains(
            "<&zip_temp_layer 5 10000>, <&zip_m2r_cursor_scale 800 1100>, <&zip_custom_proc 7>;"
        ));
        let parsed = parse_trackball(&migrated);
        assert_eq!((parsed.cpi, parsed.cpi_x, parsed.cpi_y), (1200, 800, 1100));
        assert_eq!(migrate_trackball_overlay(&migrated), migrated);
    }

    #[test]
    fn bundled_overlay_is_already_in_the_new_format() {
        let overlay = include_str!(
            "../../../firmware/zmk-config/config/boards/shields/m2r/m2r_right.overlay"
        );
        assert_eq!(migrate_trackball_overlay(overlay), overlay);
        assert!(overlay_uses_scale_processors(overlay));
        assert!(!overlay_uses_scale_processors(OLD_FORMAT_OVERLAY));
    }

    #[test]
    fn legacy_output_keeps_old_modules_buildable() {
        let migrated = migrate_trackball_overlay(OLD_FORMAT_OVERLAY);
        let mut cfg = parse_trackball(&migrated);
        cfg.cpi_x = 800;
        cfg.cpi_y = 1200;
        cfg.cpi = 1200;
        let legacy = update_trackball_overlay_as(&migrated, &cfg, OverlayFormat::Legacy);
        assert!(legacy.contains("<&zip_temp_layer 5 10000>, <&zip_x_scaler 2 3>;"));
        assert!(!legacy.contains("input-processors = <&zip_temp_layer 5 10000>, <&zip_m2r_cursor_scale"));
        assert!(legacy.contains("<&zip_scroll_scaler 1 12>"));
        assert!(!legacy.contains("<&zip_m2r_scroll_scale"));
        let parsed = parse_trackball(&legacy);
        assert_eq!((parsed.cpi_x, parsed.cpi_y), (800, 1200));
        assert_eq!((parsed.scroll_scale_mul, parsed.scroll_scale_div), (1, 12));
    }

    const BUNDLED_KEYMAP: &str =
        include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap");

    fn overlay_bt_layer(overlay: &str) -> Vec<String> {
        parse_keymap(overlay).into_iter().find(|l| l.id == "bt_layer").unwrap().bindings
    }

    #[test]
    fn rf_overlay_matches_the_released_firmware_for_the_bundled_keymap() {
        let (overlay, warning) = rf_overlay(BUNDLED_KEYMAP);
        assert!(warning.is_none());
        let released = include_str!("../../../firmware/zmk-config/m2r-rf/m2r_rf.overlay").to_string();
        let released = (1..=5).fold(released, |s, n| {
            s.replace(&format!("&m2r_rf RF_SEL_{n}"), &format!("&m2r_rf {}", n + 1))
        });
        assert_eq!(overlay_bt_layer(&overlay), overlay_bt_layer(&released));
    }

    #[test]
    fn rf_overlay_keeps_user_bindings() {
        let edit = |changes: &[(usize, &str)]| {
            let mut layers = parse_keymap(BUNDLED_KEYMAP);
            let bt = layers.iter_mut().find(|l| l.id == "bt_layer").unwrap();
            for (pos, code) in changes {
                bt.bindings[*pos] = code.to_string();
            }
            render_keymap(&layers, true)
        };
        // 左手の編集は残し、2.4GHz 用のキーだけを加える
        let (overlay, warning) = rf_overlay(&edit(&[(1, "&kp F20"), (18, "&trans"), (33, "&bt BT_CLR")]));
        let bt = overlay_bt_layer(&overlay);
        assert_eq!((bt[1].as_str(), bt[18].as_str(), bt[20].as_str()), ("&kp F20", "&trans", "&mkp MB2"));
        assert!(warning.is_none());
        assert_eq!((bt[21].as_str(), bt[29].as_str(), bt[33].as_str()), ("&bt BT_CLR", "&m2r_rf 2", "&m2r_rf 6"));
        // 移す先が使用中なら、BT_CLR も移す先も変えない
        let bt = overlay_bt_layer(&rf_overlay(&edit(&[(21, "&kp B"), (33, "&bt BT_CLR")])).0);
        assert_eq!((bt[21].as_str(), bt[32].as_str(), bt[33].as_str()), ("&kp B", "&m2r_rf 5", "&bt BT_CLR"));
        // 下段がすべて使用中なら変えずに知らせる
        let full = [(29, "&kp A"), (30, "&kp A"), (31, "&kp A"), (32, "&kp A"), (33, "&kp A")];
        let (overlay, warning) = rf_overlay(&edit(&full));
        assert!(!overlay.contains("&m2r_rf "));
        assert!(warning.is_some());
        // ほかのキーに切り替えを割り当て済みなら知らせない
        let (_, warning) = rf_overlay(&edit(&[&full[..], &[(2, "&m2r_rf 0")]].concat()));
        assert!(warning.is_none());
        // 割り当て済みの番号は、下段に重ねて置かない
        let (overlay, warning) = rf_overlay(&edit(&[(2, "&m2r_rf 2"), (18, "&m2r_rf 0")]));
        let bt = overlay_bt_layer(&overlay);
        assert_eq!((bt[2].as_str(), bt[18].as_str(), bt[29].as_str()), ("&m2r_rf 2", "&m2r_rf 0", "&trans"));
        assert!(warning.is_none());
    }

    fn template_copy(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("m2r-prepare-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        crate::settings::ensure_zmk_config_template(&tmp).expect("template");
        tmp
    }

    #[test]
    fn retire_only_the_factory_op_combo() {
        let old = "    combos {\r\n        compatible = \"zmk,combos\";\r\n        /* O(8) + P(9) 同時押し: Alt+Tab */\r\n        combo_desk_gesture { timeout-ms = <60>; key-positions = <8 9>; bindings = <&lt 8 LA(TAB)>; };\r\n    };";
        for binding in ["&lt 8 LA(TAB)", "&lt_desk_gesture 8 0"] {
            let input = old.replace("&lt 8 LA(TAB)", binding);
            assert!(remove_legacy_desk_combo(&input).trim().is_empty());
            let custom = input.replace("<60>", "<25>");
            assert_eq!(remove_legacy_desk_combo(&custom), custom);
            let sibling = "combo_other { key-positions = <1 2>; bindings = <&kp X>; };";
            let mixed = input.replace("    };", &format!("{sibling}\n    }};"));
            let result = remove_legacy_desk_combo(&mixed);
            assert!(result.contains(sibling) && !result.contains("combo_desk_gesture"));
            assert_eq!(remove_legacy_desk_combo(&result), result);
        }
        let bundled = include_str!("../../../firmware/zmk-config/config/boards/shields/m2r/m2r.keymap");
        assert!(!bundled.contains("combo_desk_gesture"));
        assert!(bundled.contains("&kp O") && bundled.contains("&kp P"));
    }

    #[test]
    fn prepare_for_build_repairs_keymap_and_migrates_overlay() {
        let root = template_copy("migrate");
        let dir = shield_dir(&root);
        let km_path = dir.join("m2r.keymap");
        let ovl_path = dir.join("m2r_right.overlay");
        let template_keymap = fs::read_to_string(&km_path).unwrap();
        // 壊れたキーマップ: bt_layer の 1 キー目がノード名、2 キー目が引数なしの os_kp
        let broken = template_keymap.replacen(
            "&trans      &kp F7      &kp F8      &kp F9      &kp F12                             &bt BT_SEL 0",
            "&behavior_sensor_rotate_mouse_wheel_up_down &behavior_m2r_os_kp &behavior_m2r_os_app_switch &kp F9 &kp F12                             &bt BT_SEL 0",
            1,
        );
        assert_ne!(broken, template_keymap);
        fs::write(&km_path, &broken).unwrap();
        fs::write(&ovl_path, OLD_FORMAT_OVERLAY).unwrap();

        prepare_for_build(&root).expect("prepare");
        let km = fs::read_to_string(&km_path).unwrap();
        assert_eq!(
            km,
            template_keymap.replacen(
                "&trans      &kp F7      &kp F8      &kp F9      &kp F12                             &bt BT_SEL 0",
                "&trans &trans &os_app_switch &kp F9 &kp F12                             &bt BT_SEL 0",
                1,
            )
        );
        let ovl = fs::read_to_string(&ovl_path).unwrap();
        assert_eq!(ovl, upgrade_overlay(OLD_FORMAT_OVERLAY));
        assert!(overlay_uses_scale_processors(&ovl));

        // 2 回目は何も書き込まない (読み取り専用にして、書き込めば失敗するようにする)
        for path in [&km_path, &ovl_path] {
            let mut perm = fs::metadata(path).unwrap().permissions();
            perm.set_readonly(true);
            fs::set_permissions(path, perm).unwrap();
        }
        let second = prepare_for_build(&root);
        for path in [&km_path, &ovl_path] {
            let mut perm = fs::metadata(path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(path, perm).unwrap();
        }
        second.expect("second prepare must not write");
        assert_eq!(fs::read_to_string(&ovl_path).unwrap(), ovl);
        let _ = fs::remove_dir_all(&root);
    }

    /// 最初の版で作られたファイルが、テンプレートにある独自機能をすべて持つようになること。
    /// テンプレートに機能を加えて移行を忘れると、ここで失敗する
    #[test]
    fn first_release_files_gain_every_feature() {
        let root = template_copy("firstrelease");
        let dir = shield_dir(&root);
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        let (new_km, new_ovl) = (read("m2r.keymap"), read("m2r_right.overlay"));
        let old_km = include_str!("../tests/fixtures/v0.1/m2r.keymap");
        let old_ovl = include_str!("../tests/fixtures/v0.1/m2r_right.overlay");
        fs::write(dir.join("m2r.keymap"), old_km).unwrap();
        fs::write(dir.join("m2r_right.overlay"), old_ovl).unwrap();
        fs::write(dir.join("m2r.dtsi"), include_str!("../tests/fixtures/v0.1/m2r.dtsi")).unwrap();
        // 既定のフォルダでは、prepare_for_build がこの同期も行う
        crate::settings::ensure_zmk_config_template(&root).expect("sync");
        prepare_for_build(&root).expect("prepare");
        let (km, ovl) = (read("m2r.keymap"), read("m2r_right.overlay"));

        let re = Regex::new(r"(?m)^\s*(\w+)\s*:\s*[\w@]+\s*\{").unwrap();
        for (template, migrated) in [(&new_km, &km), (&new_ovl, &ovl)] {
            for label in re.captures_iter(template) {
                assert!(migrated.contains(&format!("{}:", &label[1])), "{} がありません", &label[1]);
            }
        }
        // カーソルの設定は利用者の値のまま新しい書き方になり、残りはテンプレートと同じ並びになる
        let processors = |text: &str| -> Vec<String> {
            Regex::new(r"input-processors\s*=\s*([^;]+);").unwrap()
                .captures_iter(extract_named_block(text, "trackball_listener").unwrap())
                .map(|c| c[1].to_string()).collect()
        };
        let (migrated, template) = (processors(&ovl), processors(&new_ovl));
        assert_eq!(migrated[0], "<&zip_m2r_temp_layer 5 10000>, <&zip_m2r_cursor_scale 800 1100>");
        assert_eq!(migrated[1..], template[1..]);
        assert!(read("m2r.dtsi").contains("m2r-live.dtsi"));

        // レイヤーの割り当ては変わらず、合計がテンプレートと同じ数になる
        let spares = |t: &str| t.matches("    M2R_SPARE(").count();
        let bindings = |t: &str| parse_keymap(t).into_iter().map(|l| l.bindings).collect::<Vec<_>>();
        assert_eq!(bindings(&km), bindings(&remove_legacy_desk_combo(old_km)));
        assert_eq!(parse_keymap(&km).len() + spares(&km), parse_keymap(&new_km).len() + spares(&new_km));

        prepare_for_build(&root).expect("second");
        assert_eq!((read("m2r.keymap"), read("m2r_right.overlay")), (km, ovl));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn overlay_upgrade_keeps_a_disabled_automouse() {
        let off = OLD_FORMAT_OVERLAY.replace("        input-processors = <&zip_temp_layer 5 10000>;\n", "");
        let upgraded = upgrade_overlay(&off);
        assert!(!parse_trackball(&upgraded).automouse_enabled);
        assert!(!upgraded.contains("zip_m2r_temp_layer"));
        let on = parse_trackball(&upgrade_overlay(OLD_FORMAT_OVERLAY));
        assert_eq!((on.automouse_enabled, on.automouse_layer, on.automouse_timeout_ms), (true, 5, 10000));
    }

    #[test]
    fn old_module_keeps_the_legacy_overlay_and_output() {
        let root = template_copy("oldmodule");
        let dir = shield_dir(&root);
        let ovl_path = dir.join("m2r_right.overlay");
        fs::write(&ovl_path, OLD_FORMAT_OVERLAY).unwrap();
        // 新しい binding を持たない古い外部フォルダ
        fs::remove_file(
            root.join("config/m2r-layer-notify/dts/bindings/input_processors/m2r,input-processor-cursor-scale.yaml"),
        )
        .unwrap();
        assert!(!module_supports_scale_processors(&root));

        prepare_for_build(&root).expect("prepare");
        assert_eq!(fs::read_to_string(&ovl_path).unwrap(), OLD_FORMAT_OVERLAY);

        // 保存しても旧形式のまま
        let mut bundle = load_bundle(&root).expect("bundle");
        bundle.trackball.cpi_x = 800;
        bundle.trackball.cpi_y = 800;
        bundle.trackball.cpi = 800;
        save_bundle(&root, &bundle).expect("save");
        let saved = fs::read_to_string(&ovl_path).unwrap();
        assert!(!saved.contains("zip_m2r_cursor_scale"));
        assert!(!saved.contains("zip_m2r_scroll_scale"));
        assert!(saved.contains("zip_scroll_scaler"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn current_module_saves_the_new_format() {
        let root = template_copy("newmodule");
        assert!(module_supports_scale_processors(&root));
        let ovl_path = shield_dir(&root).join("m2r_right.overlay");
        fs::write(&ovl_path, OLD_FORMAT_OVERLAY).unwrap();
        let bundle = load_bundle(&root).expect("bundle");
        save_bundle(&root, &bundle).expect("save");
        let saved = fs::read_to_string(&ovl_path).unwrap();
        assert!(overlay_uses_scale_processors(&saved));
        assert!(saved.contains("<&zip_m2r_cursor_scale 1000 1000>"));
        let _ = fs::remove_dir_all(&root);
    }

    /// 手動確認用: 環境変数 M2R_PREPARE_DIR の zmk-config フォルダへ prepare_for_build を実行する。
    /// 旧形式の overlay を移行してから、実際にファームウェアをビルドできるか確かめるときに使う
    /// (cargo test -- --ignored prepare_directory_from_env)
    #[test]
    #[ignore]
    fn prepare_directory_from_env() {
        let dir = std::env::var("M2R_PREPARE_DIR").expect("M2R_PREPARE_DIR");
        crate::settings::ensure_zmk_config_template(Path::new(&dir)).expect("sync");
        prepare_for_build(Path::new(&dir)).expect("prepare_for_build");
        let warning = prepare_rf_build(Path::new(&dir), &Path::new(&dir).join("rf-build")).expect("prepare_rf_build");
        println!("{warning:?}");
    }
}
