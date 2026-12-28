import { useEffect, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  Download,
  Keyboard,
  Laptop,
  Radio,
  RotateCcw,
  Save,
} from "lucide-react";
import {
  ENCODER_CUSTOM_KEY_PRESETS,
  ENCODER_MODE_DEFS,
  buildSensorBinding,
  describeSensorBinding,
  formatBindingSummary,
  parseSensorBinding,
} from "../data/m2rLayout";
import type {
  EncoderConfig,
  EncoderLiveState,
  HostOsState,
  KeymapLayer,
  KeymapMacro,
} from "../types";

const ENCODER_PUSH_KEY_INDEX = 15;

interface EncoderViewProps {
  layers: KeymapLayer[];
  macros: KeymapMacro[];
  encoder: EncoderConfig;
  hostOs: HostOsState;
  hostOsBusy: boolean;
  liveAvailable: boolean;
  /** ライブ制御を使えない理由 */
  unavailable: { text: string; outdated: boolean };
  liveState: EncoderLiveState | null;
  liveBusy: boolean;
  dirty: boolean;
  onChangeLayers: (next: KeymapLayer[]) => void;
  onChangeEncoder: (next: EncoderConfig) => void;
  onSaveConfig: () => void;
  onJumpToPushKey: (layerIdx: number) => void;
  onJumpToFirmware: () => void;
  onSetMacInvertScroll: (enabled: boolean) => void;
  onLivePull: () => void;
  onLivePushLayer: (layerIdx: number, sensorBindings: string) => void;
  onLivePushSpeeds: (scrollNormal: number, scrollFast: number) => void;
  onLiveSave: () => void;
  onLiveReset: () => void;
}

type CustomSlot = "up" | "down";

