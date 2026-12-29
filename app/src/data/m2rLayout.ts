import type {
  KeymapLayer,
  KeymapMacro,
  StudioBehavior,
  StudioBinding,
  StudioLayer,
  StudioSnapshot,
} from "../types";

/**
 * M2R 物理レイアウト定義（firmware/zmk-config/config/boards/shields/m2r/m2r.dtsi 準拠）。
 * 単位は 1U = 100。回転角は度（dtsi の 1/100 度を 100 で割った値）。
 */
export interface PhysicalKey {
  index: number;
  side: "L" | "R";
  row: number;
  col: number;
  x: number;
  y: number;
  w: number;
  h: number;
  rot: number;
  rx: number;
  ry: number;
  isEncoder?: boolean;
}

export const M2R_KEYS: PhysicalKey[] = [
  // Row 0 (L5 + R5)
  { index: 0, side: "L", row: 0, col: 0, x: 9, y: 79, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 1, side: "L", row: 0, col: 1, x: 109, y: 38, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 2, side: "L", row: 0, col: 2, x: 209, y: 9, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 3, side: "L", row: 0, col: 3, x: 309, y: 24, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 4, side: "L", row: 0, col: 4, x: 409, y: 38, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 5, side: "R", row: 0, col: 1, x: 844, y: 38, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 6, side: "R", row: 0, col: 2, x: 944, y: 24, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 7, side: "R", row: 0, col: 3, x: 1044, y: 9, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 8, side: "R", row: 0, col: 4, x: 1144, y: 38, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 9, side: "R", row: 0, col: 5, x: 1244, y: 79, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  // Row 1 (L6 incl. Encoder + R6)
  { index: 10, side: "L", row: 1, col: 0, x: 9, y: 179, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 11, side: "L", row: 1, col: 1, x: 109, y: 138, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 12, side: "L", row: 1, col: 2, x: 209, y: 109, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 13, side: "L", row: 1, col: 3, x: 309, y: 124, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 14, side: "L", row: 1, col: 4, x: 409, y: 138, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 15, side: "L", row: 1, col: 5, x: 513, y: 167, w: 100, h: 100, rot: 0, rx: 0, ry: 0, isEncoder: true },
  { index: 16, side: "R", row: 1, col: 0, x: 744, y: 171, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 17, side: "R", row: 1, col: 1, x: 844, y: 138, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 18, side: "R", row: 1, col: 2, x: 944, y: 124, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 19, side: "R", row: 1, col: 3, x: 1044, y: 109, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 20, side: "R", row: 1, col: 4, x: 1144, y: 138, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 21, side: "R", row: 1, col: 5, x: 1244, y: 179, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  // Row 2 (L6 + R6)
  { index: 22, side: "L", row: 2, col: 0, x: 9, y: 279, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 23, side: "L", row: 2, col: 1, x: 109, y: 238, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 24, side: "L", row: 2, col: 2, x: 209, y: 209, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 25, side: "L", row: 2, col: 3, x: 309, y: 224, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 26, side: "L", row: 2, col: 4, x: 409, y: 238, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 27, side: "L", row: 2, col: 5, x: 509, y: 271, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 28, side: "R", row: 2, col: 0, x: 744, y: 271, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 29, side: "R", row: 2, col: 1, x: 844, y: 238, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 30, side: "R", row: 2, col: 2, x: 944, y: 224, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 31, side: "R", row: 2, col: 3, x: 1044, y: 209, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 32, side: "R", row: 2, col: 4, x: 1144, y: 238, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 33, side: "R", row: 2, col: 5, x: 1244, y: 279, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  // Row 3 (L6 + R3; 右の col 2..4 は 25mm トラックボール位置)
  { index: 34, side: "L", row: 3, col: 0, x: 9, y: 379, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 35, side: "L", row: 3, col: 1, x: 109, y: 338, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 36, side: "L", row: 3, col: 2, x: 209, y: 309, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 37, side: "L", row: 3, col: 3, x: 346, y: 363, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
  { index: 38, side: "L", row: 3, col: 4, x: 456, y: 370, w: 100, h: 100, rot: 10, rx: 506, ry: 420 },
  { index: 39, side: "L", row: 3, col: 5, x: 565, y: 401, w: 100, h: 100, rot: 20, rx: 615, ry: 451 },
  { index: 40, side: "R", row: 3, col: 0, x: 692, y: 412, w: 100, h: 100, rot: -20, rx: 742, ry: 462 },
  { index: 41, side: "R", row: 3, col: 1, x: 809, y: 382, w: 100, h: 100, rot: -10, rx: 859, ry: 432 },
  { index: 42, side: "R", row: 3, col: 5, x: 1244, y: 379, w: 100, h: 100, rot: 0, rx: 0, ry: 0 },
];

export interface KeyPreset {
  code: string;
  label: string;
  hidUsage?: number; // ZMK Studio &kp 用 (Page 0x07 << 16 | usage)
}

export interface KeyCategory {
  id: string;
  name: string;
  items: KeyPreset[];
}

const kb = (usage: number) => (0x07 << 16) | usage;
const cons = (usage: number) => (0x0c << 16) | usage;
const shift = (usage: number) => (0x02 << 24) | usage;

export const KEY_CATEGORIES: KeyCategory[] = [
  {
    id: "alpha",
    name: "英字",
    items: "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((ch, i) => ({
      code: `&kp ${ch}`,
      label: ch,
      hidUsage: kb(0x04 + i),
    })),
  },
  {
    id: "num",
    name: "数字・記号",
    items: [
      { code: "&kp N1", label: "1", hidUsage: kb(0x1e) },
      { code: "&kp N2", label: "2", hidUsage: kb(0x1f) },
      { code: "&kp N3", label: "3", hidUsage: kb(0x20) },
      { code: "&kp N4", label: "4", hidUsage: kb(0x21) },
      { code: "&kp N5", label: "5", hidUsage: kb(0x22) },
      { code: "&kp N6", label: "6", hidUsage: kb(0x23) },
      { code: "&kp N7", label: "7", hidUsage: kb(0x24) },
      { code: "&kp N8", label: "8", hidUsage: kb(0x25) },
      { code: "&kp N9", label: "9", hidUsage: kb(0x26) },
      { code: "&kp N0", label: "0", hidUsage: kb(0x27) },
      // 基本記号
      { code: "&kp MINUS", label: "-", hidUsage: kb(0x2d) },
      { code: "&kp EQUAL", label: "=", hidUsage: kb(0x2e) },
      { code: "&kp LBKT", label: "[", hidUsage: kb(0x2f) },
      { code: "&kp RBKT", label: "]", hidUsage: kb(0x30) },
      { code: "&kp BSLH", label: "\\", hidUsage: kb(0x31) },
      { code: "&kp SEMI", label: ";", hidUsage: kb(0x33) },
      { code: "&kp SQT", label: "'", hidUsage: kb(0x34) },
      { code: "&kp GRAVE", label: "`", hidUsage: kb(0x35) },
      { code: "&kp COMMA", label: ",", hidUsage: kb(0x36) },
      { code: "&kp DOT", label: ".", hidUsage: kb(0x37) },
      { code: "&kp FSLH", label: "/", hidUsage: kb(0x38) },
      // シフト記号
      { code: "&kp EXCL", label: "!", hidUsage: shift(kb(0x1e)) },
      { code: "&kp AT", label: "@", hidUsage: shift(kb(0x1f)) },
      { code: "&kp HASH", label: "#", hidUsage: shift(kb(0x20)) },
      { code: "&kp DLLR", label: "$", hidUsage: shift(kb(0x21)) },
      { code: "&kp PRCNT", label: "%", hidUsage: shift(kb(0x22)) },
      { code: "&kp CARET", label: "^", hidUsage: shift(kb(0x23)) },
      { code: "&kp AMPS", label: "&", hidUsage: shift(kb(0x24)) },
      { code: "&kp ASTRK", label: "*", hidUsage: shift(kb(0x25)) },
      { code: "&kp LPAR", label: "(", hidUsage: shift(kb(0x26)) },
      { code: "&kp RPAR", label: ")", hidUsage: shift(kb(0x27)) },
      { code: "&kp UNDER", label: "_", hidUsage: shift(kb(0x2d)) },
      { code: "&kp PLUS", label: "+", hidUsage: shift(kb(0x2e)) },
      { code: "&kp LBRC", label: "{", hidUsage: shift(kb(0x2f)) },
      { code: "&kp RBRC", label: "}", hidUsage: shift(kb(0x30)) },
      { code: "&kp PIPE", label: "|", hidUsage: shift(kb(0x31)) },
      { code: "&kp COLON", label: ":", hidUsage: shift(kb(0x33)) },
      { code: "&kp DQT", label: "\"", hidUsage: shift(kb(0x34)) },
      { code: "&kp TILDE", label: "~", hidUsage: shift(kb(0x35)) },
      { code: "&kp LT", label: "<", hidUsage: shift(kb(0x36)) },
      { code: "&kp GT", label: ">", hidUsage: shift(kb(0x37)) },
      { code: "&kp QMARK", label: "?", hidUsage: shift(kb(0x38)) },
    ],
  },
  {
    id: "mod",
    name: "修飾・制御",
    items: [
      { code: "&kp SPACE", label: "Space", hidUsage: kb(0x2c) },
      { code: "&kp RET", label: "Enter", hidUsage: kb(0x28) },
      { code: "&kp BSPC", label: "BS", hidUsage: kb(0x2a) },
      { code: "&kp DEL", label: "Del", hidUsage: kb(0x4c) },
      { code: "&kp TAB", label: "Tab", hidUsage: kb(0x2b) },
      { code: "&kp ESC", label: "Esc", hidUsage: kb(0x29) },
      { code: "&kp LCTRL", label: "Ctrl", hidUsage: kb(0xe0) },
      { code: "&kp LSHFT", label: "Shift", hidUsage: kb(0xe1) },
      { code: "&kp LALT", label: "Alt", hidUsage: kb(0xe2) },
      { code: "&kp LGUI", label: "Win", hidUsage: kb(0xe3) },
      { code: "&kp LANG1", label: "かな", hidUsage: kb(0x90) },
      { code: "&kp LANG2", label: "英数", hidUsage: kb(0x91) },
      { code: "&kp LEFT", label: "←", hidUsage: kb(0x50) },
      { code: "&kp DOWN", label: "↓", hidUsage: kb(0x51) },
      { code: "&kp UP", label: "↑", hidUsage: kb(0x52) },
      { code: "&kp RIGHT", label: "→", hidUsage: kb(0x4f) },
      { code: "&kp HOME", label: "Home", hidUsage: kb(0x4a) },
      { code: "&kp END", label: "End", hidUsage: kb(0x4d) },
      { code: "&kp PG_UP", label: "PgUp", hidUsage: kb(0x4b) },
      { code: "&kp PG_DN", label: "PgDn", hidUsage: kb(0x4e) },
    ],
  },
  {
    id: "func",
    name: "Fキー・編集",
    items: [
      { code: "&kp F1", label: "F1", hidUsage: kb(0x3a) },
      { code: "&kp F2", label: "F2", hidUsage: kb(0x3b) },
      { code: "&kp F3", label: "F3", hidUsage: kb(0x3c) },
      { code: "&kp F4", label: "F4", hidUsage: kb(0x3d) },
      { code: "&kp F5", label: "F5", hidUsage: kb(0x3e) },
      { code: "&kp F6", label: "F6", hidUsage: kb(0x3f) },
      { code: "&kp F7", label: "F7", hidUsage: kb(0x40) },
      { code: "&kp F8", label: "F8", hidUsage: kb(0x41) },
      { code: "&kp F9", label: "F9", hidUsage: kb(0x42) },
      { code: "&kp F10", label: "F10", hidUsage: kb(0x43) },
      { code: "&kp F11", label: "F11", hidUsage: kb(0x44) },
      { code: "&kp F12", label: "F12", hidUsage: kb(0x45) },
      { code: "&kp F24", label: "HUD", hidUsage: kb(0x73) },
      { code: "&kp PSCRN", label: "PrtSc", hidUsage: kb(0x46) },
      { code: "&kp INS", label: "Ins", hidUsage: kb(0x49) },
      { code: "&kp CAPS", label: "Caps", hidUsage: kb(0x39) },
    ],
  },
  {
    id: "mouse",
    name: "マウス・メディア",
    items: [
      { code: "&mkp LCLK", label: "左クリック" },
      { code: "&mkp RCLK", label: "右クリック" },
      { code: "&mkp MCLK", label: "中クリック" },
      { code: "&mkp MB4", label: "戻る" },
      { code: "&mkp MB5", label: "進む" },
      { code: "&kp C_MUTE", label: "Mute", hidUsage: cons(0xe2) },
      { code: "&kp C_VOL_UP", label: "Vol+", hidUsage: cons(0xe9) },
      { code: "&kp C_VOL_DN", label: "Vol-", hidUsage: cons(0xea) },
      { code: "&kp C_PP", label: "Play", hidUsage: cons(0xcd) },
    ],
  },
  {
    id: "layer",
    name: "レイヤー・BLE",
    items: [
      { code: "&mo 1", label: "MO 1" },
      { code: "&mo 2", label: "MO 2" },
      { code: "&mo 3", label: "MO 3" },
      { code: "&to 0", label: "TO 0" },
      { code: "&to 1", label: "TO 1" },
      { code: "&trans", label: "▽" },
      { code: "&none", label: "×" },
      { code: "&bt BT_SEL 0", label: "BT 1" },
      { code: "&bt BT_SEL 1", label: "BT 2" },
      { code: "&bt BT_SEL 2", label: "BT 3" },
      { code: "&bt BT_SEL 3", label: "BT 4" },
      { code: "&bt BT_SEL 4", label: "BT 5" },
      { code: "&bt BT_CLR", label: "BT Clr" },
      { code: "&bt BT_CLR_ALL", label: "全消去" },
      { code: "&out OUT_TOG", label: "USB/Wireless" },
      { code: "&m2r_rf 2", label: "2.4G 1" },
      { code: "&m2r_rf 3", label: "2.4G 2" },
      { code: "&m2r_rf 4", label: "2.4G 3" },
      { code: "&m2r_rf 5", label: "2.4G 4" },
      { code: "&m2r_rf 6", label: "2.4G 5" },
      { code: "&m2r_rf 0", label: "BLE/2.4G" },
      { code: "&m2r_rf 1", label: "2.4G 登録" },
      { code: "&bootloader", label: "Boot" },
      { code: "&studio_unlock", label: "Studio" },
    ],
  },
];

export const MOD_PRESETS: KeyPreset[] = [
  { code: "LCTRL", label: "LCtrl", hidUsage: kb(0xe0) },
  { code: "LSHFT", label: "LShift", hidUsage: kb(0xe1) },
  { code: "LALT", label: "LAlt", hidUsage: kb(0xe2) },
  { code: "LGUI", label: "LWin", hidUsage: kb(0xe3) },
  { code: "RCTRL", label: "RCtrl", hidUsage: kb(0xe4) },
  { code: "RSHFT", label: "RShift", hidUsage: kb(0xe5) },
  { code: "RALT", label: "RAlt", hidUsage: kb(0xe6) },
  { code: "RGUI", label: "RWin", hidUsage: kb(0xe7) },
];

// ZMK の長名・別名キーコードを正規キーコード名へ正規化するマップ
const KEYCODE_ALIASES: Record<string, string> = {
  NUMBER_0: "N0",
  NUMBER_1: "N1",
  NUMBER_2: "N2",
  NUMBER_3: "N3",
  NUMBER_4: "N4",
  NUMBER_5: "N5",
  NUMBER_6: "N6",
  NUMBER_7: "N7",
  NUMBER_8: "N8",
  NUMBER_9: "N9",
  EXCLAMATION: "EXCL",
  AT_SIGN: "AT",
  POUND: "HASH",
  DOLLAR: "DLLR",
  PERCENT: "PRCNT",
  AMPERSAND: "AMPS",
  ASTERISK: "ASTRK",
  STAR: "ASTRK",
  LEFT_PARENTHESIS: "LPAR",
  RIGHT_PARENTHESIS: "RPAR",
  UNDERSCORE: "UNDER",
  LEFT_BRACKET: "LBKT",
  RIGHT_BRACKET: "RBKT",
  LEFT_BRACE: "LBRC",
  RIGHT_BRACE: "RBRC",
  BACKSLASH: "BSLH",
  SEMICOLON: "SEMI",
  SINGLE_QUOTE: "SQT",
  APOSTROPHE: "SQT",
  APOS: "SQT",
  DOUBLE_QUOTES: "DQT",
  PERIOD: "DOT",
  SLASH: "FSLH",
  LESS_THAN: "LT",
  GREATER_THAN: "GT",
  QUESTION: "QMARK",
  RETURN: "RET",
  ENTER: "RET",
  BACKSPACE: "BSPC",
  DELETE: "DEL",
  ESCAPE: "ESC",
  PAGE_UP: "PG_UP",
  PAGE_DOWN: "PG_DN",
  PRINTSCREEN: "PSCRN",
  INSERT: "INS",
  CAPSLOCK: "CAPS",
  CLCK: "CAPS",
  LEFT_ARROW: "LEFT",
  DOWN_ARROW: "DOWN",
  UP_ARROW: "UP",
  RIGHT_ARROW: "RIGHT",
  LEFT_CONTROL: "LCTRL",
  LCTL: "LCTRL",
  RIGHT_CONTROL: "RCTRL",
  RCTL: "RCTRL",
  LEFT_SHIFT: "LSHFT",
  LSHIFT: "LSHFT",
  RIGHT_SHIFT: "RSHFT",
  RSHIFT: "RSHFT",
  LEFT_ALT: "LALT",
  RIGHT_ALT: "RALT",
  LEFT_GUI: "LGUI",
  LEFT_WIN: "LGUI",
  LEFT_COMMAND: "LGUI",
  LEFT_META: "LGUI",
  LCMD: "LGUI",
  LWIN: "LGUI",
  LMETA: "LGUI",
  RIGHT_GUI: "RGUI",
  RIGHT_WIN: "RGUI",
  RIGHT_COMMAND: "RGUI",
  RIGHT_META: "RGUI",
  RCMD: "RGUI",
  RWIN: "RGUI",
  RMETA: "RGUI",
  LANGUAGE_1: "LANG1",
  LANGUAGE_2: "LANG2",
  C_VOLUME_UP: "C_VOL_UP",
  K_VOL_UP: "C_VOL_UP",
  C_VOLUME_DOWN: "C_VOL_DN",
  K_VOL_DN: "C_VOL_DN",
  K_MUTE: "C_MUTE",
  C_PLAY_PAUSE: "C_PP",
};

// ピッカー未掲載でも記号・短縮名で表示したい補助キーコード
const EXTRA_KEYCODE_LABEL: Record<string, string> = {
  C_NEXT: "Next",
  C_PREV: "Prev",
  C_STOP: "Stop",
  C_BRI_UP: "輝度+",
  C_BRI_DN: "輝度-",
  K_APP: "Menu",
  PAUSE_BREAK: "Pause",
  SCROLLLOCK: "ScrLk",
  INT1: "ろ",
  INT2: "かな",
  INT3: "¥",
  INT4: "変換",
  INT5: "無変換",
  KP_N0: "KP0",
  KP_N1: "KP1",
  KP_N2: "KP2",
  KP_N3: "KP3",
  KP_N4: "KP4",
  KP_N5: "KP5",
  KP_N6: "KP6",
  KP_N7: "KP7",
  KP_N8: "KP8",
  KP_N9: "KP9",
  KP_PLUS: "+",
  KP_MINUS: "-",
  KP_MULTIPLY: "*",
  KP_DIVIDE: "/",
  KP_DOT: ".",
  KP_ENTER: "Enter",
  KP_EQUAL: "=",
};

// ピッカー未掲載の補助キーコード用 HID Usage テーブル (ZMK hid_usage.h 準拠)
const EXTRA_KEYCODE_HID: Record<string, number> = {
  C_NEXT: cons(0xb5),
  C_PREV: cons(0xb6),
  C_STOP: cons(0xb7),
  C_BRI_UP: cons(0x6f),
  C_BRI_DN: cons(0x70),
  K_APP: kb(0x65),
  PAUSE_BREAK: kb(0x48),
  SCROLLLOCK: kb(0x47),
  F13: kb(0x68),
  F14: kb(0x69),
  F15: kb(0x6a),
  F16: kb(0x6b),
  F17: kb(0x6c),
  F18: kb(0x6d),
  F19: kb(0x6e),
  F20: kb(0x6f),
  F21: kb(0x70),
  F22: kb(0x71),
  F23: kb(0x72),
  F24: kb(0x73),
  INT1: kb(0x87),
  INT2: kb(0x88),
  INT3: kb(0x89),
  INT4: kb(0x8a),
  INT5: kb(0x8b),
  KP_DIVIDE: kb(0x54),
  KP_MULTIPLY: kb(0x55),
  KP_MINUS: kb(0x56),
  KP_PLUS: kb(0x57),
  KP_ENTER: kb(0x58),
  KP_N1: kb(0x59),
  KP_N2: kb(0x5a),
  KP_N3: kb(0x5b),
  KP_N4: kb(0x5c),
  KP_N5: kb(0x5d),
  KP_N6: kb(0x5e),
  KP_N7: kb(0x5f),
  KP_N8: kb(0x60),
  KP_N9: kb(0x61),
  KP_N0: kb(0x62),
  KP_DOT: kb(0x63),
  KP_EQUAL: kb(0x67),
};

// マウスボタン (&mkp) のラベル
const MOUSE_BUTTON_LABEL: Record<string, string> = {
  LCLK: "左クリック",
  MB1: "左クリック",
  RCLK: "右クリック",
  MB2: "右クリック",
  MCLK: "中クリック",
  MB3: "中クリック",
  MB4: "戻る",
  MB5: "進む",
};

// マウススクロール (&msc) のラベル
const MOUSE_SCROLL_LABEL: Record<string, string> = {
  SCRL_UP: "↑",
  SCRL_DOWN: "↓",
  SCRL_LEFT: "←",
  SCRL_RIGHT: "→",
};

// ZMK の修飾関数ラッパー (LC/LS/LA/LG/RC/RS/RA/RG) 定義
const MOD_WRAPPER_INFO: Record<
  string,
  { full: string; medium: string; tiny: string; bit: number }
> = {
  LC: { full: "Ctrl", medium: "Ctrl", tiny: "C", bit: 0x01 },
  LS: { full: "Shift", medium: "⇧", tiny: "S", bit: 0x02 },
  LA: { full: "Alt", medium: "Alt", tiny: "A", bit: 0x04 },
  LG: { full: "Win", medium: "Win", tiny: "W", bit: 0x08 },
  RC: { full: "RCtrl", medium: "RCtrl", tiny: "RC", bit: 0x10 },
  RS: { full: "RShift", medium: "R⇧", tiny: "RS", bit: 0x20 },
  RA: { full: "RAlt", medium: "RAlt", tiny: "RA", bit: 0x40 },
  RG: { full: "RWin", medium: "RWin", tiny: "RW", bit: 0x80 },
};

const LABEL_MAP: Record<string, string> = Object.fromEntries(
  KEY_CATEGORIES.flatMap((c) => c.items.map((it) => [it.code, it.label]))
);

const KEYCODE_LABEL: Record<string, string> = Object.fromEntries(
  KEY_CATEGORIES.flatMap((c) =>
    c.items
      .filter((it) => it.code.startsWith("&kp "))
      .map((it) => [it.code.slice(4), it.label])
  )
);

const MOD_LABEL: Record<string, string> = Object.fromEntries(
  MOD_PRESETS.map((m) => [m.code, m.label])
);

function normalizeKeycode(keyName: string): string {
  const trimmed = keyName.trim();
  return KEYCODE_ALIASES[trimmed] ?? trimmed;
}

/** LC(LS(TAB)) のような ZMK 修飾ラッパーを分解する */
function unwrapModifiers(expr: string): { mods: string[]; inner: string } {
  const mods: string[] = [];
  let cur = expr.trim();
  for (let depth = 0; depth < 8; depth++) {
    const m = /^(LC|LS|LA|LG|RC|RS|RA|RG)\((.+)\)$/.exec(cur);
    if (!m) break;
    // 外側の括弧が先頭と末尾で対応しているか確認
    let balance = 0;
    let balanced = true;
    const body = m[2];
    for (let i = 0; i < body.length; i++) {
      if (body[i] === "(") balance++;
      else if (body[i] === ")") {
        balance--;
        if (balance < 0) {
          balanced = false;
          break;
        }
      }
    }
    if (!balanced || balance !== 0) break;
    mods.push(m[1]);
    cur = body.trim();
  }
  return { mods, inner: cur };
}

function formatModCompact(mods: string[]): string | undefined {
  if (mods.length === 0) return undefined;
  if (mods.length === 1) return MOD_WRAPPER_INFO[mods[0]]?.full ?? mods[0];
  if (mods.length === 2) {
    return mods.map((m) => MOD_WRAPPER_INFO[m]?.medium ?? m).join("+");
  }
  return mods.map((m) => MOD_WRAPPER_INFO[m]?.tiny ?? m).join("+");
}

function formatModFull(mods: string[], os: "windows" | "macos" = "windows"): string {
  return mods
    .map((m) => {
      if (os === "macos") {
        if (m === "LG") return "Cmd";
        if (m === "RG") return "RCmd";
        if (m === "LA") return "Opt";
        if (m === "RA") return "ROpt";
      }
      return MOD_WRAPPER_INFO[m]?.full ?? m;
    })
    .join("+");
}

function baseKeycodeLabel(keyName: string): string {
  const norm = normalizeKeycode(keyName);
  return KEYCODE_LABEL[norm] ?? MOD_LABEL[norm] ?? EXTRA_KEYCODE_LABEL[norm] ?? norm;
}

function formatKeyExpr(expr: string): { main: string; sub?: string } {
  const { mods, inner } = unwrapModifiers(expr);
  return {
    main: baseKeycodeLabel(inner),
    sub: formatModCompact(mods),
  };
}

export function formatBindingLabel(
  binding: string,
  macros?: KeymapMacro[]
): {
  main: string;
  hold?: string;
  sub?: string;
} {
  const trimmed = binding.trim();
  const parts = trimmed.split(/\s+/);

  if (macros && parts.length === 1 && trimmed.startsWith("&")) {
    const macroId = trimmed.slice(1);
    const found = macros.find((m) => m.id === macroId);
    if (found) {
      return { main: found.displayName || found.id, sub: "MACRO" };
    }
  }

  if (parts[0] === "&lt" && parts.length >= 3) {
    const tap = formatKeyExpr(parts.slice(2).join(" "));
    return {
      main: tap.main,
      sub: tap.sub,
      hold: `Layer(${parts[1]})`,
    };
  }
  if (parts[0] === "&mt" && parts.length >= 3) {
    const tap = formatKeyExpr(parts.slice(2).join(" "));
    const modNorm = normalizeKeycode(parts[1]);
    return {
      main: tap.main,
      sub: tap.sub,
      hold: MOD_LABEL[modNorm] ?? parts[1],
    };
  }
  if (
    (parts[0] === "&mo" || parts[0] === "&to" || parts[0] === "&tog" || parts[0] === "&sl") &&
    parts[1]
  ) {
    return {
      main: `Layer(${parts[1]})`,
      sub: parts[0].slice(1).toUpperCase(),
    };
  }
  if (parts[0] === "&mkp" && parts[1]) {
    return {
      main: MOUSE_BUTTON_LABEL[parts[1]] ?? parts[1],
      sub: "MOUSE",
    };
  }
  if (parts[0] === "&msc" && parts[1]) {
    return {
      main: MOUSE_SCROLL_LABEL[parts[1]] ?? parts[1],
      sub: "SCROLL",
    };
  }
  if (parts[0] === "&bt" && parts[1]) {
    if (parts[1] === "BT_SEL" && parts[2] !== undefined) {
      return { main: /^\d+$/.test(parts[2]) ? `BT ${Number(parts[2]) + 1}` : `BT ${parts[2]}`, sub: "BLE" };
    }
    if (parts[1] === "BT_CLR") return { main: "BT Clr", sub: "BLE" };
    if (parts[1] === "BT_CLR_ALL") return { main: "全消去", sub: "BLE" };
    if (parts[1] === "BT_NXT") return { main: "BT 次", sub: "BLE" };
    if (parts[1] === "BT_PRV") return { main: "BT 前", sub: "BLE" };
    if (parts[1] === "BT_DISC" && parts[2] !== undefined) {
      return { main: /^\d+$/.test(parts[2]) ? `切断 ${Number(parts[2]) + 1}` : `切断 ${parts[2]}`, sub: "BLE" };
    }
    return { main: parts.slice(1).join(" "), sub: "BLE" };
  }
  if (parts[0] === "&out" && parts[1]) {
    if (parts[1] === "OUT_TOG") return { main: "USB", sub: "Wireless" };
    if (parts[1] === "OUT_USB") return { main: "USB", sub: "OUT" };
    if (parts[1] === "OUT_BLE") return { main: "Wireless", sub: "OUT" };
  }
  if (trimmed === "&m2r_rf 0") return { main: "BLE/2.4G", sub: "切替" };
  if (trimmed === "&m2r_rf 1") return { main: "2.4G", sub: "登録" };
  if (/^&m2r_rf [2-6]$/.test(trimmed)) return { main: `2.4G ${Number(trimmed.slice(-1)) - 1}`, sub: "ドングル" };
  if (trimmed === "&bootloader") return { main: "Boot", sub: "SYS" };
  if (trimmed === "&sys_reset") return { main: "Reset", sub: "SYS" };
  if (trimmed === "&soft_off") return { main: "電源OFF", sub: "SYS" };

  if (LABEL_MAP[trimmed]) {
    return { main: LABEL_MAP[trimmed] };
  }
  if (parts[0] === "&kp" && parts[1]) {
    return formatKeyExpr(parts.slice(1).join(" "));
  }
  if (parts[0] === "&os_kp" && parts.length >= 3) {
    const winPart = formatKeyExpr(parts[1]);
    return {
      main: winPart.main,
      sub: winPart.sub ? `${winPart.sub}·OS` : "OS",
    };
  }
  if (parts.length >= 2) {
    return { main: parts.slice(1).join(" "), sub: parts[0].replace(/^&/, "") };
  }
  return { main: trimmed.replace(/^&/, "") || "—" };
}

/** 選択中キー表示やツールチップ向けの 1 行サマリー文字列を返す */
export function formatBindingSummary(binding: string, macros?: KeymapMacro[]): string {
  const trimmed = binding.trim();
  const parts = trimmed.split(/\s+/);
  if (macros && parts.length === 1 && trimmed.startsWith("&")) {
    const found = macros.find((m) => m.id === trimmed.slice(1));
    if (found) return `マクロ: ${found.displayName || found.id}`;
  }
  if (parts[0] === "&kp" && parts[1]) {
    return labelForKeycode(parts.slice(1).join(" "));
  }
  if (parts[0] === "&os_kp" && parts.length >= 3) {
    const winLbl = labelForKeycode(parts[1], "windows");
    const macLbl = labelForKeycode(parts[2], "macos");
    return `Win: ${winLbl} / Mac: ${macLbl}`;
  }
  if (parts[0] === "&lt" && parts.length >= 3) {
    return `${labelForKeycode(parts.slice(2).join(" "))} / 長押し Layer(${parts[1]})`;
  }
  if (parts[0] === "&mt" && parts.length >= 3) {
    const modNorm = normalizeKeycode(parts[1]);
    const modLbl = MOD_LABEL[modNorm] ?? parts[1];
    return `${labelForKeycode(parts.slice(2).join(" "))} / 長押し ${modLbl}`;
  }
  if (trimmed === "&out OUT_TOG") return "USB/Wireless";
  const { main, sub } = formatBindingLabel(trimmed, macros);
  return sub ? `${sub}: ${main}` : main;
}

export function labelForKeycode(
  keyName: string,
  os: "windows" | "macos" = "windows"
): string {
  const { mods, inner } = unwrapModifiers(keyName);
  const base = baseKeycodeLabel(inner);
  return mods.length > 0 ? `${formatModFull(mods, os)}+${base}` : base;
}

/** `&os_kp <win> <mac>` / `&kp <common>` を OS 別キーコードへ分解する */
export function parseOsKpBinding(raw: string): {
  isOsSplit: boolean;
  winKey: string;
  macKey: string;
} | null {
  const trimmed = raw.trim();
  const parts = trimmed.split(/\s+/);
  if (parts[0] === "&os_kp" && parts.length === 3) {
    return { isOsSplit: true, winKey: parts[1], macKey: parts[2] };
  }
  if (parts[0] === "&kp" && parts.length === 2) {
    return { isOsSplit: false, winKey: parts[1], macKey: parts[1] };
  }
  return null;
}

export function buildOsKpBinding(winKey: string, macKey: string): string {
  const w = winKey.trim();
  const m = macKey.trim();
  if (!w && !m) return "&none";
  if (w === m) return `&kp ${w}`;
  return `&os_kp ${w || m} ${m || w}`;
}

export function findKeycodeHidUsage(keyName: string): number | undefined {
  const { mods, inner } = unwrapModifiers(keyName);
  const norm = normalizeKeycode(inner);
  const kpCode = `&kp ${norm}`;
  let usage: number | undefined;
  for (const cat of KEY_CATEGORIES) {
    const found = cat.items.find((it) => it.code === kpCode);
    if (found?.hidUsage !== undefined) {
      usage = found.hidUsage;
      break;
    }
  }
  if (usage === undefined) {
    const mod = MOD_PRESETS.find((m) => m.code === norm);
    usage = mod?.hidUsage ?? EXTRA_KEYCODE_HID[norm];
  }
  if (usage === undefined) return undefined;
  let modBits = 0;
  for (const m of mods) {
    modBits |= MOD_WRAPPER_INFO[m]?.bit ?? 0;
  }
  return modBits !== 0 ? ((modBits << 24) | usage) >>> 0 : usage;
}

export function findHidUsage(binding: string): number | undefined {
  const trimmed = binding.trim();
  if (trimmed.startsWith("&kp ")) {
    return findKeycodeHidUsage(trimmed.slice(4));
  }
  for (const cat of KEY_CATEGORIES) {
    const found = cat.items.find((it) => it.code === trimmed);
    if (found?.hidUsage !== undefined) return found.hidUsage;
  }
  return undefined;
}

// ZMK dt-bindings/zmk/pointing.h の MB1..MB5 定数
const MKP_PARAM_MAP: Record<string, number> = {
  MB1: 1 << 0,
  LCLK: 1 << 0,
  MB2: 1 << 1,
  RCLK: 1 << 1,
  MB3: 1 << 2,
  MCLK: 1 << 2,
  MB4: 1 << 3,
  MB5: 1 << 4,
};

// ZMK dt-bindings/zmk/bt.h の BT_*_CMD 定数
const BT_CMD_MAP: Record<string, number> = {
  BT_CLR: 0,
  BT_NXT: 1,
  BT_PRV: 2,
  BT_SEL: 3,
  BT_CLR_ALL: 4,
  BT_DISC: 5,
};

// ZMK dt-bindings/zmk/outputs.h の OUT_* 定数
const OUT_CMD_MAP: Record<string, number> = {
  OUT_TOG: 0,
  OUT_USB: 1,
  OUT_BLE: 2,
  OUT_NONE: 3,
};

export type StudioResolveResult =
  | { ok: true; binding: StudioBinding }
  | { ok: false; reason: string };

/** Studio が返す引数の種類: HID はキーコード、layer はレイヤー ID、zero は 0 固定の予備、number は数値 */
type StudioArgKind = "hid" | "layer" | "zero" | "number";

interface StudioBehaviorSpec {
  /** m2r.keymap などへ書ける DT ラベル */
  label: string;
  args: StudioArgKind[];
}

// m2r.keymap の `label: node_name {` のうち #binding-cells を持つ独自 behavior。
// display-name がないので、Studio の displayName にはラベルではなくノード名が入ります。
const M2R_BEHAVIOR_BY_NODE: Record<string, StudioBehaviorSpec> = {
  behavior_m2r_os_kp: { label: "os_kp", args: ["hid", "hid"] },
  behavior_m2r_os_app_switch: { label: "os_app_switch", args: [] },
  behavior_lt_desk_gesture: { label: "lt_desk_gesture", args: ["layer", "zero"] },
  // 2.4GHz ドングル (0: Bluetooth と切り替え、1: ドングルと組にし直す、2〜6: 1〜5 番のドングルを使う)
  m2r_rf: { label: "m2r_rf", args: ["number"] },
};

const M2R_NODE_BY_LABEL: Record<string, string> = Object.fromEntries(
  Object.entries(M2R_BEHAVIOR_BY_NODE).map(([node, spec]) => [spec.label, node])
);

// #sensor-binding-cells を持つ behavior (ロータリーエンコーダー専用)。キーには置けません。
const M2R_SENSOR_ONLY_NODES = new Set([
  "behavior_sensor_rotate_mouse_wheel_up_down",
  "behavior_scroll_up_down_rev",
  "behavior_scroll_up_down_fast",
  "behavior_scroll_up_down_fast_rev",
  "behavior_win_switcher",
  "behavior_win_switcher_rev",
  "behavior_enc_none",
  "behavior_m2r_enc_kp",
]);

// ZMK 標準 behavior のうち、display-name とラベルが異なるもの (zmk/app/dts/behaviors)。
// 小文字化した display-name で引きます。
const STANDARD_BEHAVIOR_BY_DISPLAY_NAME: Record<string, StudioBehaviorSpec> = {
  "caps word": { label: "caps_word", args: [] },
  "grave/escape": { label: "gresc", args: [] },
  "key repeat": { label: "key_repeat", args: [] },
  "key toggle": { label: "kt", args: ["hid"] },
  "sticky key": { label: "sk", args: ["hid"] },
};

/** ZMK バインディング文字列を ZMK Studio RPC 用の StudioBinding へ変換する */
export function resolveStudioBinding(
  bindingCode: string,
  behaviors: StudioBehavior[],
  studioLayers: StudioLayer[],
  macros: KeymapMacro[] = []
): StudioResolveResult {
  const trimmed = bindingCode.trim();
  const parts = trimmed.split(/\s+/);
  const head = parts[0];

  // "Key Press" が "Mouse Key Press" に部分一致するバグを防ぐため、完全一致で検索する
  const findExact = (displayName: string) =>
    behaviors.find(
      (b) => b.displayName.trim().toLowerCase() === displayName.trim().toLowerCase()
    );

  const resolveLayerId = (raw: string | undefined): number | undefined => {
    if (raw === undefined || !/^\d+$/.test(raw)) return undefined;
    const idx = Number(raw);
    return studioLayers[idx]?.id;
  };

  if (head === "&kp" && parts.length >= 2) {
    const bh = findExact("Key Press");
    if (!bh) return { ok: false, reason: "Key Press ビヘイビアが見つかりません" };
    const usage = findKeycodeHidUsage(parts.slice(1).join(" "));
    if (usage === undefined) {
      return { ok: false, reason: `HID コード未対応のキーです (${parts.slice(1).join(" ")})` };
    }
    return { ok: true, binding: { behaviorId: bh.id, param1: usage, param2: 0 } };
  }

  if (head === "&lt" && parts.length >= 3) {
    const bh = findExact("Layer-Tap");
    if (!bh) return { ok: false, reason: "Layer-Tap ビヘイビアが見つかりません" };
    const layerId = resolveLayerId(parts[1]);
    const tapUsage = findKeycodeHidUsage(parts.slice(2).join(" "));
    if (layerId === undefined || tapUsage === undefined) {
      return { ok: false, reason: `Layer-Tap の引数を解決できません (${trimmed})` };
    }
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: tapUsage } };
  }

  if (head === "&mt" && parts.length >= 3) {
    const bh = findExact("Mod-Tap");
    if (!bh) return { ok: false, reason: "Mod-Tap ビヘイビアが見つかりません" };
    const modUsage = findKeycodeHidUsage(parts[1]);
    const tapUsage = findKeycodeHidUsage(parts.slice(2).join(" "));
    if (modUsage === undefined || tapUsage === undefined) {
      return { ok: false, reason: `Mod-Tap の引数を解決できません (${trimmed})` };
    }
    return { ok: true, binding: { behaviorId: bh.id, param1: modUsage, param2: tapUsage } };
  }

  if (head === "&mo" && parts.length >= 2) {
    const bh = findExact("Momentary Layer");
    if (!bh) return { ok: false, reason: "Momentary Layer ビヘイビアが見つかりません" };
    const layerId = resolveLayerId(parts[1]);
    if (layerId === undefined) return { ok: false, reason: `レイヤー番号が不正です (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: 0 } };
  }

  if (head === "&to" && parts.length >= 2) {
    const bh = findExact("To Layer");
    if (!bh) return { ok: false, reason: "現在のファームウェアに To Layer が含まれていません" };
    const layerId = resolveLayerId(parts[1]);
    if (layerId === undefined) return { ok: false, reason: `レイヤー番号が不正です (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: 0 } };
  }

  if (head === "&tog" && parts.length >= 2) {
    const bh = findExact("Toggle Layer");
    if (!bh) return { ok: false, reason: "現在のファームウェアに Toggle Layer が含まれていません" };
    const layerId = resolveLayerId(parts[1]);
    if (layerId === undefined) return { ok: false, reason: `レイヤー番号が不正です (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: 0 } };
  }

  if (head === "&sl" && parts.length >= 2) {
    const bh = findExact("Sticky Layer");
    if (!bh) return { ok: false, reason: "現在のファームウェアに Sticky Layer が含まれていません" };
    const layerId = resolveLayerId(parts[1]);
    if (layerId === undefined) return { ok: false, reason: `レイヤー番号が不正です (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: 0 } };
  }

  // m2r 独自 behavior は display-name を持たず、Studio にはノード名で届きます。
  if (head === "&os_kp" && parts.length === 3) {
    const bh = findExact(M2R_NODE_BY_LABEL.os_kp);
    if (!bh) return { ok: false, reason: "os_kp ビヘイビアが見つかりません" };
    const win = findKeycodeHidUsage(parts[1]);
    const mac = findKeycodeHidUsage(parts[2]);
    if (win === undefined || mac === undefined) {
      return { ok: false, reason: `os_kp の引数を解決できません (${trimmed})` };
    }
    return { ok: true, binding: { behaviorId: bh.id, param1: win, param2: mac } };
  }

  if (head === "&os_app_switch" && parts.length === 1) {
    const bh = findExact(M2R_NODE_BY_LABEL.os_app_switch);
    if (!bh) return { ok: false, reason: "os_app_switch ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (head === "&lt_desk_gesture" && parts.length >= 2) {
    const bh = findExact(M2R_NODE_BY_LABEL.lt_desk_gesture);
    if (!bh) return { ok: false, reason: "lt_desk_gesture ビヘイビアが見つかりません" };
    // ホールド側は &mo と同じレイヤー ID、タップ側 (os_app_switch) は引数なしなので 0 です。
    const layerId = resolveLayerId(parts[1]);
    const tapArg = parts[2] === undefined ? 0 : /^\d+$/.test(parts[2]) ? Number(parts[2]) : undefined;
    if (layerId === undefined || tapArg === undefined) {
      return { ok: false, reason: `lt_desk_gesture の引数を解決できません (${trimmed})` };
    }
    return { ok: true, binding: { behaviorId: bh.id, param1: layerId, param2: tapArg } };
  }

  if (head === "&m2r_rf" && parts.length === 2 && /^[0-6]$/.test(parts[1])) {
    const bh = findExact(M2R_NODE_BY_LABEL.m2r_rf);
    if (!bh) return { ok: false, reason: "2.4GHz ドングル対応のファームウェアが必要です（ビルド＆書込で反映されます）" };
    return { ok: true, binding: { behaviorId: bh.id, param1: Number(parts[1]), param2: 0 } };
  }

  if (head === "&trans") {
    const bh = findExact("Transparent");
    if (!bh) return { ok: false, reason: "Transparent ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (head === "&none") {
    const bh = findExact("None");
    if (!bh) return { ok: false, reason: "None ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (head === "&mkp" && parts.length >= 2) {
    const bh = findExact("Mouse Key Press");
    if (!bh) return { ok: false, reason: "Mouse Key Press ビヘイビアが見つかりません" };
    const mask = MKP_PARAM_MAP[parts[1]];
    if (mask === undefined) return { ok: false, reason: `未知のマウスボタンです (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: mask, param2: 0 } };
  }

  if (head === "&bt" && parts.length >= 2) {
    const bh = findExact("Bluetooth");
    if (!bh) return { ok: false, reason: "Bluetooth ビヘイビアが見つかりません" };
    const cmd = BT_CMD_MAP[parts[1]];
    if (cmd === undefined) return { ok: false, reason: `未知の BT コマンドです (${parts[1]})` };
    const arg = parts[2] !== undefined ? Number(parts[2]) || 0 : 0;
    return { ok: true, binding: { behaviorId: bh.id, param1: cmd, param2: arg } };
  }

  if (head === "&out" && parts.length >= 2) {
    const bh = findExact("Output Selection");
    if (!bh) return { ok: false, reason: "Output Selection ビヘイビアが見つかりません" };
    const cmd = OUT_CMD_MAP[parts[1]];
    if (cmd === undefined) return { ok: false, reason: `未知の出力コマンドです (${parts[1]})` };
    return { ok: true, binding: { behaviorId: bh.id, param1: cmd, param2: 0 } };
  }

  if (head === "&bootloader") {
    const bh = findExact("Bootloader");
    if (!bh) return { ok: false, reason: "Bootloader ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (head === "&sys_reset") {
    const bh = findExact("Reset");
    if (!bh) return { ok: false, reason: "Reset ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (head === "&studio_unlock") {
    const bh = findExact("Studio Unlock");
    if (!bh) return { ok: false, reason: "Studio Unlock ビヘイビアが見つかりません" };
    return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
  }

  if (parts.length === 1 && head.startsWith("&")) {
    const macroId = head.slice(1);
    const macro = macros.find((m) => m.id === macroId && !/^m2r_live[1-8]$/.test(m.id));
    const bh =
      (macro?.displayName ? findExact(macro.displayName) : undefined) ?? findExact(macroId);
    if (bh) {
      return { ok: true, binding: { behaviorId: bh.id, param1: 0, param2: 0 } };
    }
    return {
      ok: false,
      reason: `現在のファームウェアに ${trimmed} が含まれていません（ビルド＆書込で反映されます）`,
    };
  }

  return {
    ok: false,
    reason: `本体への直接反映に未対応のバインディングです (${trimmed})`,
  };
}

// HID Usage (page << 16 | usage、またはシフト付き記号) -> ZMK キーコード名の逆引きテーブル
const HID_TO_KEYCODE: Map<number, string> = (() => {
  const map = new Map<number, string>();
  for (const cat of KEY_CATEGORIES) {
    for (const item of cat.items) {
      if (item.hidUsage !== undefined && item.code.startsWith("&kp ")) {
        const keyName = item.code.slice(4);
        if (!map.has(item.hidUsage)) {
          map.set(item.hidUsage, keyName);
        }
      }
    }
  }
  for (const mod of MOD_PRESETS) {
    if (mod.hidUsage !== undefined && !map.has(mod.hidUsage)) {
      map.set(mod.hidUsage, mod.code);
    }
  }
  for (const [keyName, usage] of Object.entries(EXTRA_KEYCODE_HID)) {
    if (!map.has(usage)) {
      map.set(usage, keyName);
    }
  }
  return map;
})();

const MOD_BIT_TO_WRAPPER: [number, string][] = [
  [0x01, "LC"],
  [0x02, "LS"],
  [0x04, "LA"],
  [0x08, "LG"],
  [0x10, "RC"],
  [0x20, "RS"],
  [0x40, "RA"],
  [0x80, "RG"],
];

/** ZMK の 32-bit HID Usage 値 (修飾ビット含む) をキーコード文字列 (例: "A", "EXCL", "LC(LS(TAB))") へ逆変換する */
export function formatHidUsageKeycode(rawUsage: number): string | undefined {
  const unsigned = rawUsage >>> 0;
  // まずシフト付き記号 (EXCL 等) をそのまま優先一致で引く
  const direct = HID_TO_KEYCODE.get(unsigned);
  if (direct) return direct;

  const modBits = (unsigned >>> 24) & 0xff;
  const baseUsage = unsigned & 0x00ffffff;
  const baseName = HID_TO_KEYCODE.get(baseUsage);
  if (!baseName) return undefined;

  let expr = baseName;
  // 外側から適用される順で修飾ラッパーを組み立てる
  for (let i = MOD_BIT_TO_WRAPPER.length - 1; i >= 0; i--) {
    const [bit, wrapper] = MOD_BIT_TO_WRAPPER[i];
    if ((modBits & bit) !== 0) {
      expr = `${wrapper}(${expr})`;
    }
  }
  return expr;
}

const MKP_PARAM_TO_NAME: Record<number, string> = {
  1: "MB1",
  2: "MB2",
  4: "MB3",
  8: "MB4",
  16: "MB5",
};

const BT_CMD_TO_NAME: Record<number, string> = {
  0: "BT_CLR",
  1: "BT_NXT",
  2: "BT_PRV",
  3: "BT_SEL",
  4: "BT_CLR_ALL",
  5: "BT_DISC",
};

const OUT_CMD_TO_NAME: Record<number, string> = {
  0: "OUT_TOG",
  1: "OUT_USB",
  2: "OUT_BLE",
  3: "OUT_NONE",
};

/**
 * 既存の binding を、Studio の変換結果が書けないときの代わりに使えるか確かめます。
 * 過去の不具合で保存された behavior のノード名や display-name は DT ラベルではないので使いません。
 */
function usablePreviousBinding(prev: string | undefined, behaviors: StudioBehavior[]): string | undefined {
  const text = prev?.trim();
  if (!text || !/^&[A-Za-z0-9_]+(\s|$)/.test(text)) return undefined;
  const body = text.slice(1).toLowerCase();
  if (body.startsWith("behavior_")) return undefined;
  if (behaviors.some((b) => b.displayName.trim().toLowerCase() === body)) return undefined;
  return text;
}

/**
 * ZMK Studio RPC から取得した StudioBinding を ZMK バインディング文字列へ逆変換する。
 * exact が false のときは、本体の binding をキーマップの記述へ戻せず、prev か &trans で代用しています。
 */
export function describeStudioBinding(
  binding: StudioBinding,
  behaviors: StudioBehavior[],
  studioLayers: StudioLayer[],
  macros: KeymapMacro[] = [],
  prev?: string
): { code: string; exact: boolean } {
  // エンコーダー専用 behavior はキーに置けないので、既存の記述があっても &trans にします。
  const target = behaviors.find((b) => b.id === binding.behaviorId);
  if (target && M2R_SENSOR_ONLY_NODES.has(target.displayName.trim().toLowerCase())) {
    return { code: "&trans", exact: false };
  }
  const substitute = () => ({
    code: usablePreviousBinding(prev, behaviors) ?? "&trans",
    exact: false,
  });
  const code = formatStudioBindingCode(binding, behaviors, studioLayers, macros);
  return code === null ? substitute() : { code, exact: true };
}

/** 逆変換できないキーを、prev (本体から読む前の記述)・&trans で代用して文字列にする */
export function formatStudioBinding(
  binding: StudioBinding,
  behaviors: StudioBehavior[],
  studioLayers: StudioLayer[],
  macros: KeymapMacro[] = [],
  prev?: string
): string {
  return describeStudioBinding(binding, behaviors, studioLayers, macros, prev).code;
}

/** 本体の binding を、そのまま同じ内容でキーマップへ書き戻せるかを返す */
export function isStudioBindingExact(
  binding: StudioBinding,
  behaviors: StudioBehavior[],
  studioLayers: StudioLayer[],
  macros: KeymapMacro[] = []
): boolean {
  return describeStudioBinding(binding, behaviors, studioLayers, macros).exact;
}

/** 逆変換できないときは null を返す */
function formatStudioBindingCode(
  binding: StudioBinding,
  behaviors: StudioBehavior[],
  studioLayers: StudioLayer[],
  macros: KeymapMacro[]
): string | null {
  const bh = behaviors.find((b) => b.id === binding.behaviorId);
  if (!bh) return null;

  const name = bh.displayName.trim();
  const low = name.toLowerCase();

  const layerIndexFromId = (layerId: number): number => {
    const idx = studioLayers.findIndex((l) => l.id === layerId);
    return idx >= 0 ? idx : layerId;
  };

  if (low === "transparent") return "&trans";
  if (low === "none") return "&none";
  if (low === "bootloader") return "&bootloader";
  if (low === "reset") return "&sys_reset";
  if (low === "studio unlock") return "&studio_unlock";

  if (low === "key press") {
    const key = formatHidUsageKeycode(binding.param1);
    return key ? `&kp ${key}` : "&none";
  }

  if (low === "layer-tap") {
    const layerIdx = layerIndexFromId(binding.param1);
    const tap = formatHidUsageKeycode(binding.param2) ?? "SPACE";
    return `&lt ${layerIdx} ${tap}`;
  }

  if (low === "mod-tap") {
    const mod = formatHidUsageKeycode(binding.param1) ?? "LCTRL";
    const tap = formatHidUsageKeycode(binding.param2) ?? "A";
    return `&mt ${mod} ${tap}`;
  }

  if (low === "momentary layer") return `&mo ${layerIndexFromId(binding.param1)}`;
  if (low === "to layer") return `&to ${layerIndexFromId(binding.param1)}`;
  if (low === "toggle layer") return `&tog ${layerIndexFromId(binding.param1)}`;
  if (low === "sticky layer") return `&sl ${layerIndexFromId(binding.param1)}`;

  if (low === "mouse key press") {
    return `&mkp ${MKP_PARAM_TO_NAME[binding.param1] ?? "MB1"}`;
  }

  if (low === "bluetooth") {
    const cmd = BT_CMD_TO_NAME[binding.param1];
    if (cmd === "BT_SEL" || cmd === "BT_DISC") {
      return `&bt ${cmd} ${binding.param2}`;
    }
    return cmd ? `&bt ${cmd}` : "&bt BT_CLR";
  }

  if (low === "output selection") {
    return `&out ${OUT_CMD_TO_NAME[binding.param1] ?? "OUT_TOG"}`;
  }

  // Dynamic slots have stable DT names independent of user-editable labels.
  if (/^m2r_live[1-8]$/.test(low)) return `&${low}`;
  // マクロ名一致を探索
  const matchedMacro = macros.find(
    (m) => m.displayName.trim().toLowerCase() === low || m.id.toLowerCase() === low
  );
  if (matchedMacro) {
    return `&${matchedMacro.id}`;
  }

  // キーマップに書けるのはラベルだけです。ノード名・display-name をそのまま書くと DT のビルドが失敗します。
  const spec = M2R_BEHAVIOR_BY_NODE[low] ?? STANDARD_BEHAVIOR_BY_DISPLAY_NAME[low];
  if (spec) {
    const params = [binding.param1, binding.param2];
    const args: string[] = [];
    for (let i = 0; i < spec.args.length; i++) {
      const kind = spec.args[i];
      if (kind === "hid") {
        const key = formatHidUsageKeycode(params[i]);
        if (!key) return null;
        args.push(key);
      } else if (kind === "layer") {
        args.push(String(layerIndexFromId(params[i])));
      } else {
        args.push(String(params[i]));
      }
    }
    return [`&${spec.label}`, ...args].join(" ");
  }

  // エンコーダー専用 behavior はキーに置けず、そのほかの未知の behavior は引数の意味が分かりません。
  return null;
}

// 編集中の参照番号を固定 ID 経由で新しい表示順に変換します。
export function remapLayerBinding(code: string, before: KeymapLayer[], after: KeymapLayer[]) {
  return code.replace(/^(\s*&(?:mo|lt|tog|tg|to|sl|lt_desk_gesture)\s+)(\d+)\b/, (_, prefix, index) => {
    const id = before[Number(index)]?.studioId;
    const target = after.findIndex(l => l.studioId === id);
    if (id === undefined || target < 0) throw new Error("参照中のレイヤーは削除できません");
    return prefix + target;
  });
}

/** 本体が空名のときに補った表示名は、ユーザーが編集するまで送信しない。 */
export function studioLayerRenames(layers: KeymapLayer[], studio: StudioLayer[]) {
  return layers.flatMap((layer, i) => {
    if (layer.nameBeforeEdit === undefined) return [];
    const name = layer.displayName.trim();
    if (name === layer.nameBeforeEdit.trim() || name === studio[i].name.trim()) return [];
    if (!name || new TextEncoder().encode(name).length >= 20) {
      throw new Error("レイヤー名は UTF-8 で1〜19バイトにしてください");
    }
    return [{ rename: { id: studio[i].id, name } }];
  });
}

/** ZMK Studio スナップショットから画面表示用の KeymapLayer[] を構築する */
export function studioSnapshotToKeymapLayers(
  snapshot: StudioSnapshot,
  existingLayers: KeymapLayer[] = [],
  macros: KeymapMacro[] = []
): KeymapLayer[] {
  return snapshot.layers.map((stLayer, idx) => {
    const prev = existingLayers.find((l, i) => (l.studioId ?? i) === stLayer.id);
    const bindings = Array.from({ length: 43 }, (_, ki) => {
      const b = stLayer.bindings[ki];
      if (!b) return prev?.bindings[ki] ?? "&trans";
      return formatStudioBinding(b, snapshot.behaviors, snapshot.layers, macros, prev?.bindings[ki]);
    });
    return {
      studioId: stLayer.id,
      id: prev?.id ?? `layer_${stLayer.id}`,
      displayName: stLayer.name?.trim() || prev?.nameBeforeEdit || prev?.displayName || `Layer ${idx}`,
      bindings,
      sensorBindings: prev?.sensorBindings ?? "&scroll_up_down",
    };
  });
}

// 半角英数字・記号 ↔ ZMK &kp バインディングの相互変換テーブル（US 配列準拠）
const CHAR_TO_ZMK_BINDING: Record<string, string> = (() => {
  const map: Record<string, string> = {
    " ": "&kp SPACE",
    "\t": "&kp TAB",
    "\n": "&kp RET",
    "0": "&kp N0",
    "1": "&kp N1",
    "2": "&kp N2",
    "3": "&kp N3",
    "4": "&kp N4",
    "5": "&kp N5",
    "6": "&kp N6",
    "7": "&kp N7",
    "8": "&kp N8",
    "9": "&kp N9",
    "-": "&kp MINUS",
    "=": "&kp EQUAL",
    "[": "&kp LBKT",
    "]": "&kp RBKT",
    "\\": "&kp BSLH",
    ";": "&kp SEMI",
    "'": "&kp SQT",
    "`": "&kp GRAVE",
    ",": "&kp COMMA",
    ".": "&kp DOT",
    "/": "&kp FSLH",
    "!": "&kp EXCL",
    "@": "&kp AT",
    "#": "&kp HASH",
    $: "&kp DLLR",
    "%": "&kp PRCNT",
    "^": "&kp CARET",
    "&": "&kp AMPS",
    "*": "&kp ASTRK",
    "(": "&kp LPAR",
    ")": "&kp RPAR",
    _: "&kp UNDER",
    "+": "&kp PLUS",
    "{": "&kp LBRC",
    "}": "&kp RBRC",
    "|": "&kp PIPE",
    ":": "&kp COLON",
    '"': "&kp DQT",
    "~": "&kp TILDE",
    "<": "&kp LT",
    ">": "&kp GT",
    "?": "&kp QMARK",
  };
  for (let i = 0; i < 26; i++) {
    const upper = String.fromCharCode(65 + i);
    const lower = String.fromCharCode(97 + i);
    map[lower] = `&kp ${upper}`;
    map[upper] = `&kp LS(${upper})`;
  }
  return map;
})();

const ZMK_BINDING_TO_CHAR: Record<string, string> = Object.fromEntries(
  Object.entries(CHAR_TO_ZMK_BINDING).map(([ch, code]) => [code, ch])
);

export function textToMacroBindings(
  text: string,
  opts: { prependEisu: boolean; appendEnter: boolean }
): { bindings: string[]; unsupportedChars: string[] } {
  const bindings: string[] = [];
  const unsupported: string[] = [];
  if (opts.prependEisu) {
    bindings.push("&kp LANG2");
  }
  const normalized = text.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  for (const ch of normalized) {
    const code = CHAR_TO_ZMK_BINDING[ch];
    if (code) {
      bindings.push(code);
    } else if (!unsupported.includes(ch)) {
      unsupported.push(ch);
    }
  }
  if (opts.appendEnter) {
    bindings.push("&kp RET");
  }
  return { bindings, unsupportedChars: unsupported };
}

/** マクロのバインディング列が「文字列入力」として綺麗に復号できる場合のみ返す */
export function tryDecodeMacroText(
  bindings: string[]
): { text: string; prependEisu: boolean; appendEnter: boolean } | null {
  if (bindings.length === 0) {
    return { text: "", prependEisu: true, appendEnter: false };
  }
  let start = 0;
  let end = bindings.length;
  let prependEisu = false;
  let appendEnter = false;

  if (bindings[0]?.trim() === "&kp LANG2") {
    prependEisu = true;
    start = 1;
  }
  if (end > start && bindings[end - 1]?.trim() === "&kp RET") {
    appendEnter = true;
    end -= 1;
  }

  let text = "";
  for (let i = start; i < end; i++) {
    const ch = ZMK_BINDING_TO_CHAR[bindings[i].trim()];
    if (ch === undefined) return null;
    text += ch;
  }
  return { text, prependEisu, appendEnter };
}

export const MACRO_STEP_PRESETS: { code: string; label: string }[] = [
  { code: "&kp LC(C)", label: "Ctrl+C" },
  { code: "&kp LC(V)", label: "Ctrl+V" },
  { code: "&kp LC(X)", label: "Ctrl+X" },
  { code: "&kp LC(A)", label: "Ctrl+A" },
  { code: "&kp LC(Z)", label: "Ctrl+Z" },
  { code: "&kp LC(S)", label: "Ctrl+S" },
  { code: "&kp LA(TAB)", label: "Alt+Tab" },
  { code: "&kp LG(V)", label: "Win+V" },
  { code: "&kp TAB", label: "Tab" },
  { code: "&kp RET", label: "Enter" },
  { code: "&kp ESC", label: "Esc" },
  { code: "&kp BSPC", label: "BS" },
  { code: "&kp LANG2", label: "英数" },
  { code: "&kp LANG1", label: "かな" },
];

export const ENCODER_PRESETS: { code: string; label: string }[] = [
  { code: "&scroll_up_down", label: "通常スクロール" },
  { code: "&scroll_up_down_fast", label: "高速スクロール" },
  { code: "&win_switcher", label: "ウィンドウスイッチャー (Alt+Tab)" },
  { code: "&m2r_enc_kp LC(TAB) LC(LS(TAB))", label: "タブ切替 (Ctrl+Tab)" },
  { code: "&m2r_enc_kp LG(LC(RIGHT)) LG(LC(LEFT))", label: "仮想デスクトップ切替" },
  { code: "&m2r_enc_kp C_VOL_UP C_VOL_DN", label: "音量 上下" },
  { code: "&m2r_enc_kp UP DOWN", label: "矢印 ↑/↓" },
  { code: "&m2r_enc_kp LEFT RIGHT", label: "矢印 ←/→" },
  { code: "&m2r_enc_kp PG_UP PG_DN", label: "ページ送り" },
  { code: "&m2r_enc_kp LC(PLUS) LC(MINUS)", label: "ズーム ±" },
  { code: "&m2r_enc_kp LC(Y) LC(Z)", label: "やり直し / 元に戻す" },
  { code: "&enc_none", label: "無効 (回転しない)" },
];

export interface EncoderModeDef {
  id: number;
  label: string;
  shortLabel: string;
  desc: string;
  cwLabel: string;
  ccwLabel: string;
  /** 既定 (非反転) の ZMK sensor-bindings 式 */
  normalCode: string;
  /** 反転時の ZMK sensor-bindings 式 */
  invertedCode: string;
  /** m2r_enc_kp / inc_dec_kp の既定キーペア (CW, CCW) */
  keyPair?: [string, string];
}

export const ENCODER_MODE_DEFS: EncoderModeDef[] = [
  {
    id: 1,
    label: "通常スクロール",
    shortLabel: "通常スクロール",
    desc: "マウスホイール上下スクロール（通常速度）",
    cwLabel: "上スクロール",
    ccwLabel: "下スクロール",
    normalCode: "&scroll_up_down",
    invertedCode: "&scroll_up_down_rev",
  },
  {
    id: 2,
    label: "高速スクロール",
    shortLabel: "高速スクロール",
    desc: "長いページやログを一気に送る高速スクロール",
    cwLabel: "高速 上スクロール",
    ccwLabel: "高速 下スクロール",
    normalCode: "&scroll_up_down_fast",
    invertedCode: "&scroll_up_down_fast_rev",
  },
  {
    id: 3,
    label: "ウィンドウスイッチャー (Alt/Cmd+Tab)",
    shortLabel: "ウィンドウスイッチャー",
    desc: "レイヤーキーを押したまま回してウィンドウを選び、キーを離すと確定します",
    cwLabel: "次のウィンドウ (Tab)",
    ccwLabel: "前のウィンドウ (⇧Tab)",
    normalCode: "&win_switcher",
    invertedCode: "&win_switcher_rev",
  },
  {
    id: 4,
    label: "タブ切替 (Ctrl+Tab)",
    shortLabel: "タブ切替",
    desc: "ブラウザやエディタのタブを回転で前後移動（Win / Mac 共通）",
    cwLabel: "次のタブ (Ctrl+Tab)",
    ccwLabel: "前のタブ (Ctrl+⇧Tab)",
    normalCode: "&m2r_enc_kp LC(TAB) LC(LS(TAB))",
    invertedCode: "&m2r_enc_kp LC(LS(TAB)) LC(TAB)",
    keyPair: ["LC(TAB)", "LC(LS(TAB))"],
  },
  {
    id: 5,
    label: "仮想デスクトップ / スペース切替",
    shortLabel: "仮想デスクトップ",
    desc: "Win=Win+Ctrl+←/→、Mac=Ctrl+←/→ でデスクトップを左右へ切り替え",
    cwLabel: "右デスクトップ",
    ccwLabel: "左デスクトップ",
    normalCode: "&m2r_enc_kp LG(LC(RIGHT)) LG(LC(LEFT))",
    invertedCode: "&m2r_enc_kp LG(LC(LEFT)) LG(LC(RIGHT))",
    keyPair: ["LG(LC(RIGHT))", "LG(LC(LEFT))"],
  },
  {
    id: 6,
    label: "音量 上下",
    shortLabel: "音量",
    desc: "システム音量をノッチ単位で上げ下げ",
    cwLabel: "音量 +",
    ccwLabel: "音量 -",
    normalCode: "&m2r_enc_kp C_VOL_UP C_VOL_DN",
    invertedCode: "&m2r_enc_kp C_VOL_DN C_VOL_UP",
    keyPair: ["C_VOL_UP", "C_VOL_DN"],
  },
  {
    id: 7,
    label: "矢印 ↑/↓",
    shortLabel: "矢印 ↑/↓",
    desc: "カーソルやリスト選択を上下に移動",
    cwLabel: "↑",
    ccwLabel: "↓",
    normalCode: "&m2r_enc_kp UP DOWN",
    invertedCode: "&m2r_enc_kp DOWN UP",
    keyPair: ["UP", "DOWN"],
  },
  {
    id: 8,
    label: "矢印 ←/→",
    shortLabel: "矢印 ←/→",
    desc: "カーソルやタイムラインを左右に移動",
    cwLabel: "←",
    ccwLabel: "→",
    normalCode: "&m2r_enc_kp LEFT RIGHT",
    invertedCode: "&m2r_enc_kp RIGHT LEFT",
    keyPair: ["LEFT", "RIGHT"],
  },
  {
    id: 9,
    label: "ページ送り",
    shortLabel: "ページ送り",
    desc: "PageUp / PageDown でページ単位スクロール",
    cwLabel: "PgUp",
    ccwLabel: "PgDn",
    normalCode: "&m2r_enc_kp PG_UP PG_DN",
    invertedCode: "&m2r_enc_kp PG_DN PG_UP",
    keyPair: ["PG_UP", "PG_DN"],
  },
  {
    id: 10,
    label: "ズーム ±",
    shortLabel: "ズーム",
    desc: "ブラウザや画像・エディタを拡大/縮小（Win=Ctrl+± / Mac=Cmd+±）",
    cwLabel: "拡大 (Ctrl/Cmd++)",
    ccwLabel: "縮小 (Ctrl/Cmd+-)",
    normalCode: "&m2r_enc_kp LC(PLUS) LC(MINUS)",
    invertedCode: "&m2r_enc_kp LC(MINUS) LC(PLUS)",
    keyPair: ["LC(PLUS)", "LC(MINUS)"],
  },
  {
    id: 11,
    label: "やり直し / 元に戻す",
    shortLabel: "Undo / Redo",
    desc: "回転で履歴を戻る / 進む（Win=Ctrl+Z/Y、Mac=Cmd+Z/Cmd+⇧Z）",
    cwLabel: "やり直し (Ctrl+Y / Cmd+⇧Z)",
    ccwLabel: "元に戻す (Ctrl/Cmd+Z)",
    normalCode: "&m2r_enc_kp LC(Y) LC(Z)",
    invertedCode: "&m2r_enc_kp LC(Z) LC(Y)",
    keyPair: ["LC(Y)", "LC(Z)"],
  },
  {
    id: 12,
    label: "無効 (回転しない)",
    shortLabel: "無効",
    desc: "このレイヤーではエンコーダー回転を無効化",
    cwLabel: "なし",
    ccwLabel: "なし",
    normalCode: "&enc_none",
    invertedCode: "&enc_none",
  },
  {
    id: 13,
    label: "カスタムキー (上 / 下)",
    shortLabel: "カスタム",
    desc: "上回し・下回しに任意のキーまたはショートカットを割り当て",
    cwLabel: "上回しキー",
    ccwLabel: "下回しキー",
    normalCode: "&m2r_enc_kp UP DOWN",
    invertedCode: "&m2r_enc_kp DOWN UP",
  },
];

export const ENCODER_CUSTOM_KEY_PRESETS: { key: string; label: string }[] = [
  { key: "TAB", label: "Tab" },
  { key: "LS(TAB)", label: "Shift+Tab" },
  { key: "LC(TAB)", label: "Ctrl+Tab" },
  { key: "LC(LS(TAB))", label: "Ctrl+Shift+Tab" },
  { key: "LA(LEFT)", label: "戻る (Alt+←)" },
  { key: "LA(RIGHT)", label: "進む (Alt+→)" },
  { key: "C_VOL_UP", label: "音量+" },
  { key: "C_VOL_DN", label: "音量-" },
  { key: "C_BRI_UP", label: "輝度+" },
  { key: "C_BRI_DN", label: "輝度-" },
  { key: "UP", label: "↑" },
  { key: "DOWN", label: "↓" },
  { key: "LEFT", label: "←" },
  { key: "RIGHT", label: "→" },
  { key: "PG_UP", label: "PgUp" },
  { key: "PG_DN", label: "PgDn" },
  { key: "LC(Z)", label: "Ctrl+Z" },
  { key: "LC(Y)", label: "Ctrl+Y" },
  { key: "LC(PLUS)", label: "Ctrl++" },
  { key: "LC(MINUS)", label: "Ctrl+-" },
  { key: "LG(LC(RIGHT))", label: "右デスクトップ" },
  { key: "LG(LC(LEFT))", label: "左デスクトップ" },
  { key: "C_NEXT", label: "次の曲" },
  { key: "C_PREV", label: "前の曲" },
];

export interface ParsedSensorBinding {
  mode: number;
  invert: boolean;
  cwKey: string;
  ccwKey: string;
  liveSupported: boolean;
}

/** ZMK sensor-bindings 文字列をモード ID・反転フラグ・カスタム CW/CCW キーへ分解する */
export function parseSensorBinding(raw: string): ParsedSensorBinding {
  const trimmed = raw.trim();
  const parts = trimmed.split(/\s+/);
  const head = parts[0] ?? "";

  if (head === "&scroll_up_down") {
    return { mode: 1, invert: false, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&scroll_up_down_rev") {
    return { mode: 1, invert: true, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&scroll_up_down_fast") {
    return { mode: 2, invert: false, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&scroll_up_down_fast_rev") {
    return { mode: 2, invert: true, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&win_switcher") {
    return { mode: 3, invert: false, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&win_switcher_rev") {
    return { mode: 3, invert: true, cwKey: "", ccwKey: "", liveSupported: true };
  }
  if (head === "&enc_none" || head === "&none") {
    return { mode: 12, invert: false, cwKey: "", ccwKey: "", liveSupported: true };
  }

  if ((head === "&m2r_enc_kp" || head === "&inc_dec_kp") && parts.length >= 3) {
    const cw = parts[1];
    const ccw = parts[2];
    for (const def of ENCODER_MODE_DEFS) {
      if (!def.keyPair) continue;
      if (def.keyPair[0] === cw && def.keyPair[1] === ccw) {
        return { mode: def.id, invert: false, cwKey: cw, ccwKey: ccw, liveSupported: true };
      }
      if (def.keyPair[0] === ccw && def.keyPair[1] === cw) {
        return { mode: def.id, invert: true, cwKey: cw, ccwKey: ccw, liveSupported: true };
      }
    }
    const cwUsage = findKeycodeHidUsage(cw);
    const ccwUsage = findKeycodeHidUsage(ccw);
    return {
      mode: 13,
      invert: false,
      cwKey: cw,
      ccwKey: ccw,
      liveSupported: cwUsage !== undefined && ccwUsage !== undefined,
    };
  }

  return { mode: 13, invert: false, cwKey: "", ccwKey: "", liveSupported: false };
}

/** モード ID・反転・カスタムキーから ZMK sensor-bindings 式を組み立てる */
export function buildSensorBinding(
  mode: number,
  invert: boolean,
  cwKey = "UP",
  ccwKey = "DOWN"
): string {
  if (mode === 13) {
    const cw = cwKey.trim() || "UP";
    const ccw = ccwKey.trim() || "DOWN";
    return invert ? `&m2r_enc_kp ${ccw} ${cw}` : `&m2r_enc_kp ${cw} ${ccw}`;
  }
  const def = ENCODER_MODE_DEFS.find((d) => d.id === mode);
  if (!def) return "&scroll_up_down";
  return invert ? def.invertedCode : def.normalCode;
}

/** ZMK sensor-bindings 式を BLE ライブ送信用パラメータへ変換する */
export function sensorBindingToLivePayload(raw: string): {
  mode: number;
  invert: boolean;
  cwKeycode: number;
  ccwKeycode: number;
} | null {
  const parsed = parseSensorBinding(raw);
  if (!parsed.liveSupported) return null;
  if (parsed.mode === 13) {
    const cw = findKeycodeHidUsage(parsed.cwKey);
    const ccw = findKeycodeHidUsage(parsed.ccwKey);
    if (cw === undefined || ccw === undefined) return null;
    return { mode: 13, invert: parsed.invert, cwKeycode: cw, ccwKeycode: ccw };
  }
  return { mode: parsed.mode, invert: parsed.invert, cwKeycode: 0, ccwKeycode: 0 };
}

/** BLE ライブ設定の 1 レイヤー分を UI 用の sensorBindings 文字列へ変換する */
export function liveLayerToSensorBinding(
  live: { mode: number; invert: boolean; cwKeycode: number; ccwKeycode: number },
  fallbackKeymapBinding: string
): string {
  if (live.mode === 0) {
    return fallbackKeymapBinding;
  }
  if (live.mode === 13) {
    const cw = formatHidUsageKeycode(live.cwKeycode) ?? "UP";
    const ccw = formatHidUsageKeycode(live.ccwKeycode) ?? "DOWN";
    return buildSensorBinding(13, live.invert, cw, ccw);
  }
  return buildSensorBinding(live.mode, live.invert);
}

/** エンコーダー設定の表示用ラベルと CW / CCW 動作要約を返す（activeOs に応じてショートカット表記を切替） */
export function describeSensorBinding(
  raw: string,
  activeOs: "windows" | "macos" = "windows"
): {
  mode: number;
  label: string;
  shortLabel: string;
  cwLabel: string;
  ccwLabel: string;
  invert: boolean;
} {
  const parsed = parseSensorBinding(raw);
  const def = ENCODER_MODE_DEFS.find((d) => d.id === parsed.mode);

  if (parsed.mode === 13) {
    const cwLbl = parsed.cwKey ? labelForKeycode(parsed.cwKey, activeOs) : raw.trim() || "—";
    const ccwLbl = parsed.ccwKey ? labelForKeycode(parsed.ccwKey, activeOs) : "—";
    return {
      mode: 13,
      label: parsed.cwKey && parsed.ccwKey ? `${cwLbl} / ${ccwLbl}` : raw.trim() || "カスタム",
      shortLabel: parsed.cwKey && parsed.ccwKey ? `${cwLbl} / ${ccwLbl}` : "カスタム",
      cwLabel: cwLbl,
      ccwLabel: ccwLbl,
      invert: parsed.invert,
    };
  }

  if (!def) {
    return {
      mode: 0,
      label: raw.trim() || "未設定",
      shortLabel: raw.trim() || "未設定",
      cwLabel: "—",
      ccwLabel: "—",
      invert: false,
    };
  }

  let baseCw = def.cwLabel;
  let baseCcw = def.ccwLabel;
  if (def.id === 5) {
    baseCw = activeOs === "macos" ? "右スペース (Ctrl+→)" : "右デスクトップ (Win+Ctrl+→)";
    baseCcw = activeOs === "macos" ? "左スペース (Ctrl+←)" : "左デスクトップ (Win+Ctrl+←)";
  } else if (def.id === 10) {
    baseCw = activeOs === "macos" ? "拡大 (Cmd++)" : "拡大 (Ctrl++)";
    baseCcw = activeOs === "macos" ? "縮小 (Cmd+-)" : "縮小 (Ctrl+-)";
  } else if (def.id === 11) {
    baseCw = activeOs === "macos" ? "やり直し (Cmd+⇧Z)" : "やり直し (Ctrl+Y)";
    baseCcw = activeOs === "macos" ? "元に戻す (Cmd+Z)" : "元に戻す (Ctrl+Z)";
  }

  const cwLabel = parsed.invert ? baseCcw : baseCw;
  const ccwLabel = parsed.invert ? baseCw : baseCcw;
  const suffix = parsed.invert ? " (反転)" : "";
  return {
    mode: def.id,
    label: `${def.label}${suffix}`,
    shortLabel: `${def.shortLabel}${suffix}`,
    cwLabel,
    ccwLabel,
    invert: parsed.invert,
  };
}

export const LED_COLORS = [
  { id: 0, name: "消灯", hex: "#94A3B8", glow: "transparent" },
  { id: 1, name: "赤", hex: "#EF4444", glow: "rgba(239, 68, 68, 0.55)" },
  { id: 2, name: "緑", hex: "#22C55E", glow: "rgba(34, 197, 94, 0.55)" },
  { id: 3, name: "黄", hex: "#EAB308", glow: "rgba(234, 179, 8, 0.55)" },
  { id: 4, name: "青", hex: "#3B82F6", glow: "rgba(59, 130, 246, 0.55)" },
  { id: 5, name: "マゼンタ", hex: "#D946EF", glow: "rgba(217, 70, 239, 0.55)" },
  { id: 6, name: "シアン", hex: "#06B6D4", glow: "rgba(6, 182, 212, 0.55)" },
  { id: 7, name: "白", hex: "#F8FAFC", glow: "rgba(248, 250, 252, 0.7)" },
];
