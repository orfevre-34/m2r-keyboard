import { useLayouts } from "./views/DoubleClick";
import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Bluetooth,
  Download,
  Layers,
  RotateCcw,
  Usb,
} from "lucide-react";
import type {
  AppSettings,
  AppUpdateInfo,
  BatteryHistoryPoint,
  BleDeviceInfo,
  BuildLogEvent,
  EncoderLiveState,
  TrackballPrecision,
  HostOsSlotValue,
  KeyboardStatus,
  StudioSnapshot,
  StudioLayer,
  LayerEdit,
  ThemeMode,
  Uf2Artifact,
  Uf2DriveInfo,
  ZmkConfigBundle,
} from "./types";
import { KeymapView } from "./views/KeymapView";
import { useKeyboardLibrary } from "./useKeyboardLibrary";
import { MacroView } from "./views/MacroView";
import {
  liveLayerToSensorBinding,
  isStudioBindingExact,
  remapLayerBinding,
  resolveStudioBinding,
  sensorBindingToLivePayload,
  studioSnapshotToKeymapLayers,
  studioLayerRenames,
} from "./data/m2rLayout";
import { M2rIcon } from "./components/M2rIcon";
import {
  BatteryIcon,
  EncoderIcon,
  FirmwareIcon,
  DiagnosticsIcon,
  KeymapIcon,
  LedIcon,
  MacroIcon,
  MenuBarIcon,
  SettingsIcon,
  TaskbarIcon,
  TrackballIcon,
} from "./components/Icons";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { BatteryView } from "./views/BatteryView";
import { LinkStatus } from "./components/LinkStatus";
import { TrackballView } from "./views/TrackballView";
import {
  TrackballLiveSender,
  hasIdle,
  hasPrecision,
  hasSensitivity,
  type TrackballChange,
  type TrackballValues,
} from "./trackballLiveSender";
import { liveUnavailable } from "./liveUnavailable";
import { NO_FAILURE, recordFailure, retryWaitMs } from "./studioRetry";
import { EncoderView } from "./views/EncoderView";
import { LedView } from "./views/LedView";
import { WidgetView } from "./views/WidgetView";
import { SettingsView } from "./views/SettingsView";
import { HoldTiming } from "./components/HoldTiming";
import { parseAnsiLine, type AnsiStyle } from "./ansi";
import type { BuildLogLine } from "./components/BuildLog";
import { FirmwareView } from "./views/FirmwareView";
import { useWirelessUpdate } from "./components/WirelessUpdate";

type NavTab =
  | "keymap"
  | "macro"
  | "battery"
  | "diagnostics"
  | "trackball"
  | "encoder"
  | "led"
  | "widget"
  | "settings"
  | "firmware";

const DEFAULT_SETTINGS: AppSettings = {
  theme: "light",
  widgetEnabled: true,
  widgetStyle: "pill",
  widgetTheme: "auto",
  widgetOffsetX: 10,
  widgetScale: 1.0,
  deviceNameFilter: "M2R",
  pollIntervalSec: 30,
  zmkConfigPath: "",
  closeToTray: true,
  autoStart: false,
  startHidden: false,
  btProfileLabels: {},
  autoSyncHostOs: true,
};

const EMPTY_STATUS: KeyboardStatus = {
  linkMode: "",
  dongle: null,
  found: false,
  connected: false,
  deviceName: "M2R",
  deviceId: "",
  bluetoothAddress: "",
  rightBattery: null,
  leftBattery: null,
  channels: [],
  studioAvailable: false,
  layerNotifyAvailable: false,
  gameMode: false,
  alternateLayout: false,
  encoderLiveAvailable: false,
  transportBt: {
    available: false,
    selectedTransport: "unknown",
    preferredTransport: "unknown",
    activeProfile: 0,
    profiles: [],
  },
  hostOs: {
    available: false,
    activeOs: "windows",
    macInvertScroll: false,
    usbOs: "auto",
    btOs: [],
  },
  linkSeq: 0,
  updatedAt: 0,
  lastError: null,
};

function applyDocumentTheme(theme: ThemeMode) {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  const content = theme === "system" ? "light dark" : theme;
  if (meta) meta.content = content;
  try {
    localStorage.setItem("m2r-color-scheme", content);
  } catch {
    // storage 利用不可時も表示切替は継続
  }
  // タイトルバーの色もテーマに合わせる。macOS ではメニューバーの表示色まで変わるため行わない
  if (!IS_MAC) getCurrentWindow().setTheme(theme === "system" ? null : theme).catch(() => {});
}

function batFillColor(pct: number | null): string {
  if (pct === null) return "var(--ink-muted)";
  if (pct >= 40) return "var(--status-green)";
  if (pct >= 20) return "var(--status-amber)";
  return "var(--status-red)";
}

const IS_MAC = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

const TAB_META: Record<NavTab, { title: string }> = {
  keymap: {
    title: "キーマップ",
  },
  macro: {
    title: "マクロ",
  },
  diagnostics: { title: "打鍵 & 通信診断" },
  battery: {
    title: "バッテリー & 接続",
  },
  trackball: {
    title: "トラックボール",
  },
  encoder: {
    title: "エンコーダー",
  },
  led: {
    title: "LED インジケータ",
  },
  widget: {
    title: IS_MAC ? "メニューバー" : "タスクバー",
  },
  settings: {
    title: "一般設定",
  },
  firmware: {
    title: "ビルド & 書込",
  },
};