export function EncoderView({
  layers,
  macros,
  encoder,
  hostOs,
  hostOsBusy,
  liveAvailable,
  unavailable,
  liveState,
  liveBusy,
  dirty,
  onChangeLayers,
  onChangeEncoder,
  onSaveConfig,
  onJumpToPushKey,
  onJumpToFirmware,
  onSetMacInvertScroll,
  onLivePull,
  onLivePushLayer,
  onLivePushSpeeds,
  onLiveSave,
  onLiveReset,
}: EncoderViewProps) {
  // 既定で Layer 1 (Sym / ウィンドウスイッチャー) があればそれ、無ければ Layer 0 を選択
  const [selectedLayer, setSelectedLayer] = useState(layers.length > 1 ? 1 : 0);
  const [liveSync, setLiveSync] = useState(true);
  const [customSlot, setCustomSlot] = useState<CustomSlot>("up");
  const speedTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (speedTimerRef.current !== null) {
        window.clearTimeout(speedTimerRef.current);
      }
    };
  }, []);

  const activeOs: "windows" | "macos" =
    hostOs.available && hostOs.activeOs === "macos" ? "macos" : "windows";
  const safeIdx = Math.min(selectedLayer, Math.max(0, layers.length - 1));
  const layer = layers[safeIdx];
  const rawSensor = layer?.sensorBindings ?? "&scroll_up_down";
  const parsed = parseSensorBinding(rawSensor);
  const desc = describeSensorBinding(rawSensor, activeOs);
  const modeDef = ENCODER_MODE_DEFS.find((d) => d.id === parsed.mode);

  const pushBinding = layer?.bindings[ENCODER_PUSH_KEY_INDEX] ?? "&trans";
  const effectivePushBinding =
    safeIdx > 0 && pushBinding.trim() === "&trans"
      ? layers[0]?.bindings[ENCODER_PUSH_KEY_INDEX] ?? "&trans"
      : pushBinding;
  const pushInherited = safeIdx > 0 && pushBinding.trim() === "&trans";

  const applyLayerSensor = (layerIdx: number, nextSensor: string) => {
    const nextLayers = layers.map((l, i) =>
      i === layerIdx ? { ...l, sensorBindings: nextSensor } : l
    );
    onChangeLayers(nextLayers);
    if (liveAvailable && liveSync) {
      onLivePushLayer(layerIdx, nextSensor);
    }
  };

  const handleModeChange = (layerIdx: number, modeId: number) => {
    const cur = parseSensorBinding(layers[layerIdx]?.sensorBindings ?? "");
    const nextCode = buildSensorBinding(
      modeId,
      modeId === 12 ? false : cur.invert,
      cur.cwKey || "UP",
      cur.ccwKey || "DOWN"
    );
    applyLayerSensor(layerIdx, nextCode);
  };

  const handleToggleInvert = (layerIdx: number) => {
    const cur = parseSensorBinding(layers[layerIdx]?.sensorBindings ?? "");
    if (cur.mode === 12) return;
    if (cur.mode === 13) {
      const nextCode = buildSensorBinding(13, false, cur.ccwKey || "DOWN", cur.cwKey || "UP");
      applyLayerSensor(layerIdx, nextCode);
      return;
    }
    const nextCode = buildSensorBinding(cur.mode, !cur.invert);
    applyLayerSensor(layerIdx, nextCode);
  };

  const handleCustomKeyChange = (slot: CustomSlot, keyCode: string) => {
    const upKey = slot === "up" ? keyCode : parsed.cwKey || "UP";
    const downKey = slot === "down" ? keyCode : parsed.ccwKey || "DOWN";
    applyLayerSensor(safeIdx, buildSensorBinding(13, false, upKey, downKey));
  };

  const scheduleSpeedPush = (norm: number, fast: number) => {
    if (!liveAvailable || !liveSync) return;
    if (speedTimerRef.current !== null) {
      window.clearTimeout(speedTimerRef.current);
    }
    speedTimerRef.current = window.setTimeout(() => {
      onLivePushSpeeds(norm, fast);
    }, 180);
  };

  const handleSpeedChange = (nextNormal: number, nextFast: number) => {
    onChangeEncoder({ scrollNormal: nextNormal, scrollFast: nextFast });
    scheduleSpeedPush(nextNormal, nextFast);
  };

  const liveLayerInfo = liveState?.layers[layer?.studioId ?? safeIdx];
  const hasLiveOverride = liveLayerInfo !== undefined && liveLayerInfo.mode !== 0;

  return (
    <div className="stage-col" style={{ gap: 16 }}>
      {/* 上部ツールバー: ライブ制御ステータス & 保存アクション */}
      <div className="km-toolbar">
        <div className="row-control" style={{ gap: 8 }}>
          {liveAvailable ? (
            <>
              <span className="status-chip">
                <span className="status-dot online" aria-hidden="true" />
                ライブ有効
              </span>
              {hostOs.available && (
                <span className="status-chip">
                  <Laptop size={14} strokeWidth={1.5} />
                  {activeOs === "macos" ? "macOS" : "Windows"}
                </span>
              )}
              {liveState?.dirty && (
                <span className="badge badge-warn">本体未保存 (RAM)</span>
              )}
              <label className="enc-live-toggle">
                <input
                  type="checkbox"
                  checked={liveSync}
                  onChange={(e) => setLiveSync(e.target.checked)}
                />
                <span>操作時に即反映</span>
              </label>
            </>
          ) : (
            <span className="status-chip">
              <Radio size={14} strokeWidth={1.5} />
              オフライン編集
            </span>
          )}
        </div>

        <div className="km-actions">
          {liveAvailable && (
            <>
              <button
                type="button"
                className="btn btn-sm"
                onClick={onLivePull}
                disabled={liveBusy}
                title="キーボード本体の現在設定を画面へ読み込みます"
              >
                <Download size={14} strokeWidth={1.5} /> 本体から読込
              </button>
              <button
                type="button"
                className="btn btn-sm"
                onClick={onLiveReset}
                disabled={liveBusy}
                title="本体側のライブ上書きをクリアして m2r.keymap の既定動作へ戻します"
              >
                <RotateCcw size={14} strokeWidth={1.5} /> リセット
              </button>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                onClick={onLiveSave}
                disabled={liveBusy}
                title="全レイヤーの現在の設定をキーボード本体の不揮発メモリ (NVS) へ保存します"
              >
                <Save size={14} strokeWidth={1.5} /> 本体へ保存
              </button>
            </>
          )}
          <button
            type="button"
            className={`btn btn-sm${dirty && !liveAvailable ? " btn-primary" : ""}`}
            onClick={onSaveConfig}
          >
            <Save size={14} strokeWidth={1.5} /> keymap へ保存
          </button>
        </div>
      </div>

      {!liveAvailable && (
        <div className="notice-inline" style={{ justifyContent: "space-between" }}>
          <span>
            {unavailable.text}ここでの編集は m2r.keymap へ保存できます。
          </span>
          {unavailable.outdated && (
            <button type="button" className="btn btn-sm" onClick={onJumpToFirmware}>
              ビルド &amp; 書込へ
            </button>
          )}
        </div>
      )}

      {/* 中段: 左に全レイヤー一覧、右に CKW12 水平ホイールプレビュー & 詳細編集 */}
      <div className="two-col-enc">
        {/* 左: 全レイヤー一覧 */}
        <div className="stage stage-col">
          <div className="row-label" style={{ flex: "none" }}>
            <span className="row-title">レイヤー別・ホイール動作 (CKW12)</span>
            <span className="row-desc">
              各レイヤーで左の水平エンコーダーホイールを上下に転がしたときの動作を設定します
            </span>
          </div>

          <div className="enc-layer-table" role="listbox" aria-label="レイヤー別エンコーダー設定">
            {layers.map((l, idx) => {
              const lp = parseSensorBinding(l.sensorBindings);
              const ld = describeSensorBinding(l.sensorBindings, activeOs);
              const isSelected = idx === safeIdx;
              const rowLive = liveState?.layers[l.studioId ?? idx];
              const isLiveOverridden = rowLive !== undefined && rowLive.mode !== 0;

              return (
                <div
                  key={l.id + idx}
                  role="option"
                  aria-selected={isSelected}
                  tabIndex={0}
                  className={`enc-layer-item${isSelected ? " active" : ""}`}
                  onClick={() => setSelectedLayer(idx)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setSelectedLayer(idx);
                    }
                  }}
                >
                  <div className="enc-layer-meta">
                    <span className="enc-layer-badge tabular">{idx}</span>
                    <div className="enc-layer-text">
                      <span className="enc-layer-title">
                        <span>{l.displayName}</span>
                        {isLiveOverridden && (
                          <span
                            className="status-dot online"
                            title="本体ライブ上書き中"
                            aria-label="本体ライブ上書き中"
                          />
                        )}
                      </span>
                      <span className="enc-layer-sub">
                        ↑ {ld.cwLabel} / ↓ {ld.ccwLabel}
                      </span>
                    </div>
                  </div>

                  <div
                    className="enc-layer-controls"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <select
                      className="select input-sm enc-mode-select"
                      aria-label={`Layer ${idx} (${l.displayName}) のエンコーダー動作`}
                      value={lp.mode}
                      onChange={(e) => {
                        setSelectedLayer(idx);
                        handleModeChange(idx, Number(e.target.value));
                      }}
                    >
                      {ENCODER_MODE_DEFS.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.label}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className={`btn btn-sm btn-icon${lp.invert ? " btn-accent" : ""}`}
                      disabled={lp.mode === 12}
                      title="上下方向を反転 (↑ ↔ ↓)"
                      aria-label={`Layer ${idx} の回転方向を反転`}
                      aria-pressed={lp.invert}
                      onClick={() => {
                        setSelectedLayer(idx);
                        handleToggleInvert(idx);
                      }}
                    >
                      <ArrowUpDown size={14} strokeWidth={1.5} />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* 右: 選択レイヤーの CKW12 水平ホイールプレビュー & 詳細設定 */}
        {layer && (
          <div className="stage stage-col">
            <div className="enc-detail-head">
              <div className="row-label">
                <span className="row-title">
                  Layer {safeIdx}: {layer.displayName}
                </span>
                <span className="row-desc">{modeDef?.desc ?? "カスタム ZMK バインディング"}</span>
              </div>
              {hasLiveOverride && (
                <span className="status-chip" style={{ height: 24 }}>
                  <span className="status-dot online" aria-hidden="true" />
                  ライブ反映中
                </span>
              )}
            </div>

            {/* CKW12 水平ロータリーホイール SVG プレビュー（1U ハウジング + 縦ローラー + プッシュ） */}
            <div className="enc-wheel-stage">
              <div className="enc-wheel-visual">
                <svg viewBox="0 0 116 156" className="enc-wheel-svg" aria-hidden="true">
                  {/* 上回転インジケータ */}
                  <line
                    x1="58"
                    y1="28"
                    x2="58"
                    y2="8"
                    stroke="var(--accent)"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                  />
                  <polygon points="51,14 58,4 65,14" fill="var(--accent)" />

                  {/* 1U ハウジング (CKW12) */}
                  <rect
                    x="18"
                    y="32"
                    width="80"
                    height="92"
                    rx="12"
                    fill="var(--surface)"
                    stroke="var(--border-strong)"
                    strokeWidth="1.75"
                  />
                  {/* ホイール溝スロット */}
                  <rect
                    x="37"
                    y="40"
                    width="42"
                    height="76"
                    rx="9"
                    fill="var(--surface-subtle)"
                    stroke="var(--border)"
                    strokeWidth="1.25"
                  />
                  {/* ローラーホイール本体（水平軸・縦転がし） */}
                  <rect
                    x="42"
                    y="44"
                    width="32"
                    height="68"
                    rx="7"
                    fill="var(--surface)"
                    stroke="var(--border-strong)"
                    strokeWidth="1.5"
                  />
                  {/* ローレット（横溝） */}
                  {[54, 62, 70, 78, 86, 94, 102].map((y) => (
                    <line
                      key={y}
                      x1="46"
                      y1={y}
                      x2="70"
                      y2={y}
                      stroke="var(--ink-muted)"
                      strokeWidth="1.5"
                      strokeLinecap="round"
                      opacity={y === 78 ? 0.9 : 0.45}
                    />
                  ))}

                  {/* 下回転インジケータ */}
                  <line
                    x1="58"
                    y1="128"
                    x2="58"
                    y2="148"
                    stroke="var(--status-green)"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                  />
                  <polygon points="51,142 58,152 65,142" fill="var(--status-green)" />
                </svg>
              </div>

              <div className="enc-wheel-callouts">
                <div className="enc-wheel-row up">
                  <span className="enc-dir-tag">
                    <ArrowUp size={14} strokeWidth={1.5} /> 上回し（奥へ）
                  </span>
                  <strong className="enc-dir-action">{desc.cwLabel}</strong>
                </div>

                <div className="enc-wheel-row push">
                  <div className="enc-push-inline">
                    <span className="enc-dir-tag">押し込み</span>
                    <strong className="enc-dir-action">
                      {formatBindingSummary(effectivePushBinding, macros)}
                      {pushInherited ? " (Base 継承)" : ""}
                    </strong>
                  </div>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onJumpToPushKey(safeIdx)}
                  >
                    <Keyboard size={14} strokeWidth={1.5} /> 編集
                  </button>
                </div>

                <div className="enc-wheel-row down">
                  <span className="enc-dir-tag">
                    <ArrowDown size={14} strokeWidth={1.5} /> 下回し（手前へ）
                  </span>
                  <strong className="enc-dir-action">{desc.ccwLabel}</strong>
                </div>
              </div>
            </div>

            {/* ウィンドウスイッチャー専用ガイド */}
            {parsed.mode === 3 && (
              <div className="enc-switcher-guide">
                <span className="row-title">
                  {activeOs === "macos"
                    ? "Cmd 保持型アプリスイッチャー動作（macOS モード）"
                    : "Alt 保持型ウィンドウスイッチャー動作（Windows / macOS 自動切替）"}
                </span>
                <p className="row-desc" style={{ margin: 0 }}>
                  Layer {safeIdx}（{layer.displayName}）を押したままホイールを上下に回すと、Windows
                  では <strong>Alt</strong>、macOS では <strong>Cmd</strong>{" "}
                  を押下状態に保ったまま <strong>Tab / Shift+Tab</strong>{" "}
                  でウィンドウを巡回し、レイヤーキーを離した瞬間に確定します。ホイールを回さずに記号キーだけ打った場合は修飾キーは押されません。
                  {safeIdx === 0 &&
                    "（Base レイヤー設定時は回転停止 1.2 秒後に自動で解放します）"}
                </p>
              </div>
            )}

            {/* 方向反転トグル */}
            {parsed.mode !== 12 && (
              <div className="section-row">
                <div className="row-label">
                  <span className="row-title">回転方向を反転（上 ↔ 下）</span>
                  <span className="row-desc">
                    上回し（奥へ）と下回し（手前へ）の割り当てを入れ替えます
                  </span>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={parsed.invert}
                  aria-label="回転方向を反転"
                  className="toggle"
                  onClick={() => handleToggleInvert(safeIdx)}
                />
              </div>
            )}

            {/* カスタム 上 / 下 ピッカー */}
            {parsed.mode === 13 && (
              <div className="enc-custom-box">
                <div className="enc-custom-slots">
                  <div
                    role="button"
                    tabIndex={0}
                    className={`slot-box${customSlot === "up" ? " active" : ""}`}
                    onClick={() => setCustomSlot("up")}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") setCustomSlot("up");
                    }}
                  >
                    <span className="slot-label">↑ 上回し（奥へ）</span>
                    <input
                      className="input input-sm mono"
                      aria-label="上回しキーコード"
                      value={parsed.cwKey}
                      placeholder="LC(TAB)"
                      onClick={(e) => e.stopPropagation()}
                      onFocus={() => setCustomSlot("up")}
                      onChange={(e) => handleCustomKeyChange("up", e.target.value)}
                    />
                  </div>
                  <div
                    role="button"
                    tabIndex={0}
                    className={`slot-box${customSlot === "down" ? " active" : ""}`}
                    onClick={() => setCustomSlot("down")}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") setCustomSlot("down");
                    }}
                  >
                    <span className="slot-label">↓ 下回し（手前へ）</span>
                    <input
                      className="input input-sm mono"
                      aria-label="下回しキーコード"
                      value={parsed.ccwKey}
                      placeholder="LC(LS(TAB))"
                      onClick={(e) => e.stopPropagation()}
                      onFocus={() => setCustomSlot("down")}
                      onChange={(e) => handleCustomKeyChange("down", e.target.value)}
                    />
                  </div>
                </div>

                <div className="row-desc">
                  クイック割り当て（{customSlot === "up" ? "↑ 上回し" : "↓ 下回し"} へ入力）
                </div>
                <div className="picker-grid">
                  {ENCODER_CUSTOM_KEY_PRESETS.map((p) => (
                    <button
                      key={p.key}
                      type="button"
                      className="picker-chip"
                      onClick={() => handleCustomKeyChange(customSlot, p.key)}
                    >
                      {p.label}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {/* 生 ZMK sensor-bindings 式 */}
            <div className="section-row stack-row">
              <label htmlFor="enc-raw-binding" className="row-label">
                <span className="row-title">ZMK sensor-bindings 式</span>
                <span className="row-desc">
                  m2r.keymap の Layer {safeIdx} に書き込まれる式（直接編集可）
                </span>
              </label>
              <input
                id="enc-raw-binding"
                className="input input-sm mono"
                style={{ width: "100%" }}
                value={rawSensor}
                onChange={(e) => applyLayerSensor(safeIdx, e.target.value)}
              />
            </div>
          </div>
        )}
      </div>

      {/* 下段: スクロール速度コントロール */}
      <div className="stage">
        <div className="stat-pair" style={{ gap: 24 }}>
          <div className="section-row wrap-row" style={{ borderBottom: "none", padding: 0 }}>
            <div className="row-label">
              <label htmlFor="enc-view-scroll-normal" className="row-title">
                通常スクロール速度
              </label>
              <span className="row-desc">
                通常スクロール時の 1 ノッチ移動量（ZMK_POINTING_DEFAULT_SCRL_VAL）
              </span>
            </div>
            <div className="slider-control">
              <input
                id="enc-view-scroll-normal"
                type="range"
                min={20}
                max={400}
                step={10}
                value={encoder.scrollNormal}
                aria-valuetext={`通常スクロール ${encoder.scrollNormal}`}
                onChange={(e) => handleSpeedChange(Number(e.target.value), encoder.scrollFast)}
              />
              <output htmlFor="enc-view-scroll-normal" className="slider-val">
                {encoder.scrollNormal}
              </output>
            </div>
          </div>

          <div className="section-row wrap-row" style={{ borderBottom: "none", padding: 0 }}>
            <div className="row-label">
              <label htmlFor="enc-view-scroll-fast" className="row-title">
                高速スクロール速度
              </label>
              <span className="row-desc">
                高速スクロール時の移動量（通常比 ×
                {(encoder.scrollFast / Math.max(1, encoder.scrollNormal)).toFixed(1)}）
              </span>
            </div>
            <div className="slider-control">
              <input
                id="enc-view-scroll-fast"
                type="range"
                min={50}
                max={600}
                step={10}
                value={encoder.scrollFast}
                aria-valuetext={`高速スクロール ${encoder.scrollFast}`}
                onChange={(e) => handleSpeedChange(encoder.scrollNormal, Number(e.target.value))}
              />
              <output htmlFor="enc-view-scroll-fast" className="slider-val">
                {encoder.scrollFast}
              </output>
            </div>
          </div>
        </div>

        {hostOs.available && (
          <div className="section-row" style={{ marginTop: 14, paddingBottom: 0, borderBottom: "none" }}>
            <div className="row-label">
              <span className="row-title">macOS 時はスクロール方向を自動反転（本体ライブ設定）</span>
              <span className="row-desc">
                macOS 接続時のみエンコーダーとトラックボール両方のスクロール方向を自動で逆にします
              </span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={hostOs.macInvertScroll}
              aria-label="macOS 時はスクロール方向を自動反転"
              className="toggle"
              disabled={hostOsBusy}
              onClick={() => onSetMacInvertScroll(!hostOs.macInvertScroll)}
            />
          </div>
        )}
      </div>
    </div>
  );
}
