import { useEffect, useState } from "react";
import { Save } from "lucide-react";
import { GestureKeys } from "../components/GestureKeys";
import { LayerSelect } from "../components/LayerSelect";
import type { TrackballValues } from "../trackballLiveSender";
import {
  IDLE_CAP_MS,
  maskToLayerIds,
  PRECISION_PERCENT_MAX,
  PRECISION_PERCENT_MIN,
  PRECISION_PERCENT_STEP,
  precisionBlockReason,
  sanitizePrecisionMask,
  togglePrecisionLayer,
  type PrecisionContext,
} from "../trackballPrecision";
import type {
  HostOsState,
  KeymapLayer,
  TrackballConfig,
  TrackballGestureConfig,
  TrackballPrecision,
} from "../types";

/** 本体へ即時反映するとき (ライブ変更に対応したファームウェア) の接続情報 */
export interface TrackballLiveControl {
  sensorCpi: number;
  /** 既定値へ戻している間は操作を止める */
  busy: boolean;
  onChange: (values: TrackballValues) => void;
  onReset: () => void;
  /** 精密モード・動き出しの速さ。null は旧ファームウェア (欄を無効にする) */
  precision: TrackballPrecision | null;
  /** 変えた項目だけを渡す。倍率・レイヤーのどちらかを渡すと、両方を本体へ送る */
  onPrecisionChange: (patch: Partial<TrackballPrecision>) => void;
}

interface TrackballViewProps {
  config: TrackballConfig;
  live?: TrackballLiveControl;
  /** 精密モードと動き出しの速さを変えられない理由 */
  unavailableText: string;
  onLiveMouse?: (enabled: boolean) => void;
  layers: KeymapLayer[];
  hostOs: HostOsState;
  hostOsBusy: boolean;
  onChange: (next: TrackballConfig) => void;
  onSaveConfig: () => void;
  onSetMacInvertScroll: (enabled: boolean) => void;
  dirty: boolean;
}

// 遅い -> 速い の順で並べたボールスクロールスケーラー段階 (mul / div)
const SCROLL_SPEED_STEPS: readonly [number, number][] = [
  [1, 24],
  [1, 20],
  [1, 16],
  [1, 14],
  [1, 12],
  [1, 10],
  [1, 8],
  [1, 6],
  [1, 5],
  [1, 4],
  [1, 3],
  [1, 2],
  [1, 1],
];

const GESTURE_TITLES: Record<string, string> = {
  gesture_tab: "タブ操作ジェスチャ",
  gesture_desk: "仮想デスクトップジェスチャ",
};

/** 目標の水平/垂直 CPI から、センサー本体に設定する CPI (200 刻み) を計算 */
function sensorCpiFor(cpiX: number, cpiY: number) {
  return Math.min(3200, Math.max(200, Math.ceil(Math.max(cpiX, cpiY) / 200) * 200));
}

/**
 * センサーの生の移動量から、カーソルの移動方向 (右と下が正) を計算する。
 * M2R の取り付け向きでは、右に転がすと生の値が +X、上に転がすと +Y になる。
 * このため、上下を反転 (invert-y) した状態で上に転がすとカーソルが上に動く。
 */
function mapVector(dx: number, dy: number, cfg: TrackballConfig): [number, number] {
  let x = cfg.swapXy ? dy : dx;
  let y = cfg.swapXy ? dx : dy;
  if (cfg.invertX) x = -x;
  if (cfg.invertY) y = -y;
  return [x, y];
}

function dirLabel(x: number, y: number): string {
  if (x === 0 && y < 0) return "上 ↑";
  if (x === 0 && y > 0) return "下 ↓";
  if (x > 0 && y === 0) return "右 →";
  if (x < 0 && y === 0) return "左 ←";
  return `${x},${y}`;
}

function closestScrollStepIndex(mul: number, div: number): number {
  const ratio = mul / Math.max(1, div);
  let bestIdx = 4; // 既定 1/12
  let bestDiff = Infinity;
  SCROLL_SPEED_STEPS.forEach(([m, d], idx) => {
    const diff = Math.abs(m / d - ratio);
    if (diff < bestDiff) {
      bestDiff = diff;
      bestIdx = idx;
    }
  });
  return bestIdx;
}

