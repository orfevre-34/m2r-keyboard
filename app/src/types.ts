export type ThemeMode = "light" | "system" | "dark";
export type WidgetStyle = "pill" | "compact" | "bars";
export type WidgetTheme = "auto" | "light" | "dark";

export interface AppSettings {
  theme: ThemeMode;
  widgetEnabled: boolean;
  widgetStyle: WidgetStyle;
  widgetTheme: WidgetTheme;
  widgetOffsetX: number;
  widgetScale: number;
  deviceNameFilter: string;
  pollIntervalSec: number;
  zmkConfigPath: string;
  closeToTray: boolean;
  autoStart: boolean;
  startHidden: boolean;
  btProfileLabels: Record<string, string>;
  autoSyncHostOs: boolean;
}

export interface BatteryChannel {
  index: number;
  label: string;
  percent: number;
  serviceHandle: number;
}

export interface BatteryHistoryPoint {
  timestampSec: number;
  left: number | null;
  right: number | null;
}

export interface BtProfileSlot {
  index: number;
  paired: boolean;
  connected: boolean;
  active: boolean;
  addrType: number;
  address: string;
}

export interface TransportBtState {
  available: boolean;
  selectedTransport: "usb" | "ble" | "none" | "unknown" | string;
  preferredTransport: "usb" | "ble" | "none" | "unknown" | string;
  activeProfile: number;
  profiles: BtProfileSlot[];
}

export interface EncoderLiveLayerState {
  layer: number;
  mode: number;
  invert: boolean;
  cwKeycode: number;
  ccwKeycode: number;
}

/** 本体のトラックボール感度 (BLE ライブ変更)。未対応のファームウェアでは null */
export interface TrackballLiveState {
  sensorCpi: number;
  cpiX: number;
  cpiY: number;
  scrollMul: number;
  scrollDiv: number;
  /** 本体に保存していない変更がある */
  dirty: boolean;
  /** ファームウェアの既定値ではなくライブ設定の値を使っている */
  overridden: boolean;
  /** 精密モードと動き出しの速さ。対応していないファームウェアでは null */
  precision?: TrackballPrecision | null;
}

/** 精密モード (指定レイヤーが有効な間だけカーソルを遅くする) と動き出しの速さ */
export interface TrackballPrecision {
  /** 精密モード中の倍率 (パーセント、10〜100) */
  percent: number;
  /** 精密モードにするレイヤー id のビットマスク (bit n = レイヤー id n。0 なら無効) */
  layerMask: number;
  /** 待機中のセンサー確認間隔の上限の符号 (0=500 ms, 1=100, 2=40, 3=20) */
  idleCode: number;
}

export interface Diagnostics {
  persistent: boolean;
  active: boolean;
  sent: number;
  missed: number;
  reconnects: number;
  presses: number[];
  held: boolean[];
}

export interface EncoderLiveState {
  doubleClick: [boolean, string] | null;
  diagnostics?: Diagnostics | null;
  trackball?: TrackballLiveState | null;
  automouse: [number, boolean] | null;
  holdTiming: { modMs: number; layerMs: number; preferHold: boolean; dirty: boolean } | null;
  available: boolean;
  dirty: boolean;
  scrollNormal: number;
  scrollFast: number;
  layers: EncoderLiveLayerState[];
}

export type HostOsSlotValue = "auto" | "windows" | "macos";
export type HostOsActive = "windows" | "macos";

export interface HostOsState {
  available: boolean;
  activeOs: HostOsActive | string;
  macInvertScroll: boolean;
  usbOs: HostOsSlotValue | string;
  btOs: (HostOsSlotValue | string)[];
  /** ドングル用の設定と判定結果。未対応のファームウェアでは null */
  dongle?: DongleHostOs | null;
}

/** ドングルを挿した PC の OS。notified / guess / last の "auto" は「なし」 */
export interface DongleHostOs {
  active: boolean;
  manual: HostOsSlotValue | string;
  notified: HostOsSlotValue | string;
  guess: HostOsSlotValue | string;
  last: HostOsSlotValue | string;
  /** ドングルの登録。1 台しか登録できない v0.19 以前のファームウェアでは null */
  slots?: DongleRegistry | null;
}

/** 本体が覚えているドングル。配列の添字 0〜4 が、表示の 1〜5 番 */
export interface DongleRegistry {
  active: boolean;
  registered: boolean[];
  current: number;
  ids: number[];
}

/** この PC に挿してあるドングル */
export interface DongleDevice {
  id: string;
  name: string;
  left: boolean;
  right: boolean;
  paired: boolean;
  pairing: boolean;
  manageable: boolean;
  keyId: number | null;
}

/** 2.4GHz USB ドングルの状態 */
export interface DongleState {
  left: boolean;
  right: boolean;
  paired: boolean;
  leftBattery: number | null;
  rightBattery: number | null;
}