export function App() {
  const [tab, setTab] = useState<NavTab>("keymap");
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [status, setStatus] = useState<KeyboardStatus>(EMPTY_STATUS);
  const [history, setHistory] = useState<BatteryHistoryPoint[]>([]);
  const [devices, setDevices] = useState<BleDeviceInfo[]>([]);
  const [bundle, setBundle] = useState<ZmkConfigBundle | null>(null);
  const [bundleError, setBundleError] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);

  const [studio, setStudio] = useState<StudioSnapshot | null>(null);
  const [studioDirty, setStudioDirty] = useState(false);
  const autoConnected = useRef("");
  // 最後に本体へ接続したときの接続先。同じ接続先で linkSeq が進んだら、その接続は切断されている
  const studioLink = useRef({ deviceId: "", linkSeq: 0 });
  const studioRetry = useRef(NO_FAILURE);
  const [retryTick, setRetryTick] = useState(0);
  const [studioBusy, setStudioBusy] = useState(false);
  const [encoderLive, setEncoderLiveRaw] = useState<EncoderLiveState | null>(null);
  const [encoderLiveBusy, setEncoderLiveBusy] = useState(false);
  // トラックボール感度のライブ変更: 操作中の値 (draft) は本体の応答とは別に持ち、スライダーを戻さない
  const trackballSenderRef = useRef<TrackballLiveSender<EncoderLiveState> | null>(null);
  const [trackballDraft, setTrackballDraft] = useState<TrackballValues | null>(null);
  // 精密モード・動き出しの速さも同じ流れ (操作中の値を本体の応答とは別に持つ)
  const [precisionDraft, setPrecisionDraft] = useState<TrackballPrecision | null>(null);
  const [trackballResetting, setTrackballResetting] = useState(false);
  // 他のエンコーダー操作の応答は、感度の送信中・保存待ちのあいだ古い感度で表示を上書きしない
  const setEncoderLive = useCallback((live: EncoderLiveState | null) => {
    setEncoderLiveRaw((prev) =>
      live && prev?.trackball && trackballSenderRef.current?.busy
        ? { ...live, trackball: prev.trackball }
        : live
    );
  }, []);
  const [keymapFocusReq, setKeymapFocusReq] = useState<{
    layer: number;
    key: number;
    seq: number;
  } | null>(null);
  const [btBusy, setBtBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const [drives, setDrives] = useState<Uf2DriveInfo[]>([]);
  const [artifacts, setArtifacts] = useState<Uf2Artifact[]>([]);
  const [buildLogs, setBuildLogs] = useState<BuildLogLine[]>([]);
  const buildLogId = useRef(0);
  // 行をまたぐ色は、標準出力とエラー出力で別々に続ける
  const buildLogStyle = useRef<{ out: AnsiStyle; err: AnsiStyle }>({ out: {}, err: {} });
  const [building, setBuilding] = useState(false);
  const [dockerStatus, setDockerStatus] = useState("");
  const [dockerIssue, setDockerIssue] = useState<{
    message: string; canStart: boolean; shields: string[];
  } | null>(null);
  const [flashing, setFlashing] = useState(false);
  const wirelessUpdate = useWirelessUpdate();
  const [appVersion, setAppVersion] = useState("0.1.0");
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 3200);
  }, []);

  const layouts = useLayouts(bundle?.layers[0]?.bindings ?? [],
    status.connected && status.encoderLiveAvailable ? encoderLive?.doubleClick ?? null : null,
    encoderLiveBusy, async (alternate, keys) => {
      setEncoderLiveBusy(true);
      try {
        setEncoderLive(await invoke<EncoderLiveState>("set_double_click", { alternate, keys }));
      } finally {
        setEncoderLiveBusy(false);
      }
    }, notify);

  const refreshDrivesAndArtifacts = useCallback(async () => {
    try {
      const [d, a] = await Promise.all([
        invoke<Uf2DriveInfo[]>("detect_uf2_drives"),
        invoke<Uf2Artifact[]>("list_uf2_artifacts"),
      ]);
      setDrives(d);
      setArtifacts(a);
    } catch {
      // 初期化失敗時は静かに無視
    }
  }, []);

  const reloadBundle = useCallback(async () => {
    try {
      const b = await invoke<ZmkConfigBundle>("load_zmk_config");
      setBundle(b);
      setBundleError(null);
      invoke("broadcast_keymap_preview", { layers: b.layers }).catch(() => {});
      return true;
    } catch (e) {
      const msg = String(e);
      setBundleError(msg);
      return false;
    }
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const [cfg, st, hist] = await Promise.all([
          invoke<AppSettings>("get_settings"),
          invoke<KeyboardStatus>("get_keyboard_status"),
          invoke<BatteryHistoryPoint[]>("get_battery_history"),
        ]);
        setSettings(cfg);
        applyDocumentTheme(cfg.theme);
        setStatus(st);
        setHistory(hist);
      } catch (e) {
        notify(`初期状態の読み込みに失敗: ${String(e)}`);
      }

      const ok = await reloadBundle();
      if (!ok) {
        notify("zmk-config の読み込みに失敗しました");
      }

      await refreshDrivesAndArtifacts();

      invoke<string>("get_app_version")
        .then(setAppVersion)
        .catch(() => {});
      // 起動時は静かに GitHub Releases の最新バージョンを確認する
      invoke<AppUpdateInfo>("check_app_update")
        .then((info) => setUpdateInfo(info))
        .catch(() => {});
    })();

    const unlistenOpen = listen("open-settings", () => setTab("settings"));
    const unlistenSettings = listen<AppSettings>("settings-changed", ({ payload }) => {
      setSettings(payload);
      applyDocumentTheme(payload.theme);
    });
    const unlistenError = listen<string>("settings-error", ({ payload }) => {
      notify(`設定の保存に失敗しました。${payload}`);
    });
    const unlistenStatus = listen<KeyboardStatus>("keyboard-status", (ev) => {
      setStatus(ev.payload);
      invoke<BatteryHistoryPoint[]>("get_battery_history")
        .then(setHistory)
        .catch(() => {});
    });

    const unlistenBuild = listen<BuildLogEvent>("build-log", (ev) => {
      const { line, isError } = ev.payload;
      const stream = isError ? "err" : "out";
      const { spans, end } = parseAnsiLine(line, buildLogStyle.current[stream]);
      buildLogStyle.current[stream] = end;
      const entry = { id: buildLogId.current++, isError, spans };
      setBuildLogs((prev) => [...prev.slice(-250), entry]);
      if (ev.payload.finished) {
        setBuilding(false);
        refreshDrivesAndArtifacts();
        notify(ev.payload.success ? "ファームウェアのビルドが完了しました" : "ビルドに失敗しました");
      }
    });

    return () => {
      unlistenOpen.then((f) => f());
      unlistenSettings.then((f) => f());
      unlistenError.then((f) => f());
      unlistenStatus.then((f) => f());
      unlistenBuild.then((f) => f());
    };
  }, [notify, refreshDrivesAndArtifacts, reloadBundle]);

  const handleUpdateSettings = async (patch: Partial<AppSettings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    if (patch.theme) applyDocumentTheme(patch.theme);
    try {
      const saved = await invoke<AppSettings>("update_settings", { newSettings: next });
      setSettings(saved);
    } catch (e) {
      setSettings(settings);
      applyDocumentTheme(settings.theme);
      notify(`設定の保存に失敗: ${String(e)}`);
    }
  };

  const { library, edit: editLibrary, controls: libraryControls, loading: libraryLoading } = useKeyboardLibrary(
    status.connected && bundle ? status.deviceId : "", bundle?.macros ?? [], settings.btProfileLabels,
    btProfileLabels => void handleUpdateSettings({ btProfileLabels }), notify);

  const handleRefreshBattery = async () => {
    setRefreshing(true);
    try {
      const st = await invoke<KeyboardStatus>("refresh_keyboard_status");
      setStatus(st);
      const hist = await invoke<BatteryHistoryPoint[]>("get_battery_history");
      setHistory(hist);
      notify(st.connected ? "バッテリー残量を更新しました" : "デバイスが未接続です");
    } catch (e) {
      notify(`更新エラー: ${String(e)}`);
    } finally {
      setRefreshing(false);
    }
  };

  const usbLive = status.deviceId === "usb";
  const switchLive = async () => {
    setStudioBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("select_usb", { enabled: !usbLive });
      autoConnected.current = "";
      setStudio(null);
      setStatus(st);
      if (st.deviceId === "usb" && st.transportBt.selectedTransport !== "usb") {
        notify("キーマップの編集には、バッテリー画面で出力を USB に切り替えてください");
      }
    } catch (e) {
      notify(String(e));
    } finally {
      setStudioBusy(false);
    }
  };

  const handleScanDevices = async () => {
    try {
      const list = await invoke<BleDeviceInfo[]>("list_ble_devices");
      setDevices(list);
    } catch (e) {
      notify(`デバイス一覧取得失敗: ${String(e)}`);
    }
  };

  const handleSetOutputTransport = async (mode: "usb" | "ble" | "toggle") => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("set_output_transport", { mode });
      setStatus(st);
      const label =
        st.transportBt.selectedTransport === "usb"
          ? "USB モード"
          : st.transportBt.selectedTransport === "ble"
          ? `BLE モード (BT #${st.transportBt.activeProfile + 1})`
          : "切替済み";
      notify(`出力モードを ${label} に切り替えました`);
    } catch (e) {
      notify(`出力モード切替エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSelectBtProfile = async (index: number) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("select_bt_profile", { index });
      setStatus(st);
      notify(`Bluetooth プロファイルを BT #${index + 1} に切り替えました`);
    } catch (e) {
      notify(`BT プロファイル切替エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleClearBtProfile = async (index: number) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("clear_bt_profile", { index });
      setStatus(st);
      notify(`BT #${index + 1} のペアリング登録を削除しました`);
    } catch (e) {
      notify(`BT プロファイル削除エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleClearAllBtProfiles = async () => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("clear_all_bt_profiles");
      setStatus(st);
      notify("全 Bluetooth プロファイルの登録を削除しました");
    } catch (e) {
      notify(`全削除エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSetBtProfileHostOs = async (slot: number, os: HostOsSlotValue) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("set_bt_profile_host_os", { slot, os });
      setStatus(st);
      const label = os === "macos" ? "macOS" : os === "windows" ? "Windows" : "未設定";
      notify(`BT #${slot + 1} のホスト OS を ${label} に設定しました（本体保存済み）`);
    } catch (e) {
      notify(`ホスト OS 設定エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSetUsbHostOs = async (os: HostOsSlotValue) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("set_usb_host_os", { os });
      setStatus(st);
      const label = os === "macos" ? "macOS" : os === "windows" ? "Windows" : "未設定";
      notify(`USB 接続時のホスト OS を ${label} に設定しました（本体保存済み）`);
    } catch (e) {
      notify(`USB ホスト OS 設定エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSetDongleHostOs = async (os: HostOsSlotValue) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("set_dongle_host_os", { os });
      setStatus(st);
      const label = os === "macos" ? "macOS" : os === "windows" ? "Windows" : "自動";
      notify(`ドングル接続時のホスト OS を ${label} に設定しました（本体保存済み）`);
    } catch (e) {
      notify(`ドングルのホスト OS 設定エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSetMacInvertScroll = async (enabled: boolean) => {
    setBtBusy(true);
    try {
      const st = await invoke<KeyboardStatus>("set_mac_invert_scroll", { enabled });
      setStatus(st);
      notify(
        enabled
          ? "macOS 接続時のスクロール自動反転を有効にしました"
          : "macOS 接続時のスクロール自動反転を無効にしました"
      );
    } catch (e) {
      notify(`スクロール反転設定エラー: ${String(e)}`);
    } finally {
      setBtBusy(false);
    }
  };

  const handleSaveConfig = async () => {
    if (!bundle) return;
    try {
      let local = bundle;
      if (bundle.layers[0]?.studioId !== undefined) {
        // ファームウェア定義は固定 ID 順です。Studio の表示順で上書きしません。
        const original = await invoke<ZmkConfigBundle>("load_zmk_config");
        local = { ...bundle, layers: original.layers.map((l, i) => ({
          ...l, sensorBindings: bundle.layers.find(v => v.studioId === i)?.sensorBindings ?? l.sensorBindings,
        })) };
      }
      await invoke("save_zmk_config", { bundle: local });
      if (local !== bundle) await invoke("broadcast_keymap_preview", { layers: bundle.layers });
      setDirty(false);
      notify("zmk-config を保存しました");
    } catch (e) {
      notify(`保存エラー: ${String(e)}`);
    }
  };

  const handleResetConfig = async () => {
    if (studioDirty) return handleStudioDiscard();
    try {
      const b = await invoke<ZmkConfigBundle>("load_zmk_config");
      setBundle(b);
      if (studio?.unlocked) applyStudioSnapshotToBundle(studio);
      setBundleError(null);
      setDirty(false);
      if (!studio?.unlocked) invoke("broadcast_keymap_preview", { layers: b.layers }).catch(() => {});
      notify("未保存の編集をリセットしました");
    } catch (e) {
      notify(`リセット失敗: ${String(e)}`);
    }
  };

  const applyStudioSnapshotToBundle = useCallback(
    (snap: StudioSnapshot) => {
      if (!snap.unlocked || snap.layers.length === 0) return;
      setBundle((prev) => {
        if (!prev) return prev;
        const nextLayers = studioSnapshotToKeymapLayers(snap, prev.layers, prev.macros);
        invoke("broadcast_keymap_preview", { layers: nextLayers }).catch(() => {});
        return { ...prev, layers: nextLayers };
      });
    },
    []
  );

  const handleStudioConnect = async (auto = false) => {
    autoConnected.current = status.deviceId;
    studioLink.current = { deviceId: status.deviceId, linkSeq: status.linkSeq };
    if (!auto) studioRetry.current = NO_FAILURE;
    setStudioBusy(true);
    try {
      const snap = await invoke<StudioSnapshot>("studio_connect", {
        deviceId: status.deviceId || null,
      });
      studioRetry.current = NO_FAILURE;
      setStudio(snap);
      if (snap.unlocked) {
        if (!dirty && !studioDirty) {
          applyStudioSnapshotToBundle(snap);
          notify("本体に接続し、キーマップを読み込みました");
        } else {
          notify("PC の未保存の編集を維持しています。本体から読み込むとキーマップを置き換えます");
        }
      } else {
        notify("接続しました。キーボードで Q+P を同時押ししてロック解除してください（自動検知中）");
      }
    } catch (e) {
      // 切断後の自動接続 (linkSeq が 0 でない) だけは、続けて失敗しても通知を繰り返さない
      if (auto && status.linkSeq > 0) {
        const { retry, notify: shouldNotify } = recordFailure(studioRetry.current, Date.now());
        studioRetry.current = retry;
        if (shouldNotify) notify(String(e));
      } else {
        notify(String(e));
      }
    } finally {
      setStudioBusy(false);
    }
  };

  useEffect(() => {
    if (!status.connected || usbLive !== (status.transportBt.selectedTransport === "usb")) {
      autoConnected.current = "";
      if (studio && !studioBusy) setStudio(null);
      return;
    }
    // 数秒で再接続しても本体側の購読は失われているので、画面の接続も破棄してつなぎ直す
    if (!studioBusy && studioLink.current.deviceId === status.deviceId &&
        studioLink.current.linkSeq !== status.linkSeq) {
      autoConnected.current = "";
      if (studio) setStudio(null);
    }
    if (!bundle || !status.studioAvailable || !status.deviceId || studioBusy || dirty ||
        studioDirty || autoConnected.current === status.deviceId) return;
    const wait = status.linkSeq > 0 ? retryWaitMs(studioRetry.current, Date.now()) : 0;
    if (wait > 0) {
      const id = window.setTimeout(() => setRetryTick((n) => n + 1), wait);
      return () => window.clearTimeout(id);
    }
    autoConnected.current = status.deviceId;
    void handleStudioConnect(true);
  }, [status.connected, status.deviceId, status.linkSeq, status.studioAvailable,
      status.transportBt.selectedTransport, studioBusy, dirty, studioDirty, bundle, studio, retryTick]);

  const handleStudioRefresh = useCallback(async () => {
    try {
      const snap = await invoke<StudioSnapshot>("studio_refresh");
      setStudio(snap);
      if (snap.unlocked && !dirty && !studioDirty) {
        applyStudioSnapshotToBundle(snap);
        notify("本体からキーマップを読み込みました");
      }
    } catch {
      // ロック中は次回のポーリングで再確認します。
    }
  }, [applyStudioSnapshotToBundle, dirty, studioDirty, notify]);

  const handleStudioPull = async () => {
    setStudioBusy(true);
    try {
      const snap = await invoke<StudioSnapshot>("studio_refresh");
      setStudio(snap);
      if (snap.unlocked) {
        applyStudioSnapshotToBundle(snap);
        setStudioDirty(false);
        notify("キーボード本体のキーマップを画面へ読み込みました");
      } else {
        notify("本体の編集がロック中です");
      }
    } catch (e) {
      notify(`本体からの読み込みに失敗: ${String(e)}`);
    } finally {
      setStudioBusy(false);
    }
  };

  // Studio ロック中は 1.5 秒おきに解除状態を自動ポーリング
  useEffect(() => {
    if (!studio?.connected || studio.unlocked) return;
    const id = window.setInterval(() => {
      handleStudioRefresh();
    }, 1500);
    return () => window.clearInterval(id);
  }, [studio?.connected, studio?.unlocked, handleStudioRefresh]);

  const handleStudioSetKey = async (
    layerIdx: number,
    keyPos: number,
    bindingCode: string,
    _hidUsage?: number
  ) => {
    if (studioBusy || !studio?.connected || !studio.unlocked) return;
    const targetLayer = studio.layers[layerIdx];
    if (bundle?.layers[layerIdx]?.studioId !== targetLayer?.id) return;
    if (!targetLayer) return;

    const resolved = resolveStudioBinding(
      bindingCode,
      studio.behaviors,
      studio.layers,
      bundle?.macros ?? []
    );
    if (!resolved.ok) {
      notify(`本体への反映に未対応: ${resolved.reason}`);
      return;
    }

    try {
      await invoke("studio_set_binding", {
        layerId: targetLayer.id,
        keyPosition: keyPos,
        binding: resolved.binding,
      });
      setStudio((prev) => {
        if (!prev) return prev;
        const nextLayers = prev.layers.map((l) => {
          if (l.id !== targetLayer.id) return l;
          const nextBindings = [...l.bindings];
          nextBindings[keyPos] = resolved.binding;
          return { ...l, bindings: nextBindings };
        });
        return { ...prev, layers: nextLayers };
      });
      notify(`キー #${keyPos} (${bindingCode}) をリアルタイム反映しました`);
    } catch (e) {
      notify(`本体への反映エラー: ${String(e)}`);
    }
  };

  const setLiveMouse = async (enabled: boolean) => {
    if (encoderLiveBusy) return;
    if (enabled && studio?.unlocked && !studio.layers.some(l => l.id === encoderLive?.automouse?.[0])) {
      notify("先に対象レイヤーを追加してください");
      return;
    }
    setEncoderLiveBusy(true);
    try {
      const live = await invoke<EncoderLiveState>("set_automouse", { enabled });
      setEncoderLive(live);
      notify("オートマウス設定を本体に保存しました");
    } catch (e) {
      notify(String(e));
    } finally {
      setEncoderLiveBusy(false);
    }
  };

  const handleLayerEdit = async (edit: LayerEdit, stripTap = false) => {
    if (!studio?.unlocked || !bundle || studioBusy) return false;
    let before = bundle.layers;
    if (before.some((l, i) => l.studioId !== studio.layers[i]?.id) || before.length !== studio.layers.length) {
      notify("先に本体から読み込んでください");
      return false;
    }
    setStudioBusy(true);
    try {
      if (typeof edit === "object" && "remove" in edit) {
        const id = studio.layers[edit.remove].id;
        const t = bundle.trackball;
        const live = await invoke<EncoderLiveState>("encoder_live_read");
        setEncoderLive(live);
        if (id === 5 && !live.automouse) throw new Error("Mouse の削除には右手側のファームウェア更新が必要です");
        const [target, enabled] = live.automouse ?? [t.automouseLayer, t.automouseEnabled];
        if (enabled && target === id) throw new Error("トラックボール画面でオートマウスをオフにしてください");
        if (t.scrollLayers.includes(id) || t.gestures.some(g => g.layers.includes(id))) {
          throw new Error("スクロールまたはジェスチャー設定で使用中です");
        }
        const current = studioSnapshotToKeymapLayers(studio, before, bundle.macros);
        const changes: { layerId: number; keyPosition: number; binding: StudioLayer["bindings"][number] }[] = [];
        before = before.map((l, i) => i === edit.remove ? l : { ...l, bindings: l.bindings.map((code, k) => {
          const ref = code.trim().match(/^&(lt_desk_gesture|lt|mo|to|tog|tg|sl)\s+(\d+)\b(?:\s+(.+))?/);
          const original = current[i].bindings[k];
          if (original !== code && Number(original.match(/^&(?:lt_desk_gesture|lt|mo|to|tog|tg|sl)\s+(\d+)/)?.[1]) === edit.remove) {
            throw new Error("先にキー変更を本体へ保存してください");
          }
          if (!ref || Number(ref[2]) !== edit.remove) return code;
          if (!stripTap || ref[1] !== "lt" || !ref[3]) {
            throw new Error('「' + l.displayName + '」のキー #' + k + '（' + code + '）の割り当てを変更してください');
          }
          const tap = "&kp " + ref[3];
          const result = resolveStudioBinding(tap, studio.behaviors, studio.layers, bundle.macros);
          if (!result.ok) throw new Error(result.reason);
          if (original === code && studio.layers[i].bindings[k].param2 !== result.binding.param1) {
            throw new Error("タップのキーコードを保持できません。先にキー割り当てを変更してください");
          }
          changes.push({ layerId: studio.layers[i].id, keyPosition: k, binding: result.binding });
          return tap;
        }) });
        if (changes.length) {
          await invoke("studio_edit_layers", { ids: studio.layers.map(l => l.id), edits: [] });
          setStudioDirty(true);
          for (const change of changes) await invoke("studio_set_binding", change);
        }
      }
      const [layers, availableLayers] = await invoke<[StudioLayer[], number]>("studio_edit_layers", {
        ids: studio.layers.map(l => l.id), edits: [edit],
      });
      const snap = { ...studio, layers, availableLayers };
      const after = studioSnapshotToKeymapLayers(snap, before, bundle.macros);
      const next = after.map(l => {
        const draft = before.find(old => old.studioId === l.studioId);
        if (!draft) return l;
        return { ...draft, bindings: draft.bindings.map(code => remapLayerBinding(code, before, after)) };
      });
      setStudio(snap);
      setBundle({ ...bundle, layers: next });
      setStudioDirty(true);
      await invoke("broadcast_keymap_preview", { layers: next });
      notify("本体に一時反映しました。「本体へ保存」で確定します");
      return true;
    } catch (e) {
      notify(String(e) + "。操作が途中で失敗した場合は「破棄」で元に戻してください");
      return false;
    } finally {
      setStudioBusy(false);
    }
  };

  const handleStudioSave = async () => {
    if (!studio?.connected || !studio.unlocked) return;
    setStudioBusy(true);
    try {
      if (!bundle || bundle.layers.length !== studio.layers.length ||
          bundle.layers.some((l, i) => l.studioId !== studio.layers[i].id)) {
        throw new Error("構成が一致しません。先に本体から読み込んでください");
      }
      const edits = studioLayerRenames(bundle.layers, studio.layers);
      await invoke("studio_edit_layers", { ids: studio.layers.map(l => l.id), edits });
      const current = studioSnapshotToKeymapLayers(studio, bundle.layers, bundle.macros);
      let syncedCount = 0;
      const skippedCodes: string[] = [];
      if (bundle) {
        const layerCount = Math.min(bundle.layers.length, studio.layers.length);
        for (let li = 0; li < layerCount; li++) {
          const uiLayer = bundle.layers[li];
          const stLayer = studio.layers[li];
          const keyCount = Math.min(uiLayer.bindings.length, stLayer.bindings.length);
          for (let ki = 0; ki < keyCount; ki++) {
            const code = uiLayer.bindings[ki];
            // 本体の binding を記述へ戻せないキーは、current が画面の値のままになります。
            // その場合は画面の値が変換でき、本体と異なるときだけ編集済みとして送ります。
            const exact = isStudioBindingExact(
              stLayer.bindings[ki], studio.behaviors, studio.layers, bundle.macros
            );
            if (exact && code === current[li].bindings[ki]) continue;
            const resolved = resolveStudioBinding(
              code,
              studio.behaviors,
              studio.layers,
              bundle.macros
            );
            if (!resolved.ok && !exact) continue;
            if (!resolved.ok) {
              skippedCodes.push(code);
              continue;
            }
            const cur = stLayer.bindings[ki];
            if (
              cur.behaviorId !== resolved.binding.behaviorId ||
              cur.param1 !== resolved.binding.param1 ||
              cur.param2 !== resolved.binding.param2
            ) {
              await invoke("studio_set_binding", {
                layerId: stLayer.id,
                keyPosition: ki,
                binding: resolved.binding,
              });
              syncedCount++;
            }
          }
        }
      }

      await invoke("studio_save");

      const snap = await invoke<StudioSnapshot>("studio_refresh");
      if (!snap.unlocked || snap.layers.length !== studio.layers.length || snap.layers.some((l, i) =>
        l.id !== studio.layers[i].id) || edits.some(({ rename }) =>
          snap.layers.find(l => l.id === rename.id)?.name !== rename.name)) {
        throw new Error("保存後のレイヤー構成を確認できません。本体から再読込してください");
      }
      setStudio(snap);
      setBundle(prev => prev && ({ ...prev, layers: prev.layers.map((l, i) =>
        l.nameBeforeEdit === undefined ? l : {
          ...l, nameBeforeEdit: undefined,
          displayName: snap.layers[i].name.trim() || l.nameBeforeEdit,
        }) }));
      if (!skippedCodes.length) setStudioDirty(false);

      const detailParts: string[] = [];
      if (syncedCount > 0) detailParts.push(`${syncedCount} キー反映`);

      if (skippedCodes.length > 0) {
        detailParts.push(`本体への反映に未対応 ${skippedCodes.length} 件スキップ`);
      }
      const suffix = detailParts.length > 0 ? `（${detailParts.join("・")}）` : "";
      notify(`キーマップ変更をキーボード本体へ保存しました${suffix}`);
    } catch (e) {
      notify(`本体保存エラー: ${String(e)}`);
    } finally {
      setStudioBusy(false);
    }
  };

  const handleStudioDiscard = async () => {
    setStudioBusy(true);
    try {
      await invoke("studio_discard");
      const snap = await invoke<StudioSnapshot>("studio_refresh");
      setStudio(snap);
      if (snap.unlocked) {
        applyStudioSnapshotToBundle(snap);
        setStudioDirty(false);
      }
      notify("未保存の変更を破棄し、本体の状態に戻しました");
    } catch (e) {
      notify(String(e));
    } finally {
      setStudioBusy(false);
    }
  };

  // ---------- Rotary Encoder BLE Live Control ----------

  const applyEncoderLiveToBundle = useCallback((live: EncoderLiveState) => {
    setBundle((prev) => {
      if (!prev) return prev;
      const nextLayers = prev.layers.map((l, idx) => {
        const slot = live.layers[l.studioId ?? idx];
        if (!slot || slot.mode === 0) return l;
        return {
          ...l,
          sensorBindings: liveLayerToSensorBinding(slot, l.sensorBindings),
        };
      });
      invoke("broadcast_keymap_preview", { layers: nextLayers }).catch(() => {});
      return {
        ...prev,
        layers: nextLayers,
        encoder: {
          scrollNormal: live.scrollNormal || prev.encoder.scrollNormal,
          scrollFast: live.scrollFast || prev.encoder.scrollFast,
        },
      };
    });
  }, []);

  // BLE エンコーダー制御が利用可能になったら初回スナップショットを静かに取得する
  useEffect(() => {
    if (!status.connected || !status.encoderLiveAvailable) {
      setEncoderLive(null);
      return;
    }
    let cancelled = false;
    invoke<EncoderLiveState>("encoder_live_read")
      .then((live) => {
        if (!cancelled) {
          setEncoderLive(live);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [status.connected, status.encoderLiveAvailable, status.deviceId]);

  // トラックボール感度の送信は機器ごとに 1 つ。切断・機器の切り替え・画面終了で未送信の値を破棄する
  const deviceIdRef = useRef(status.deviceId);
  deviceIdRef.current = status.deviceId;
  useEffect(() => {
    if (!status.connected || !status.encoderLiveAvailable) return;
    const deviceId = status.deviceId;
    const sender = new TrackballLiveSender<EncoderLiveState>({
      send: async (v) => {
        // 変更のあった項目だけを、感度・精密モード・動き出しの速さの順に送る (応答は最後のもの)
        let live: EncoderLiveState | null = null;
        const ensureSameDevice = () => {
          if (deviceIdRef.current !== deviceId) {
            throw new Error("接続先が変わったため、トラックボール設定の送信を中止しました");
          }
        };
        if (hasSensitivity(v)) {
          ensureSameDevice();
          live = await invoke<EncoderLiveState>("trackball_live_set", {
            cpiX: v.cpiX,
            cpiY: v.cpiY,
            scrollMul: v.scrollMul,
            scrollDiv: v.scrollDiv,
          });
        }
        if (hasPrecision(v)) {
          ensureSameDevice();
          live = await invoke<EncoderLiveState>("trackball_live_set_precision", {
            percent: v.precisionPercent,
            layerMask: v.precisionMask,
          });
        }
        if (hasIdle(v)) {
          ensureSameDevice();
          live = await invoke<EncoderLiveState>("trackball_live_set_idle", {
            idleCode: v.idleCode,
          });
        }
        if (!live) throw new Error("送信する項目がありません");
        return live;
      },
      save: () =>
        deviceIdRef.current !== deviceId
          ? Promise.reject(new Error("接続先が変わったため、感度の保存を中止しました"))
          : invoke<EncoderLiveState>("trackball_live_save"),
      onSent: (live, _values, hasNewer) => {
        setEncoderLiveRaw(live);
        if (!hasNewer) {
          setTrackballDraft(null);
          setPrecisionDraft(null);
        }
      },
      onSaved: (live) => setEncoderLiveRaw(live),
      onError: (e) => {
        setTrackballDraft(null);
        setPrecisionDraft(null);
        notify(`トラックボール設定エラー: ${String(e)}`);
        invoke<EncoderLiveState>("encoder_live_read")
          .then((live) => {
            if (trackballSenderRef.current === sender) setEncoderLiveRaw(live);
          })
          .catch(() => {});
      },
    });
    trackballSenderRef.current = sender;
    return () => {
      sender.dispose();
      if (trackballSenderRef.current === sender) trackballSenderRef.current = null;
      setTrackballDraft(null);
      setPrecisionDraft(null);
    };
  }, [status.connected, status.encoderLiveAvailable, status.deviceId, notify]);

  // トラックボール画面を離れたら、待たずに最後の値を送って保存する
  useEffect(() => {
    if (tab !== "trackball") trackballSenderRef.current?.flush();
  }, [tab]);

  const handleTrackballLiveChange = (values: TrackballValues) => {
    if (trackballResetting) return;
    setTrackballDraft(values);
    trackballSenderRef.current?.push(values);
  };

  // 変えた項目だけを受け取る。倍率かレイヤーのどちらかが変わったら、組で送る
  const handleTrackballPrecisionChange = (patch: Partial<TrackballPrecision>) => {
    if (trackballResetting) return;
    const base = precisionDraft ?? encoderLive?.trackball?.precision;
    if (!base) return;
    const next: TrackballPrecision = { ...base, ...patch };
    const change: TrackballChange = {};
    if (patch.percent !== undefined || patch.layerMask !== undefined) {
      change.precisionPercent = next.percent;
      change.precisionMask = next.layerMask;
    }
    if (patch.idleCode !== undefined) change.idleCode = next.idleCode;
    setPrecisionDraft(next);
    trackballSenderRef.current?.push(change);
  };

  const handleTrackballLiveReset = async () => {
    const sender = trackballSenderRef.current;
    if (!sender || trackballResetting) return;
    setTrackballResetting(true);
    sender.discard();
    setTrackballDraft(null);
    setPrecisionDraft(null);
    try {
      await sender.whenIdle();
      const live = await invoke<EncoderLiveState>("trackball_live_reset");
      if (trackballSenderRef.current === sender) setEncoderLiveRaw(live);
      notify("トラックボール感度・精密モード・動き出しの速さを既定値に戻しました");
    } catch (e) {
      notify(`トラックボール感度のリセットエラー: ${String(e)}`);
    } finally {
      setTrackballResetting(false);
    }
  };

  const handleEncoderLivePull = async () => {
    setEncoderLiveBusy(true);
    try {
      const live = await invoke<EncoderLiveState>("encoder_live_read");
      setEncoderLive(live);
      applyEncoderLiveToBundle(live);
      notify("キーボード本体からエンコーダー設定を読み込みました");
    } catch (e) {
      notify(`本体読込エラー: ${String(e)}`);
    } finally {
      setEncoderLiveBusy(false);
    }
  };

  const handleEncoderLivePushLayer = async (layerIdx: number, sensorBindings: string) => {
    if (!status.encoderLiveAvailable) return;
    const payload = sensorBindingToLivePayload(sensorBindings);
    if (!payload) {
      notify("この ZMK 式は ライブ未対応です（keymap 保存 → ビルドで反映できます）");
      return;
    }
    try {
      const live = await invoke<EncoderLiveState>("encoder_live_set_layer", {
        layer: bundle?.layers[layerIdx]?.studioId ?? layerIdx,
        mode: payload.mode,
        invert: payload.invert,
        cwKeycode: payload.cwKeycode,
        ccwKeycode: payload.ccwKeycode,
      });
      setEncoderLive(live);
    } catch (e) {
      notify(`エンコーダー即時反映エラー: ${String(e)}`);
    }
  };

  const handleEncoderLivePushSpeeds = async (scrollNormal: number, scrollFast: number) => {
    if (!status.encoderLiveAvailable) return;
    try {
      const live = await invoke<EncoderLiveState>("encoder_live_set_speeds", {
        scrollNormal,
        scrollFast,
      });
      setEncoderLive(live);
    } catch (e) {
      notify(`スクロール速度反映エラー: ${String(e)}`);
    }
  };

  const handleEncoderLiveSave = async () => {
    if (!status.encoderLiveAvailable) return;
    setEncoderLiveBusy(true);
    try {
      let skipped = 0;
      if (bundle) {
        for (let i = 0; i < bundle.layers.length; i++) {
          const payload = sensorBindingToLivePayload(bundle.layers[i].sensorBindings);
          if (!payload) {
            skipped++;
            continue;
          }
          await invoke<EncoderLiveState>("encoder_live_set_layer", {
            layer: bundle.layers[i].studioId ?? i,
            mode: payload.mode,
            invert: payload.invert,
            cwKeycode: payload.cwKeycode,
            ccwKeycode: payload.ccwKeycode,
          });
        }
        await invoke<EncoderLiveState>("encoder_live_set_speeds", {
          scrollNormal: bundle.encoder.scrollNormal,
          scrollFast: bundle.encoder.scrollFast,
        });
      }

      const saved = await invoke<EncoderLiveState>("encoder_live_save");
      setEncoderLive(saved);

      const details: string[] = [];
      if (skipped > 0) details.push(`ライブ未対応 ${skipped} レイヤー除外`);
      const suffix = details.length > 0 ? `（${details.join("・")}）` : "";
      notify(`エンコーダー設定をキーボード本体へ保存しました${suffix}`);
    } catch (e) {
      notify(`本体保存エラー: ${String(e)}`);
    } finally {
      setEncoderLiveBusy(false);
    }
  };

  const handleEncoderLiveReset = async () => {
    if (!status.encoderLiveAvailable) return;
    setEncoderLiveBusy(true);
    try {
      const live = await invoke<EncoderLiveState>("encoder_live_reset");
      setEncoderLive(live);
      const original = await invoke<ZmkConfigBundle>("load_zmk_config");
      setBundle(prev => prev && ({ ...prev, encoder: original.encoder, layers: prev.layers.map((l, i) => ({
        ...l, sensorBindings: original.layers[l.studioId ?? i]?.sensorBindings ?? "&scroll_up_down",
      })) }));
      notify("本体側のエンコーダー上書きをリセットし、keymap 既定へ戻しました");
    } catch (e) {
      notify(`リセットエラー: ${String(e)}`);
    } finally {
      setEncoderLiveBusy(false);
    }
  };

  const handleBuild = async (shields: string[], start = false) => {
    if (bundle && dirty) {
      await handleSaveConfig();
    }
    setBuildLogs([]);
    buildLogStyle.current = { out: {}, err: {} };
    setBuilding(true);
    setDockerIssue(null);
    setDockerStatus(start ? "Docker Desktop の起動を待っています。初回は Docker の画面で設定を完了してください。" : "Docker の接続を確認しています…");
    try {
      await invoke("check_build_docker", { start });
    } catch (e) {
      const issue = e as { message?: string; detail?: string; canStart?: boolean };
      const message = issue?.message ?? String(e);
      setDockerIssue({ message, canStart: Boolean(issue?.canStart), shields });
      setBuildLogs([{ id: buildLogId.current++, isError: true, spans: parseAnsiLine(issue?.detail || message, {}).spans }]);
      setBuilding(false);
      return;
    } finally {
      setDockerStatus("");
    }
    try {
      await invoke("build_firmware", { shields });
    } catch (e) {
      setBuilding(false);
      notify(String(e));
    }
  };

  const handleFlash = async (uf2Name: string, driveRoot: string, serial?: boolean) => {
    setFlashing(true);
    try {
      if (serial) {
        await invoke("dfu", { target: driveRoot, name: uf2Name });
        notify("DFU 転送完了。再起動後に接続を確認してください");
      } else {
        notify(await invoke<string>("flash_uf2_file", { uf2Name, driveRoot }));
      }
      await refreshDrivesAndArtifacts();
    } catch (e) {
      notify(String(e));
    } finally {
      setFlashing(false);
    }
  };

  const handleCheckUpdate = async () => {
    setCheckingUpdate(true);
    try {
      const info = await invoke<AppUpdateInfo>("check_app_update");
      setUpdateInfo(info);
      notify(info.statusMessage);
    } catch (e) {
      notify(`更新確認エラー: ${String(e)}`);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateInfo?.latestVersion) return;
    setInstallingUpdate(true);
    notify(`v${updateInfo.latestVersion ?? ""} をダウンロードしています...`);
    try {
      await invoke("install_app_update", { version: updateInfo.latestVersion });
    } catch (e) {
      notify(`アップデートエラー: ${String(e)}`);
      setInstallingUpdate(false);
    }
  };

  const handleOpenReleasePage = async (url: string) => {
    try {
      await invoke("open_release_page", { url });
    } catch (e) {
      notify(String(e));
    }
  };

  const navItems: { id: NavTab; label: string; icon: typeof KeymapIcon }[] = [
    { id: "keymap", label: "キーマップ", icon: KeymapIcon },
    { id: "macro", label: "マクロ", icon: MacroIcon },
    { id: "battery", label: "バッテリー & 接続", icon: BatteryIcon },
    { id: "trackball", label: "トラックボール", icon: TrackballIcon },
    { id: "encoder", label: "エンコーダー", icon: EncoderIcon },
    { id: "led", label: "LED インジケータ", icon: LedIcon },
    { id: "widget", label: IS_MAC ? "メニューバー" : "タスクバー", icon: IS_MAC ? MenuBarIcon : TaskbarIcon },
    { id: "diagnostics", label: "打鍵 & 通信診断", icon: DiagnosticsIcon },
    { id: "firmware", label: "ビルド & 書込", icon: FirmwareIcon },
  ];

  const meta = TAB_META[tab];

  return (
    <div className="shell">
      <aside className="sidebar" aria-label="ナビゲーション">
        <div className="brand-header">
          <h1 className="brand-title">
            <M2rIcon className="brand-mark-img" width={24} height={24} />
            M2R Console
          </h1>
        </div>

        <div className="device-block">
          <LinkStatus status={status} onOpen={() => setTab("battery")} />

          {/* 左右分割デュアルバッテリーストリップ */}
          <div className="dual-bat" aria-label="左右バッテリー残量">
            <div className="dual-bat-cell">
              <div className="dual-bat-top">
                <span>左</span>
                <span className="dual-bat-val">
                  {status.leftBattery !== null ? `${status.leftBattery}%` : "--"}
                </span>
              </div>
              <div className="bat-bar-track">
                <div
                  className="bat-bar-fill"
                  style={{
                    transform: `scaleX(${(status.leftBattery ?? 0) / 100})`,
                    background: batFillColor(status.leftBattery),
                  }}
                />
              </div>
            </div>
            <div className="dual-bat-cell">
              <div className="dual-bat-top">
                <span>右</span>
                <span className="dual-bat-val">
                  {status.rightBattery !== null ? `${status.rightBattery}%` : "--"}
                </span>
              </div>
              <div className="bat-bar-track">
                <div
                  className="bat-bar-fill"
                  style={{
                    transform: `scaleX(${(status.rightBattery ?? 0) / 100})`,
                    background: batFillColor(status.rightBattery),
                  }}
                />
              </div>
            </div>
          </div>
        </div>

        <nav className="nav-list" aria-label="メインメニュー">
          {navItems.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                className={`nav-item${tab === item.id ? " active" : ""}`}
                aria-current={tab === item.id ? "page" : undefined}
                onClick={() => setTab(item.id)}
              >
                <Icon />
                {item.label}
              </button>
            );
          })}
        </nav>

        <div className="sidebar-footer">
          {updateInfo?.hasUpdate && (
            <button
              type="button"
              className="btn btn-sm btn-accent"
              style={{ width: "100%", justifyContent: "center" }}
              onClick={() => setTab("settings")}
            >
              <Download size={14} strokeWidth={1.5} />
              v{updateInfo.latestVersion} 更新あり
            </button>
          )}
          <button
            type="button"
            className={`nav-item${tab === "settings" ? " active" : ""}`}
            aria-current={tab === "settings" ? "page" : undefined}
            onClick={() => setTab("settings")}
          >
            <SettingsIcon />
            一般設定
          </button>
        </div>
      </aside>

      <main className="main">
        <header className="topbar">
          <div className="topbar-left">
            <h2 className="page-title">{meta.title}</h2>
          </div>
          <div className="topbar-actions">
            {(dirty || studioDirty) && (
              <>
                <span className="status-chip">
                  <span className="status-dot warn" aria-hidden="true" />
                  未保存
                </span>
                <button
                  type="button"
                  className="btn btn-sm btn-ghost"
                  disabled={studioBusy || (studioDirty && !studio)}
                  onClick={handleResetConfig}
                >
                  <RotateCcw size={14} strokeWidth={1.5} /> リセット
                </button>
              </>
            )}
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              onClick={() => invoke("toggle_hud").catch(() => {})}
            >
              <Layers size={14} strokeWidth={1.5} /> 透過 HUD
            </button>
            <button className="btn btn-sm btn-ghost" type="button" onClick={switchLive}
              disabled={studioBusy || studioDirty || flashing || btBusy}
              title={usbLive ? "ライブ更新をドングルまたは Bluetooth 接続に戻します" : "右手側を USB で接続してライブ更新します"}>
              {usbLive ? <Bluetooth size={14} /> : <Usb size={14} />}
              {usbLive ? (status.dongle?.right ? "ドングル接続へ" : "Bluetooth 接続へ") : "USB 接続へ"}
            </button>
            {status.connected && status.alternateLayout && (
              <span className="badge badge-accent" title="左エンコーダーを2回押すと元の配列に戻ります">{layouts.active?.name ?? "英字配列"}</span>
            )}
            {status.connected && status.gameMode && (
              <span className="badge badge-accent" title="左エンコーダーを素早く2回押すと通常モードに戻ります">ゲームモード</span>
            )}
          </div>
        </header>

        <div className={`content${tab === "keymap" && bundle ? " fit-viewport" : ""}`}>
          {(tab === "keymap" ||
            tab === "macro" ||
            tab === "trackball" ||
            tab === "encoder" ||
            tab === "led") &&
            !bundle && (
            <div className="stage empty-state">
              <div className="row-label">
                <span className="row-title">zmk-config が読み込まれていません</span>
                <span className="row-desc">
                  {bundleError ??
                    "firmware/zmk-config フォルダのパスを設定して再読み込みしてください。"}
                </span>
              </div>
              <div className="row-control" style={{ width: "100%" }}>
                <input
                  className="input mono"
                  style={{ flex: 1 }}
                  aria-label="zmk-config パス"
                  placeholder="C:\...\firmware\zmk-config"
                  value={settings.zmkConfigPath}
                  onChange={(e) => handleUpdateSettings({ zmkConfigPath: e.target.value })}
                />
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={async () => {
                    const ok = await reloadBundle();
                    notify(ok ? "zmk-config を読み込みました" : "読み込みに失敗しました");
                  }}
                >
                  再読み込み
                </button>
              </div>
            </div>
          )}

          {(tab === "macro" || tab === "battery") && libraryControls}
          {tab === "keymap" && bundle && (
            <KeymapView
              layers={bundle.layers}
              macros={library?.macros ?? []}
              studio={studio}
              studioBusy={studioBusy}
              outputTransport={
                !usbLive && status.transportBt.available ? status.transportBt.selectedTransport : null
              }
              btBusy={btBusy}
              dirty={dirty || studioDirty}
              onChangeLayers={(layers) => {
                if (studioBusy || (!studio && bundle.layers[0]?.studioId !== undefined)) return;
                setBundle({ ...bundle, layers });
                if (bundle.layers[0]?.studioId !== undefined &&
                    layers.every((l, i) => l.sensorBindings === bundle.layers[i]?.sensorBindings)) {
                  setStudioDirty(true);
                } else setDirty(true);
                invoke("broadcast_keymap_preview", { layers }).catch(() => {});
              }}
              onOpenMacros={() => setTab("macro")}
              onOpenLayouts={layouts.open}
              onOpenEncoder={() => setTab("encoder")}
              onSaveConfig={handleSaveConfig}
              onSwitchToBle={() => handleSetOutputTransport("ble")}
              onStudioConnect={() => void handleStudioConnect()}
              onStudioRefresh={handleStudioRefresh}
              onStudioPull={handleStudioPull}
              onStudioSetKey={handleStudioSetKey}
              onLayerEdit={handleLayerEdit}
              mouseTarget={encoderLive?.automouse?.[1] ? encoderLive.automouse[0] : null}
              onStudioSave={handleStudioSave}
              onStudioDiscard={handleStudioDiscard}
              focusRequest={keymapFocusReq}
            />
          )}

          {tab === "macro" && bundle && !libraryLoading && !library && (
            <p className="row-desc">マクロの編集には USB または Bluetooth でキーボードに接続し、本体データを読み込んでください。</p>
          )}
          {tab === "macro" && library && (
            <MacroView
              key={status.deviceId}
              macros={library.macros}
              onChange={macros => editLibrary({ macros })}
              onJumpToKeymap={() => setTab("keymap")}
            />
          )}

          {tab === "diagnostics" && (
            <DiagnosticsView key={`${status.deviceId}:${status.linkMode}:${status.connected}`} status={status} />
          )}
          {tab === "battery" && !libraryLoading && (
            <BatteryView
              status={status}
              history={history}
              devices={devices}
              settings={library ? { ...settings, btProfileLabels: library.labels } : settings}
              refreshing={refreshing}
              btBusy={btBusy}
              onRefresh={handleRefreshBattery}
              onScanDevices={handleScanDevices}
              onUpdateSettings={patch => library && patch.btProfileLabels
                ? editLibrary({ labels: patch.btProfileLabels }) : handleUpdateSettings(patch)}
              onSetOutputTransport={handleSetOutputTransport}
              onSelectBtProfile={handleSelectBtProfile}
              onClearBtProfile={handleClearBtProfile}
              onClearAllBtProfiles={handleClearAllBtProfiles}
              onSetBtProfileHostOs={handleSetBtProfileHostOs}
              onSetUsbHostOs={handleSetUsbHostOs}
              onSetDongleHostOs={handleSetDongleHostOs}
              onBusy={setBtBusy}
              notify={notify}
            />
          )}

          {tab === "trackball" && bundle && (
            <TrackballView
              config={(() => {
                const tb = encoderLive?.trackball ?? null;
                const v = tb ? (trackballDraft ?? {
                  cpiX: tb.cpiX, cpiY: tb.cpiY, scrollMul: tb.scrollMul, scrollDiv: tb.scrollDiv,
                }) : null;
                return {
                  ...bundle.trackball,
                  ...(encoderLive?.automouse ? { automouseEnabled: encoderLive.automouse[1] } : {}),
                  ...(tb && v ? {
                    cpi: tb.sensorCpi, cpiX: v.cpiX, cpiY: v.cpiY,
                    scrollScaleMul: v.scrollMul, scrollScaleDiv: v.scrollDiv,
                  } : {}),
                };
              })()}
              live={encoderLive?.trackball ? {
                sensorCpi: encoderLive.trackball.sensorCpi,
                busy: trackballResetting,
                onChange: handleTrackballLiveChange,
                onReset: handleTrackballLiveReset,
                precision: encoderLive.trackball.precision
                  ? (precisionDraft ?? encoderLive.trackball.precision)
                  : null,
                onPrecisionChange: handleTrackballPrecisionChange,
              } : undefined}
              unavailableText={liveUnavailable(status, !!encoderLive).text}
              onLiveMouse={encoderLive?.automouse ? setLiveMouse : undefined}
              layers={bundle.layers}
              hostOs={status.hostOs}
              hostOsBusy={btBusy}
              dirty={dirty}
              onChange={(trackball) => {
                // 本体で即時反映している項目は、ファイル側の値・未保存フラグを変えない
                const file = bundle.trackball;
                let next = trackball;
                if (encoderLive?.automouse) next = { ...next, automouseEnabled: file.automouseEnabled };
                if (encoderLive?.trackball) {
                  next = {
                    ...next,
                    cpi: file.cpi, cpiX: file.cpiX, cpiY: file.cpiY,
                    scrollScaleMul: file.scrollScaleMul, scrollScaleDiv: file.scrollScaleDiv,
                  };
                }
                setBundle({ ...bundle, trackball: next });
                setDirty(true);
              }}
              onSaveConfig={handleSaveConfig}
              onSetMacInvertScroll={handleSetMacInvertScroll}
            />
          )}

          {tab === "encoder" && bundle && (
            <EncoderView
              layers={bundle.layers}
              macros={bundle.macros}
              encoder={bundle.encoder}
              hostOs={status.hostOs}
              hostOsBusy={btBusy}
              liveAvailable={status.connected && status.encoderLiveAvailable}
              unavailable={liveUnavailable(status, false)}
              liveState={encoderLive}
              liveBusy={encoderLiveBusy}
              dirty={dirty}
              onChangeLayers={(layers) => {
                setBundle({ ...bundle, layers });
                setDirty(true);
                invoke("broadcast_keymap_preview", { layers }).catch(() => {});
              }}
              onChangeEncoder={(encoder) => {
                setBundle({ ...bundle, encoder });
                setDirty(true);
              }}
              onSaveConfig={handleSaveConfig}
              onJumpToPushKey={(layerIdx) => {
                setKeymapFocusReq({ layer: layerIdx, key: 15, seq: Date.now() });
                setTab("keymap");
              }}
              onJumpToFirmware={() => setTab("firmware")}
              onSetMacInvertScroll={handleSetMacInvertScroll}
              doubleClick={layouts.controls}
              onLivePull={handleEncoderLivePull}
              onLivePushLayer={handleEncoderLivePushLayer}
              onLivePushSpeeds={handleEncoderLivePushSpeeds}
              onLiveSave={handleEncoderLiveSave}
              onLiveReset={handleEncoderLiveReset}
            />
          )}

          {tab === "led" && bundle && (
            <LedView
              config={bundle.led}
              dirty={dirty}
              onChange={(led) => {
                setBundle({ ...bundle, led });
                setDirty(true);
              }}
              onSaveConfig={handleSaveConfig}
            />
          )}

          {tab === "widget" && (
            <WidgetView
              settings={settings}
              status={status}
              onUpdateSettings={handleUpdateSettings}
            />
          )}

          {tab === "settings" && (
            <HoldTiming
              key={status.deviceId}
              value={status.connected ? encoderLive?.holdTiming ?? null : null}
              busy={encoderLiveBusy}
              onApply={async (modMs, layerMs, preferHold, save) => {
                const deviceId = status.deviceId;
                setEncoderLiveBusy(true);
                try {
                  const live = await invoke<EncoderLiveState>("set_hold_timing", { modMs, layerMs, preferHold, save });
                  if (deviceIdRef.current !== deviceId) return;
                  setEncoderLive(live);
                  notify(save ? "長押し判定を本体に保存しました" : "長押し判定を反映しました。テスト欄で試してください");
                } catch (error) {
                  notify(String(error));
                  throw error;
                } finally {
                  setEncoderLiveBusy(false);
                }
              }}
            />
          )}
          {tab === "settings" && (
            <SettingsView
              settings={settings}
              onUpdateSettings={handleUpdateSettings}
              appVersion={appVersion}
              updateInfo={updateInfo}
              checkingUpdate={checkingUpdate}
              installingUpdate={installingUpdate}
              onCheckUpdate={handleCheckUpdate}
              onInstallUpdate={handleInstallUpdate}
              onOpenReleasePage={handleOpenReleasePage}
            />
          )}

          {tab === "firmware" && (
            <FirmwareView
              wirelessUpdate={wirelessUpdate}
              status={status}
              settings={settings}
              studioEnabled={bundle?.studioEnabled ?? false}
              sleepEnabled={bundle?.sleepEnabled ?? true}
              dirty={dirty}
              drives={drives}
              artifacts={artifacts}
              buildLogs={buildLogs}
              building={building}
              flashing={flashing}
              onToggleStudio={(studioEnabled) => {
                if (!bundle) return;
                setBundle({ ...bundle, studioEnabled });
                setDirty(true);
              }}
              onToggleSleep={(sleepEnabled) => {
                if (!bundle) return;
                setBundle({ ...bundle, sleepEnabled });
                setDirty(true);
              }}
              onSaveConfig={handleSaveConfig}
              onUpdateSettings={handleUpdateSettings}
              dockerStatus={dockerStatus}
              dockerIssue={dockerIssue}
              onBuild={handleBuild}
              onRefreshDrives={refreshDrivesAndArtifacts}
              onFlash={handleFlash}
              onBusy={setFlashing}
            />
          )}
        </div>
      </main>
      {layouts.editor}

      {toast && (
        <div className="toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
}