function toggleLayerInList(list: number[], layerIdx: number): number[] {
  if (list.includes(layerIdx)) {
    return list.filter((n) => n !== layerIdx);
  }
  return [...list, layerIdx].sort((a, b) => a - b);
}

export function TrackballView({
  config,
  live,
  unavailableText,
  onLiveMouse,
  layers,
  hostOs,
  hostOsBusy,
  onChange,
  onSaveConfig,
  onSetMacInvertScroll,
  dirty,
}: TrackballViewProps) {
  const [splitAxis, setSplitAxis] = useState(config.cpiX !== config.cpiY);

  useEffect(() => {
    if (config.cpiX !== config.cpiY) {
      setSplitAxis(true);
    }
  }, [config.cpiX, config.cpiY]);

  const maxCpi = Math.max(config.cpiX, config.cpiY, 1);

  const [upX, upY] = mapVector(0, 1, config);
  const [rightX, rightY] = mapVector(1, 0, config);

  // 出力軸 (X=水平, Y=垂直) の感度比を矢印の長さに反映（最小 20px、最大 54px）
  const axisLen = (vx: number, vy: number): [number, number] => {
    const ratioX = 20 + 34 * (config.cpiX / maxCpi);
    const ratioY = 20 + 34 * (config.cpiY / maxCpi);
    return [vx * ratioX, vy * ratioY];
  };
  const [upDx, upDy] = axisLen(upX, upY);
  const [rightDx, rightDy] = axisLen(rightX, rightY);


  const updateCpi = (nextX: number, nextY: number) => {
    if (live) {
      // 本体へ即時反映する (ファイル側の値と未保存フラグは変えない)
      live.onChange({
        cpiX: nextX,
        cpiY: nextY,
        scrollMul: config.scrollScaleMul,
        scrollDiv: config.scrollScaleDiv,
      });
      return;
    }
    const nextHw = sensorCpiFor(nextX, nextY);
    onChange({ ...config, cpi: nextHw, cpiX: nextX, cpiY: nextY });
  };

  const updateScroll = (mul: number, div: number) => {
    if (live) {
      live.onChange({ cpiX: config.cpiX, cpiY: config.cpiY, scrollMul: mul, scrollDiv: div });
      return;
    }
    onChange({ ...config, scrollScaleMul: mul, scrollScaleDiv: div });
  };

  const handleToggleSplit = () => {
    if (splitAxis) {
      // 連動モードへ戻すときは水平 CPI に統一する
      setSplitAxis(false);
      updateCpi(config.cpiX, config.cpiX);
    } else {
      setSplitAxis(true);
    }
  };

  // 精密モード: 選べないレイヤー (0・オートマウス・スクロール・ジェスチャー) は無効表示にし、送るマスクからも外す
  const precision = live?.precision ?? null;
  const precisionCtx: PrecisionContext = {
    automouseLayer: config.automouseLayer,
    scrollLayers: config.scrollLayers,
    gestureLayers: config.gestures.map((g) => g.layers),
  };
  const precisionMask = precision ? sanitizePrecisionMask(precision.layerMask, precisionCtx) : 0;
  const precisionOff = !live || !precision || live.busy;
  // スクロール・ジェスチャー・オートマウスのレイヤーを変えたら、新たに選べなくなったレイヤーを
  // 精密モードから外して本体へ送る (表示だけでなく、本体のマスクも直す)
  const dropBlockedPrecision = (next: Partial<PrecisionContext>) => {
    if (!live || !precision) return;
    const cleaned = sanitizePrecisionMask(precision.layerMask, { ...precisionCtx, ...next });
    if (cleaned !== precision.layerMask >>> 0) live.onPrecisionChange({ layerMask: cleaned });
  };

  const scrollStepIdx = closestScrollStepIndex(config.scrollScaleMul, config.scrollScaleDiv);
  const scrollRelSpeed = ((config.scrollScaleMul / Math.max(1, config.scrollScaleDiv)) * 12).toFixed(
    1
  );

  const layerOptions = layers.map((l, idx) => ({
    id: l.studioId ?? idx,
    label: `${idx}: ${l.displayName}`,
  }));

  const updateGesture = (idx: number, patch: Partial<TrackballGestureConfig>) => {
    const next = config.gestures.map((g, i) => (i === idx ? { ...g, ...patch } : g));
    onChange({ ...config, gestures: next });
  };

  return (
    <div className="tb-page">
      <section className="tb-section" aria-labelledby="tb-cursor">
        <h3 id="tb-cursor">カーソル</h3>
        <div className="stage">
            {!splitAxis ? (
              <div className="section-row wrap-row">
                <div className="row-label">
                  <label htmlFor="tb-cpi" className="row-title">
                    感度 (CPI)
                  </label>
                </div>
                <div className="slider-control">
                  <input
                    id="tb-cpi"
                    type="range"
                    min={200}
                    max={3200}
                    step={100}
                    value={config.cpiX}
                    disabled={live?.busy}
                    aria-valuetext={`${config.cpiX} CPI`}
                    onChange={(e) => {
                      const v = Number(e.target.value);
                      updateCpi(v, v);
                    }}
                  />
                  <output htmlFor="tb-cpi" className="slider-val">
                    {config.cpiX}
                  </output>
                </div>
              </div>
            ) : (
              <>
                <div className="section-row wrap-row">
                  <div className="row-label">
                    <label htmlFor="tb-cpi-x" className="row-title">
                      水平感度 (CPI)
                    </label>
                  </div>
                  <div className="slider-control">
                    <input
                      id="tb-cpi-x"
                      type="range"
                      min={200}
                      max={3200}
                      step={100}
                      value={config.cpiX}
                      disabled={live?.busy}
                      aria-valuetext={`水平 ${config.cpiX} CPI`}
                      onChange={(e) => updateCpi(Number(e.target.value), config.cpiY)}
                    />
                    <output htmlFor="tb-cpi-x" className="slider-val">
                      {config.cpiX}
                    </output>
                  </div>
                </div>

                <div className="section-row wrap-row">
                  <div className="row-label">
                    <label htmlFor="tb-cpi-y" className="row-title">
                      垂直感度 (CPI)
                    </label>
                  </div>
                  <div className="slider-control">
                    <input
                      id="tb-cpi-y"
                      type="range"
                      min={200}
                      max={3200}
                      step={100}
                      value={config.cpiY}
                      disabled={live?.busy}
                      aria-valuetext={`垂直 ${config.cpiY} CPI`}
                      onChange={(e) => updateCpi(config.cpiX, Number(e.target.value))}
                    />
                    <output htmlFor="tb-cpi-y" className="slider-val">
                      {config.cpiY}
                    </output>
                  </div>
                </div>
              </>
            )}

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">水平・垂直の感度を個別に設定</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={splitAxis}
                aria-label="水平と垂直の感度を個別に設定"
                className="toggle"
                onClick={handleToggleSplit}
              />
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">動き出しの速さ</span>
                <span className="row-desc">
                  {precision
                    ? "短くすると待機後の動き出しが速くなり、電池の消費が増えます"
                    : unavailableText}
                </span>
              </div>
              <div className="segment" role="group" aria-label="動き出しの速さ">
                {IDLE_CAP_MS.map((ms, code) => (
                  <button
                    key={ms}
                    type="button"
                    className={`segment-btn${precision?.idleCode === code ? " active" : ""}`}
                    aria-pressed={precision?.idleCode === code}
                    disabled={precisionOff}
                    title={`待機中の確認間隔の上限 ${ms} ms${code === 0 ? "（省電力・標準）" : ""}`}
                    onClick={() => live?.onPrecisionChange({ idleCode: code })}
                  >
                    {code === 0 ? "標準 (省電力)" : `${ms} ms`}
                  </button>
                ))}
              </div>
            </div>

            {live && (
              <div className="section-row wrap-row">
                <div className="row-label">
                  <span className="row-title">本体の設定を既定値に戻す</span>
                  <span className="row-desc">感度・精密モード・動き出しの速さが対象です</span>
                </div>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={live.busy}
                  onClick={live.onReset}
                >
                  既定値に戻す
                </button>
              </div>
            )}

        </div>
      </section>

      <section className="tb-section" aria-labelledby="tb-precision">
        <h3 id="tb-precision">精密モード</h3>
        <div className="stage">
            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">有効にするレイヤー</span>
                <span className="row-desc">
                  {precision
                    ? "選んだレイヤーを使っている間、カーソルを遅くします"
                    : unavailableText}
                </span>
              </div>
              <LayerSelect
                label="精密モードを有効にするレイヤー"
                options={layerOptions.map((o) => ({ ...o, blocked: precisionBlockReason(o.id, precisionCtx) }))}
                selected={maskToLayerIds(precisionMask)}
                disabled={precisionOff}
                onToggle={(id) =>
                  live?.onPrecisionChange({
                    layerMask: togglePrecisionLayer(precisionMask, id, precisionCtx),
                  })
                }
              />
            </div>
            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="tb-precision-percent" className="row-title">
                  通常に対する速度
                </label>
              </div>
              <div className="slider-control">
                <input
                  id="tb-precision-percent"
                  type="range"
                  min={PRECISION_PERCENT_MIN}
                  max={PRECISION_PERCENT_MAX}
                  step={PRECISION_PERCENT_STEP}
                  value={precision?.percent ?? 50}
                  disabled={precisionOff}
                  aria-valuetext={`精密モードの速度 ${precision?.percent ?? 50}%`}
                  onChange={(e) =>
                    live?.onPrecisionChange({
                      percent: Number(e.target.value),
                      layerMask: precisionMask,
                    })
                  }
                />
                <output htmlFor="tb-precision-percent" className="slider-val">
                  {precision?.percent ?? 50}%
                </output>
              </div>
            </div>

        </div>
      </section>

      <section className="tb-section" aria-labelledby="tb-axis">
        <h3 id="tb-axis">ボールの向き</h3>
        <div className="stage">
          <div className="tb-axis">
          <div>
            <div className="section-row">
              <div className="row-label">
                <span className="row-title">縦と横を入れ替え</span>
                <span className="row-desc">センサー基板を 90° 回して取り付けた場合に使います</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.swapXy}
                aria-label="XとY軸を入れ替え"
                className="toggle"
                onClick={() => onChange({ ...config, swapXy: !config.swapXy })}
              />
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">左右を反転</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.invertX}
                aria-label="左右を反転"
                className="toggle"
                onClick={() => onChange({ ...config, invertX: !config.invertX })}
              />
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">上下を反転</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.invertY}
                aria-label="上下を反転"
                className="toggle"
                onClick={() => onChange({ ...config, invertY: !config.invertY })}
              />
            </div>

          </div>
          <div className="tb-axis-preview">
          <svg viewBox="40 25 140 140" aria-hidden="true">
            <circle
              cx="110"
              cy="95"
              r="68"
              fill="var(--surface-subtle)"
              stroke="var(--border-strong)"
              strokeWidth="1.5"
            />
            <circle cx="110" cy="95" r="24" fill="var(--surface)" stroke="var(--border)" />
            <line
              x1="110"
              y1="95"
              x2={110 + upDx}
              y2={95 + upDy}
              stroke="var(--accent)"
              strokeWidth="3"
              strokeLinecap="round"
            />
            <circle cx={110 + upDx} cy={95 + upDy} r="4.5" fill="var(--accent)" />
            <line
              x1="110"
              y1="95"
              x2={110 + rightDx}
              y2={95 + rightDy}
              stroke="var(--status-green)"
              strokeWidth="3"
              strokeLinecap="round"
            />
            <circle cx={110 + rightDx} cy={95 + rightDy} r="4.5" fill="var(--status-green)" />
          </svg>

          <div className="tb-axis-legend">
            <div className="badge">
              <span className="status-dot accent" aria-hidden="true" />
              上に転がすと {dirLabel(upX, upY)}
            </div>
            <div className="badge">
              <span className="status-dot online" aria-hidden="true" />
              右に転がすと {dirLabel(rightX, rightY)}
            </div>
          </div>
          </div>
          </div>
        </div>
      </section>

      <section className="tb-section" aria-labelledby="tb-automouse">
        <h3 id="tb-automouse">オートマウス</h3>
        <div className="stage">
            <div className="section-row">
              <div className="row-label">
                <span className="row-title">オートマウスを使う</span>
                <span className="row-desc">ボールを動かしている間だけ、選んだレイヤーに切り替えます</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.automouseEnabled}
                aria-label="オートマウスレイヤー"
                className="toggle"
                onClick={() => onLiveMouse ? onLiveMouse(!config.automouseEnabled) : onChange({ ...config, automouseEnabled: !config.automouseEnabled })}
              />
            </div>

            {/* 無効時も高さを維持して縦方向のレイアウトシフトを防ぐ */}
            <div className={`section-row wrap-row${config.automouseEnabled ? "" : " disabled-row"}`}>
              <div className="row-label">
                <span className="row-title">切り替え先と、元に戻るまでの時間 (ms)</span>
              </div>
              <div className="row-control">
                <select
                  className="select input-sm"
                  aria-label="オートマウスレイヤー番号"
                  disabled={!config.automouseEnabled}
                  value={config.automouseLayer}
                  onChange={(e) => {
                    const automouseLayer = Number(e.target.value);
                    onChange({ ...config, automouseLayer });
                    dropBlockedPrecision({ automouseLayer });
                  }}
                >
                  {layers.map((l, idx) => (
                    <option key={l.id + idx} value={l.studioId ?? idx}>
                      Layer {idx}: {l.displayName}
                    </option>
                  ))}
                </select>
                <input
                  type="number"
                  className="input input-sm"
                  style={{ width: 88 }}
                  min={100}
                  max={15000}
                  step={100}
                  disabled={!config.automouseEnabled}
                  aria-label="自動解除時間 (ms)"
                  value={config.automouseTimeoutMs}
                  onChange={(e) =>
                    onChange({ ...config, automouseTimeoutMs: Number(e.target.value) || 600 })
                  }
                />
              </div>
            </div>
        </div>
      </section>

      <section className="tb-section" aria-labelledby="tb-scroll">
        <h3 id="tb-scroll">スクロール</h3>
        <div className="stage">
            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">有効にするレイヤー</span>
                <span className="row-desc">選んだレイヤーを使っている間、ボールでスクロールします</span>
              </div>
              <LayerSelect
                label="スクロールを有効にするレイヤー"
                options={layerOptions}
                selected={config.scrollLayers}
                onToggle={(id) => {
                  const scrollLayers = toggleLayerInList(config.scrollLayers, id);
                  onChange({ ...config, scrollLayers });
                  dropBlockedPrecision({ scrollLayers });
                }}
              />
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="tb-scroll-speed" className="row-title">
                  速度
                </label>
              </div>
              <div className="slider-control">
                <input
                  id="tb-scroll-speed"
                  type="range"
                  min={0}
                  max={SCROLL_SPEED_STEPS.length - 1}
                  step={1}
                  value={scrollStepIdx}
                  disabled={live?.busy}
                  aria-valuetext={`標準の ${scrollRelSpeed} 倍`}
                  onChange={(e) => {
                    const [mul, div] = SCROLL_SPEED_STEPS[Number(e.target.value)] ?? [1, 12];
                    updateScroll(mul, div);
                  }}
                />
                <output htmlFor="tb-scroll-speed" className="slider-val">
                  ×{scrollRelSpeed}
                </output>
              </div>
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">上下を反転</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.scrollInvertY}
                aria-label="ボール・スクロール上下を反転"
                className="toggle"
                onClick={() => onChange({ ...config, scrollInvertY: !config.scrollInvertY })}
              />
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">左右を反転</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={config.scrollInvertX}
                aria-label="ボール・スクロール左右を反転"
                className="toggle"
                onClick={() => onChange({ ...config, scrollInvertX: !config.scrollInvertX })}
              />
            </div>

            {hostOs.available && (
              <div className="section-row">
                <div className="row-label">
                  <span className="row-title">macOS ではスクロールの向きを逆にする</span>
                  <span className="row-desc">エンコーダーにも適用されます</span>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={hostOs.macInvertScroll}
                  aria-label="macOS ではスクロールの向きを逆にする"
                  className="toggle"
                  disabled={hostOsBusy}
                  onClick={() => onSetMacInvertScroll(!hostOs.macInvertScroll)}
                />
              </div>
            )}

        </div>
      </section>

      <section className="tb-section" aria-labelledby="tb-gesture">
        <h3 id="tb-gesture">4 方向ジェスチャ</h3>
        <p className="row-desc">選んだレイヤーで、ボールを素早く弾いて実行します</p>
          {config.gestures.length === 0 ? (
            <p className="row-desc" style={{ margin: 0 }}>
              m2r_right.overlay にジェスチャ定義（zip_gesture_*）が見つかりませんでした。
            </p>
          ) : (
            <div className="gesture-list">
              {config.gestures.map((g, gIdx) => (
                <div key={g.id} className="gesture-card">
                  <div className="gesture-card-head">
                    <span className="row-title">
                      {GESTURE_TITLES[g.id] ?? g.id}
                    </span>
                  </div>

                  <div className="gesture-layer">
                    <span className="row-desc">使うレイヤー</span>
                    <LayerSelect
                      label={`${GESTURE_TITLES[g.id] ?? g.id}を使うレイヤー`}
                      options={layerOptions}
                      selected={g.layers}
                      required
                      onToggle={(id) => {
                        const nextLayers = toggleLayerInList(g.layers, id);
                        updateGesture(gIdx, { layers: nextLayers });
                        dropBlockedPrecision({
                          gestureLayers: config.gestures.map((x, i) => (i === gIdx ? nextLayers : x.layers)),
                        });
                      }}
                    />
                  </div>

                  <GestureKeys
                    title={GESTURE_TITLES[g.id] ?? g.id}
                    bindings={g}
                    onChange={(dir, binding) => updateGesture(gIdx, { [dir]: binding })}
                  />

                  <div className="gesture-params-row">
                    <label className="inline-field">
                      <span className="row-desc">弾く距離</span>
                      <input
                        type="number"
                        className="input input-sm"
                        min={60}
                        max={800}
                        step={20}
                        value={g.strokeSize}
                        onChange={(e) =>
                          updateGesture(gIdx, { strokeSize: Number(e.target.value) || 220 })
                        }
                      />
                    </label>
                    <label className="inline-field">
                      <span className="row-desc">操作の間隔 (ms)</span>
                      <input
                        type="number"
                        className="input input-sm"
                        min={50}
                        max={2000}
                        step={50}
                        value={g.cooldownMs}
                        onChange={(e) =>
                          updateGesture(gIdx, { cooldownMs: Number(e.target.value) || 400 })
                        }
                      />
                    </label>
                  </div>
                </div>
              ))}
            </div>
          )}

      </section>

      <div className={`tb-save${dirty ? " dirty" : ""}`}>
          <p className="row-desc">
            {live
              ? "ボールの向き・レイヤー・ジェスチャの変更は、保存して「ビルド & 書込」を行うと反映されます"
              : "変更は、保存して「ビルド & 書込」を行うと反映されます"}
          </p>
            <button
              type="button"
              className={`btn btn-sm${dirty ? " btn-primary" : ""}`}
              onClick={onSaveConfig}
            >
              <Save size={14} strokeWidth={1.5} /> ファイルに保存
            </button>
      </div>
    </div>
  );
}
