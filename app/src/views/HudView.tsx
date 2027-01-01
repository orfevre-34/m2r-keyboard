import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUpDown, Layers, Radio, RefreshCw, X } from "lucide-react";
import {
  M2R_KEYS,
  describeSensorBinding,
  formatBindingLabel,
  formatBindingSummary,
} from "../data/m2rLayout";
import { alternateBinding, deviceLayout, libraryKey, readLibrary } from "../data/alphabet";
import type {
  EncoderLiveState,
  AppSettings,
  KeyboardStatus,
  KeymapLayer,
  KeymapMacro,
  TrackballConfig,
  ZmkConfigBundle,
} from "../types";

const CANVAS_W = 1360;
const CANVAS_H = 535;
const OPACITY_STORAGE_KEY = "m2r-hud-opacity";

/** ZMK バインディングからレイヤーアクティベート先番号を抽出 */
function extractTargetLayer(binding: string): number | null {
  const parts = binding.trim().split(/\s+/);
  if (
    (parts[0] === "&lt" || parts[0] === "&mo" || parts[0] === "&to" || parts[0] === "&tog" || parts[0] === "&sl") &&
    parts[1] !== undefined
  ) {
    const n = Number(parts[1]);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}

interface GestureGuide {
  title: string;
  trigger: string;
  up: [string, string];
  down: [string, string];
  left: [string, string];
  right: [string, string];
}

const GESTURE_GUIDES: Record<number, GestureGuide> = {
  7: {
    title: "Tab Gesture",
    trigger: "Tab ホールド + ボール",
    up: ["前のタブ", "Ctrl+Shift+Tab"],
    down: ["次のタブ", "Ctrl+Tab"],
    left: ["タブを閉じる", "Ctrl+W"],
    right: ["新規タブ", "Ctrl+T"],
  },
  8: {
    title: "Desk Gesture",
    trigger: "B ホールド + ボール",
    up: ["タスクビュー", "Win+Tab"],
    down: ["ウィンドウ最小化", "Win+↓"],
    left: ["左デスクトップ", "Win+Ctrl+←"],
    right: ["右デスクトップ", "Win+Ctrl+→"],
  },
};

const LAYER_HINTS: Record<number, string> = {
  0: "物理レイヤーキー / 上部タブ / 数字キー (0-8) / 青枠キーのクリックでレイヤー切替（Esc・左ホイール押下で閉じる）",
  1: "記号（右親指 Enter ホールド） — 各種記号・括弧 / 左エンコーダ回転で Alt+Tab ウィンドウスイッチャー（離して確定）",
  3: "ナビゲーション（左親指右端ホールド） — 矢印・タブ移動 / ボール操作でスクロール / 左エンコーダ高速スクロール",
  5: "マウス操作 — J: 左クリック  K: 中クリック  L: 右クリック  M: 戻る  .: 進む",
  6: "スクロール — ボール操作で上下左右スクロール",
  7: "タブジェスチャ（Tab ホールド / カーソル停止） — ↑ 前のタブ  ↓ 次のタブ  ← タブを閉じる  → 新規タブ",
  8: "仮想デスクトップ（B ホールド） — ←→ デスクトップ切替  ↑ タスクビュー  ↓ 最小化",
};

function readStoredOpacity(): number {
  try {
    const v = Number(localStorage.getItem(OPACITY_STORAGE_KEY));
    if (Number.isFinite(v) && v >= 0.5 && v <= 0.96) return v;
  } catch {
    // ストレージ不可時は既定値を使用
  }
  return 0.86;
}

export function HudView() {
  const [layers, setLayers] = useState<KeymapLayer[]>([]);
  const [macros, setMacros] = useState<KeymapMacro[]>([]);
  const [trackball, setTrackball] = useState<TrackballConfig | null>(null);
  const [activeLayer, setActiveLayer] = useState(0);
  const [opacity, setOpacity] = useState<number>(readStoredOpacity);
  const [bleLive, setBleLive] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [alternateDevice, setAlternateDevice] = useState("");
  const [layouts, setLayouts] = useState(readLibrary);
  useEffect(() => {
    function reload(e: StorageEvent) {
      if (e.key === libraryKey) setLayouts(readLibrary());
    }
    window.addEventListener("storage", reload);
    return () => window.removeEventListener("storage", reload);
  }, []);
  const [alphabet, setAlphabet] = useState("");
  function updateStatus(status: KeyboardStatus) {
    setBleLive(status.layerNotifyAvailable);
    setAlternateDevice(status.connected && status.alternateLayout ? status.deviceId : "");
  }

  useEffect(() => {
    setAlphabet("");
    if (!alternateDevice) return;
    let cancelled = false;
    invoke<EncoderLiveState>("encoder_live_read").then(live => {
      if (!cancelled && live.doubleClick?.[0]) setAlphabet(live.doubleClick[1]);
    }).catch(e => console.warn("英字配列を取得できませんでした", e));
    return () => { cancelled = true; };
  }, [alternateDevice]);

  const loadLatest = useCallback(async () => {
    try {
      const [cfg, bundle, st, curLayer] = await Promise.all([
        invoke<AppSettings>("get_settings"),
        invoke<ZmkConfigBundle>("load_zmk_config"),
        invoke<KeyboardStatus>("get_keyboard_status").catch(() => null),
        invoke<number>("get_active_layer").catch(() => 0),
      ]);
      const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
      if (meta) {
        meta.content = cfg.theme === "system" ? "light dark" : cfg.theme;
      }
      setLayers(prev => prev[0]?.studioId !== undefined ? prev : bundle.layers);
      setMacros(bundle.macros ?? []);
      setTrackball(bundle.trackball);
      setLoadError(null);
      if (st) updateStatus(st);
      if (typeof curLayer === "number" && curLayer >= 0 && curLayer < bundle.layers.length) {
        setActiveLayer(curLayer);
      }
    } catch (e) {
      setLoadError(String(e));
    }
  }, []);

  useEffect(() => {
    document.documentElement.classList.add("hud-root");
    document.body.classList.add("hud-root");
    loadLatest();

    const unlistenOpen = listen("hud-opened", () => {
      loadLatest();
    });

    const unlistenLayer = listen<number>("active-layer", (ev) => {
      setBleLive(true);
      setActiveLayer(ev.payload);
    });

    const unlistenStatus = listen<KeyboardStatus>("keyboard-status", (ev) => {
      updateStatus(ev.payload);
    });

    const unlistenKeymap = listen<KeymapLayer[]>("keymap-updated", (ev) => {
      if (Array.isArray(ev.payload) && ev.payload.length > 0) {
        setLayers(ev.payload);
        setLoadError(null);
      }
    });

    const unlistenMacros = listen<KeymapMacro[]>("macros-updated", (ev) => {
      if (Array.isArray(ev.payload)) {
        setMacros(ev.payload);
      }
    });

    const unlistenTrackball = listen<TrackballConfig>("trackball-updated", (ev) => {
      if (ev.payload) {
        setTrackball(ev.payload);
      }
    });

    return () => {
      unlistenOpen.then((f) => f());
      unlistenLayer.then((f) => f());
      unlistenStatus.then((f) => f());
      unlistenKeymap.then((f) => f());
      unlistenMacros.then((f) => f());
      unlistenTrackball.then((f) => f());
    };
  }, [loadLatest]);

  // キーボード操作: Esc で閉じる、0-9 で直接切替、左右矢印/Tab で前後移動
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        invoke("hide_hud").catch(() => {});
        return;
      }
      if (layers.length === 0) return;
      if (e.key >= "0" && e.key <= "9") {
        const idx = Number(e.key);
        if (idx < layers.length) {
          e.preventDefault();
          setActiveLayer(idx);
        }
      } else if (e.key === "ArrowRight" || (e.key === "Tab" && !e.shiftKey)) {
        e.preventDefault();
        setActiveLayer((prev) => (prev + 1) % layers.length);
      } else if (e.key === "ArrowLeft" || (e.key === "Tab" && e.shiftKey)) {
        e.preventDefault();
        setActiveLayer((prev) => (prev - 1 + layers.length) % layers.length);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [layers.length]);

  const handleOpacityChange = (next: number) => {
    setOpacity(next);
    try {
      localStorage.setItem(OPACITY_STORAGE_KEY, String(next));
    } catch {
      // ignore
    }
  };

  // Base (Layer 0) の各キーがどのレイヤーをアクティベートするかのマップ
  const baseActivators = useMemo(() => {
    const map = new Map<number, number>();
    const base = layers[0];
    if (!base) return map;
    base.bindings.forEach((b, idx) => {
      const target = extractTargetLayer(b);
      if (target !== null && target > 0) {
        map.set(idx, target);
      }
    });
    return map;
  }, [layers]);

  const safeIdx = Math.min(activeLayer, Math.max(0, layers.length - 1));
  const currentLayer = layers[safeIdx];
  const encoderDesc = currentLayer
    ? describeSensorBinding(currentLayer.sensorBindings)
    : null;
  const layerId = currentLayer?.studioId ?? safeIdx;
  const isScrollLayer = trackball ? trackball.scrollLayers.includes(layerId) : layerId === 6;
  const activeGesture = trackball?.gestures.find((g) => g.layers.includes(layerId)) ?? null;
  const fallbackGuide = GESTURE_GUIDES[layerId];
  const gestureGuide: GestureGuide | undefined = activeGesture
    ? {
        title: fallbackGuide?.title ?? (currentLayer?.displayName || activeGesture.id),
        trigger: fallbackGuide?.trigger ?? `Layer ${safeIdx} + ボール`,
        up: [fallbackGuide?.up[0] ?? "上ストローク", formatBindingSummary(activeGesture.up)],
        down: [fallbackGuide?.down[0] ?? "下ストローク", formatBindingSummary(activeGesture.down)],
        left: [fallbackGuide?.left[0] ?? "左ストローク", formatBindingSummary(activeGesture.left)],
        right: [fallbackGuide?.right[0] ?? "右ストローク", formatBindingSummary(activeGesture.right)],
      }
    : fallbackGuide;

  const handleKeyClick = (keyIndex: number) => {
    if (!currentLayer) return;
    const raw = currentLayer.bindings[keyIndex] ?? "&trans";
    const curTarget = extractTargetLayer(raw);
    const baseTarget = baseActivators.get(keyIndex) ?? null;

    // 1. 現在表示中レイヤーの元トリガーキーを再クリック -> Base へ戻る
    if (safeIdx > 0 && baseTarget === safeIdx) {
      setActiveLayer(0);
      return;
    }

    // 2. 現レイヤー自身のバインディングがレイヤー切替を持つ場合
    if (curTarget !== null && curTarget < layers.length) {
      setActiveLayer((prev) => (prev === curTarget ? 0 : curTarget));
      return;
    }

    // 3. Base 表示中、または &trans で透過されている位置のみ Base のアクティベート先へ遷移
    const isTrans = raw.trim() === "&trans";
    if ((safeIdx === 0 || isTrans) && baseTarget !== null && baseTarget < layers.length) {
      setActiveLayer(baseTarget);
    }
  };

  const hintText =
    LAYER_HINTS[layerId] ??
    `Layer ${safeIdx} (${currentLayer?.displayName ?? ""}) 表示中 — タブまたは青キー再クリックで Base へ戻ります`;

  return (
    <div
      className="hud-frame"
      style={{ ["--hud-alpha" as string]: opacity }}
      role="region"
      aria-label="M2R 透過キーマップ HUD"
    >
      {/* ドラッグ移動可能なコンパクトヘッダー（要素数が固定でズレない） */}
      <div className="hud-header" data-tauri-drag-region>
        <div className="hud-header-left" data-tauri-drag-region>
          <span className="hud-brand" data-tauri-drag-region>
            M2R
          </span>
          <span className="hud-layer-pill" data-tauri-drag-region>
            <Layers size={14} strokeWidth={1.5} />
            {safeIdx}: {currentLayer?.displayName ?? "Base"}
          </span>
          {alphabet && <span className="hud-layer-pill layout-name" data-tauri-drag-region>
            {deviceLayout(layouts, alphabet).name}
          </span>}
          {encoderDesc && (
            <span
              className={`hud-enc-pill${encoderDesc.mode === 3 ? " accent" : ""}`}
              data-tauri-drag-region
              title={`↑ 上回し: ${encoderDesc.cwLabel} / ↓ 下回し: ${encoderDesc.ccwLabel}`}
            >
              <ArrowUpDown size={12} strokeWidth={1.5} />
              {encoderDesc.shortLabel}
            </span>
          )}
          {bleLive && (
            <span className="hud-ble-pill" data-tauri-drag-region>
              <Radio size={12} strokeWidth={1.5} /> レイヤー連動中
            </span>
          )}
        </div>

        <div className="hud-header-right">
          <label className="hud-opacity-ctrl">
            <span>透過</span>
            <input
              type="range"
              min={0.5}
              max={0.96}
              step={0.02}
              value={opacity}
              onChange={(e) => handleOpacityChange(Number(e.target.value))}
              aria-label="HUD 不透明度"
            />
          </label>
          <button
            type="button"
            className="hud-close-btn"
            aria-label="HUD を閉じる"
            onClick={() => invoke("hide_hud").catch(() => {})}
          >
            <X size={14} strokeWidth={1.5} />
          </button>
        </div>
      </div>

      {/* 常設全レイヤータブバー（クリック・物理キー・数字キーのどれでも即切替） */}
      {layers.length > 0 && (
        <div className="hud-layer-strip" role="tablist" aria-label="HUD レイヤー切替">
          {layers.map((l, idx) => (
            <button
              key={l.id + idx}
              type="button"
              role="tab"
              aria-selected={idx === safeIdx}
              className={`hud-layer-tab${idx === safeIdx ? " active" : ""}`}
              onClick={() => setActiveLayer(idx)}
            >
              {idx}: {l.displayName}
            </button>
          ))}
        </div>
      )}

      {/* M2R 実寸物理キーマップ */}
      <div className="hud-map-wrap">
        {loadError && layers.length === 0 ? (
          <div className="hud-error-box">
            <span className="row-title">キーマップを読み込めませんでした</span>
            <span className="row-desc">{loadError}</span>
            <button type="button" className="btn btn-sm btn-primary" onClick={loadLatest}>
              <RefreshCw size={14} strokeWidth={1.5} /> 再読み込み
            </button>
          </div>
        ) : (
          <div className="hud-kb-stage">
            {M2R_KEYS.map((k) => {
              const raw = currentLayer?.bindings[k.index] ?? "&trans";
              const isTrans = raw.trim() === "&trans" || raw.trim() === "&none";
              const baseTarget = baseActivators.get(k.index) ?? null;
              const curTarget = extractTargetLayer(raw);
              const isActiveTrigger = safeIdx > 0 && baseTarget === safeIdx;
              const fallbackTarget = safeIdx === 0 || raw.trim() === "&trans" ? baseTarget : null;
              const clickTarget = curTarget ?? fallbackTarget;
              const isClickableActivator =
                !isActiveTrigger && clickTarget !== null && clickTarget < layers.length;

              const source = isActiveTrigger ? layers[0]?.bindings[k.index] ?? raw : raw;
              const displayRaw = alphabet && (safeIdx === 0 || isActiveTrigger) && k.index !== 15
                ? alternateBinding(source, alphabet) : source;
              const { main, hold, sub } = formatBindingLabel(displayRaw, macros);
              const mainText = isTrans && !isActiveTrigger ? "·" : main;
              const isSingle = [...mainText].length === 1;
              const mainClass = isSingle
                ? !hold && !sub
                  ? "kb-key-main single-solo"
                  : "kb-key-main single"
                : "kb-key-main";

              const leftPct = (k.x / CANVAS_W) * 100;
              const topPct = (k.y / CANVAS_H) * 100;
              const wPct = ((k.w - 8) / CANVAS_W) * 100;
              const hPct = ((k.h - 8) / CANVAS_H) * 100;

              return (
                <button
                  key={k.index}
                  type="button"
                  className={[
                    "hud-key",
                    k.isEncoder ? "encoder" : "",
                    isActiveTrigger ? "active-trigger" : "",
                    isClickableActivator ? "activator" : "",
                    safeIdx > 0 && isTrans && !isActiveTrigger ? "dimmed" : "",
                  ]
                    .filter(Boolean)
                    .join(" ")}
                  style={{
                    left: `${leftPct}%`,
                    top: `${topPct}%`,
                    width: `${wPct}%`,
                    height: `${hPct}%`,
                    transform: k.rot !== 0 ? `rotate(${k.rot}deg)` : undefined,
                  }}
                  onClick={() => handleKeyClick(k.index)}
                  title={
                    isActiveTrigger
                      ? "クリックで Base へ戻る"
                      : isClickableActivator
                      ? `クリックで Layer ${clickTarget} (${layers[clickTarget!]?.displayName ?? ""}) を表示`
                      : `${formatBindingSummary(displayRaw, macros)} (${displayRaw})`
                  }
                >
                  {sub && <span className="kb-key-sub">{sub}</span>}
                  <span className={mainClass}>{mainText}</span>
                  {hold && <span className="kb-key-hold">{hold}</span>}
                </button>
              );
            })}

            <div
              className="kb-trackball"
              aria-hidden="true"
              style={{
                left: `${(960 / CANVAS_W) * 100}%`,
                top: `${(332 / CANVAS_H) * 100}%`,
                width: `${(188 / CANVAS_W) * 100}%`,
                height: `${(188 / CANVAS_H) * 100}%`,
                opacity: isScrollLayer || gestureGuide || layerId === 5 ? 1 : 0.72,
              }}
            >
              {isScrollLayer ? "SCROLL" : gestureGuide ? "GEST" : "TB"}
            </div>
          </div>
        )}

        {/* Layer 7 / 8 トラックボール 4 方向ジェスチャガイド */}
        {gestureGuide && (
          <div className="hud-gesture-overlay" aria-label={gestureGuide.title}>
            <div className="hud-gesture-card">
              <div />
              <div className="hud-gesture-cell">
                <strong>↑ {gestureGuide.up[0]}</strong>
                <span>{gestureGuide.up[1]}</span>
              </div>
              <div />
              <div className="hud-gesture-cell">
                <strong>← {gestureGuide.left[0]}</strong>
                <span>{gestureGuide.left[1]}</span>
              </div>
              <div className="hud-gesture-center">
                <span>{gestureGuide.title}</span>
                <span className="row-desc">{gestureGuide.trigger}</span>
              </div>
              <div className="hud-gesture-cell">
                <strong>→ {gestureGuide.right[0]}</strong>
                <span>{gestureGuide.right[1]}</span>
              </div>
              <div />
              <div className="hud-gesture-cell">
                <strong>↓ {gestureGuide.down[0]}</strong>
                <span>{gestureGuide.down[1]}</span>
              </div>
              <div />
            </div>
          </div>
        )}
      </div>

      {/* フッターヒント */}
      <div className="hud-footer">{hintText}</div>
    </div>
  );
}