/** いま入力に使っている経路。空文字は未接続 */
export type LinkMode = "dongle" | "ble" | "usb" | "";

export interface KeyboardStatus {
  linkMode: LinkMode;
  dongle: DongleState | null;
  found: boolean;
  connected: boolean;
  deviceName: string;
  deviceId: string;
  bluetoothAddress: string;
  rightBattery: number | null;
  leftBattery: number | null;
  channels: BatteryChannel[];
  studioAvailable: boolean;
  layerNotifyAvailable: boolean;
  gameMode: boolean;
  alternateLayout: boolean;
  encoderLiveAvailable: boolean;
  transportBt: TransportBtState;
  hostOs: HostOsState;
  /** BLE が切断された回数。macOS の BLE 接続以外では 0 */
  linkSeq: number;
  updatedAt: number;
  lastError: string | null;
}

export interface BleDeviceInfo {
  id: string;
  name: string;
  connected: boolean;
}

export interface StudioBehavior {
  id: number;
  displayName: string;
}

export interface StudioBinding {
  behaviorId: number;
  param1: number;
  param2: number;
}

export interface StudioLayer {
  id: number;
  name: string;
  bindings: StudioBinding[];
}

export interface StudioSnapshot {
  connected: boolean;
  unlocked: boolean;
  deviceName: string;
  availableLayers: number;
  behaviors: StudioBehavior[];
  layers: StudioLayer[];
}

export interface KeymapMacro {
  id: string;
  displayName: string;
  waitMs: number;
  tapMs: number;
  bindings: string[];
}

export type LayerEdit = { move: { from: number; to: number } } | "add" | { remove: number };

export interface KeymapLayer {
  studioId?: number;
  /** Studio の名前欄を手動編集したときだけ、編集前の表示名を保持する。 */
  nameBeforeEdit?: string;
  id: string;
  displayName: string;
  bindings: string[];
  sensorBindings: string;
}

export interface TrackballGestureConfig {
  id: string;
  processorId: string;
  layers: number[];
  strokeSize: number;
  cooldownMs: number;
  up: string;
  down: string;
  left: string;
  right: string;
}

export interface EncoderConfig {
  scrollNormal: number;
  scrollFast: number;
}

export interface TrackballConfig {
  cpi: number;
  cpiX: number;
  cpiY: number;
  swapXy: boolean;
  invertX: boolean;
  invertY: boolean;
  automouseEnabled: boolean;
  automouseLayer: number;
  automouseTimeoutMs: number;
  scrollLayers: number[];
  scrollScaleMul: number;
  scrollScaleDiv: number;
  scrollInvertX: boolean;
  scrollInvertY: boolean;
  gestures: TrackballGestureConfig[];
}

export interface LedConfig {
  enabled: boolean;
  levelHigh: number;
  levelLow: number;
  levelCritical: number;
  colorHigh: number;
  colorMedium: number;
  colorLow: number;
  blinkMs: number;
  connBlinkMs: number;
}

export interface ZmkConfigBundle {
  configRoot: string;
  layers: KeymapLayer[];
  macros: KeymapMacro[];
  trackball: TrackballConfig;
  encoder: EncoderConfig;
  led: LedConfig;
  sleepEnabled: boolean;
  studioEnabled: boolean;
}

export interface Uf2DriveInfo {
  driveRoot: string;
  model: string;
  boardId: string;
}

export interface Uf2Artifact {
  name: string;
  sizeBytes: number;
  modifiedSec: number;
}

/** 無線更新の進み具合 (ota.rs の Progress) */
export interface FirmwareProgress {
  method: "rf" | "ota";
  side: "left" | "right";
  phase: string;
  done: number;
  total: number;
  bytesPerSec: number | null;
  etaSec: number | null;
  cancellable: boolean;
  retry: boolean;
  message: string;
}

export interface BuildLogEvent {
  line: string;
  isError: boolean;
  finished: boolean;
  success: boolean | null;
}

export interface AppUpdateInfo {
  latestVersion: string | null;
  hasUpdate: boolean;
  releaseUrl: string | null;
  releaseNotes: string;
  statusMessage: string;
}

export interface OsdProfileDot {
  index: number;
  paired: boolean;
  connected: boolean;
  active: boolean;
}

export interface OsdNotice {
  seq: number;
  kind: "usb" | "ble" | "bt-profile" | "dongle" | string;
  title: string;
  subtitle: string;
  osLabel: string | null;
  stateKind: "usb" | "connected" | "paired" | "open" | string;
  stateLabel: string;
  selectedTransport: string;
  activeProfile: number;
  profiles: OsdProfileDot[];
  theme: ThemeMode | string;
  durationMs: number;
}
