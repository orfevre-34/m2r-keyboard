import { useEffect, useState } from "react";
import { ArrowRight, Save } from "lucide-react";
import {
  buildOsKpBinding,
  formatBindingSummary,
  parseOsKpBinding,
} from "../data/m2rLayout";
import type { TrackballValues } from "../trackballLiveSender";
import {
  IDLE_CAP_MS,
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
  onLiveMouse?: (enabled: boolean) => void;
  layers: KeymapLayer[];
  hostOs: HostOsState;
  hostOsBusy: boolean;
  onChange: (next: TrackballConfig) => void;
  onSaveConfig: () => void;
  onOpenEncoder: () => void;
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

function gcd(a: number, b: number): number {
  let x = Math.abs(Math.round(a));
  let y = Math.abs(Math.round(b));
  while (y !== 0) {
    const t = x % y;
    x = y;
    y = t;
  }
  return Math.max(1, x);
}

/** 目標の水平/垂直 CPI からセンサー実 CPI (200 刻み) と各軸スケーラー分数を計算 */
function computeSensorAndScalers(cpiX: number, cpiY: number) {
  const x = Math.min(3200, Math.max(200, Math.round(cpiX)));
  const y = Math.min(3200, Math.max(200, Math.round(cpiY)));
  const hwCpi = Math.min(3200, Math.max(200, Math.ceil(Math.max(x, y) / 200) * 200));
  const scaleX = x !== hwCpi ? ([x / gcd(x, hwCpi), hwCpi / gcd(x, hwCpi)] as const) : null;
  const scaleY = y !== hwCpi ? ([y / gcd(y, hwCpi), hwCpi / gcd(y, hwCpi)] as const) : null;
  return { hwCpi, scaleX, scaleY };
}

/** 物理ボールを「上(-Y)」と「右(+X)」へ転がしたときのカーソル移動方向を計算 */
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
  onLiveMouse,
  layers,
  hostOs,
  hostOsBusy,
  onChange,
  onSaveConfig,
  onOpenEncoder,
  onSetMacInvertScroll,
  dirty,
}: TrackballViewProps) {
  const [splitAxis, setSplitAxis] = useState(config.cpiX !== config.cpiY);

  useEffect(() => {
    if (config.cpiX !== config.cpiY) {
      setSplitAxis(true);
    }
  }, [config.cpiX, config.cpiY]);

  const { hwCpi, scaleX, scaleY } = computeSensorAndScalers(config.cpiX, config.cpiY);
  const maxCpi = Math.max(config.cpiX, config.cpiY, 1);

  const [upX, upY] = mapVector(0, -1, config);
  const [rightX, rightY] = mapVector(1, 0, config);

  // 出力軸 (X=水平, Y=垂直) の感度比を矢印の長さに反映（最小 20px、最大 54px）
  const axisLen = (vx: number, vy: number): [number, number] => {
    const ratioX = 20 + 34 * (config.cpiX / maxCpi);
    const ratioY = 20 + 34 * (config.cpiY / maxCpi);
    return [vx * ratioX, vy * ratioY];
  };
  const [upDx, upDy] = axisLen(upX, upY);
  const [rightDx, rightDy] = axisLen(rightX, rightY);

  const upEffCpi = upX !== 0 ? config.cpiX : config.cpiY;
  const rightEffCpi = rightX !== 0 ? config.cpiX : config.cpiY;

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
    const { hwCpi: nextHw } = computeSensorAndScalers(nextX, nextY);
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

  const updateGesture = (idx: number, patch: Partial<TrackballGestureConfig>) => {
    const next = config.gestures.map((g, i) => (i === idx ? { ...g, ...patch } : g));
    onChange({ ...config, gestures: next });
  };

  const scalerSummary = live
    ? `センサー ${live.sensorCpi} CPI`
    : !scaleX && !scaleY
      ? `センサー ${hwCpi} CPI（スケーラーなし）`
      : `センサー ${hwCpi} CPI / 水平 ${scaleX ? `×${scaleX[0]}/${scaleX[1]}` : "等倍"}・垂直 ${
          scaleY ? `×${scaleY[0]}/${scaleY[1]}` : "等倍"
        }`;

  return (
    <div className="stage-col" style={{ gap: 16 }}>
      {/* 上段: センサー感度・軸向き・オートマウス + 2D プレビュー */}
      <div className="two-col">
        <div className="stage stage-col">
          <div>
            <div className="section-row">
              <div className="row-label">
                <span className="row-title">水平・垂直の感度を個別に設定</span>
                <span className="row-desc">
                  {live
                    ? "横・縦の実効 CPI を別々に調整します"
                    : "ZMK 標準スケーラー（端数保持）で横・縦の実効 CPI を別々に調整します"}
                </span>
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

            {!splitAxis ? (
              <div className="section-row wrap-row">
                <div className="row-label">
                  <label htmlFor="tb-cpi" className="row-title">
                    センサー感度 (CPI)
                  </label>
                  <span className="row-desc">{scalerSummary}</span>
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
                      水平感度 (X / CPI)
                    </label>
                    <span className="row-desc">
                      横方向の実効 CPI{live ? "" : `（${scaleX ? `zip_x_scaler ${scaleX[0]}/${scaleX[1]}` : "等倍"}）`}
                    </span>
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
                      垂直感度 (Y / CPI)
                    </label>
                    <span className="row-desc">
                      縦方向の実効 CPI{live ? "" : `（${scaleY ? `zip_y_scaler ${scaleY[0]}/${scaleY[1]}` : "等倍"}）`}
                    </span>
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

            {live && (
              <div className="section-row wrap-row">
                <div className="row-label">
                  <span className="row-title">本体の感度設定</span>
                  <span className="row-desc">
                    スライダーの変更は本体に即時反映・保存します。「既定値に戻す」は精密モードと動き出しの速さも解除します
                  </span>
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

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">精密モード</span>
                <span className="row-desc">
                  {precision
                    ? "選択したレイヤーが有効な間だけ、カーソルの速度を下げます（複数選択可。本体に即時反映・保存します）"
                    : "この機能には、USB または BLE で接続した最新のファームウェア（右）が必要です。未接続、または旧ファームウェアの場合は、ファームウェアの更新が必要です"}
                </span>
              </div>
            </div>
            <div
              className="layer-chip-grid"
              role="group"
              aria-label="精密モードのレイヤー"
            >
              {layers.map((l, idx) => {
                const id = l.studioId ?? idx;
                const block = precisionBlockReason(id, precisionCtx);
                const active = !block && ((precisionMask >>> id) & 1) === 1;
                return (
                  <button
                    key={l.id + idx}
                    type="button"
                    className={`layer-chip${active ? " active" : ""}`}
                    aria-pressed={active}
                    disabled={precisionOff || block !== null}
                    title={block?.detail}
                    onClick={() => {
                      if (!precision) return;
                      live?.onPrecisionChange({
                        layerMask: togglePrecisionLayer(precisionMask, id, precisionCtx),
                      });
                    }}
                  >
                    {idx}: {l.displayName}
                    {block && <span className="layer-chip-note">（{block.short}）</span>}
                  </button>
                );
              })}
            </div>
            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="tb-precision-percent" className="row-title">
                  精密モードの速度
                </label>
                <span className="row-desc">通常の速度に対する割合です</span>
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

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">動き出しの速さ</span>
                <span className="row-desc">
                  {precision
                    ? "しばらく触れていないときのボールの動き出しを速くします。速くするほど待機中の電池の消費が増えます"
                    : "この機能には、最新のファームウェア（右）が必要です。ファームウェアの更新が必要です"}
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

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">X / Y 軸を入れ替え (swap-xy)</span>
                <span className="row-desc">ブレイクアウト基板を 90° 回転実装した場合に有効化</span>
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
                <span className="row-title">左右を反転 (invert-x)</span>
                <span className="row-desc">水平方向のカーソル移動を反転します</span>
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
                <span className="row-title">上下を反転 (invert-y)</span>
                <span className="row-desc">垂直方向のカーソル移動を反転します</span>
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

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">オートマウスレイヤー</span>
                <span className="row-desc">{onLiveMouse ? "オン・オフは本体に即時保存します" : "ボール操作中だけ指定レイヤーを一時有効化"}</span>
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
                <span className="row-title">対象レイヤー / 自動解除時間</span>
                <span className="row-desc">操作が止まってから元に戻るまでの時間 (ms)</span>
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
                  className="input input-sm mono"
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
        </div>

        {/* 2D 軸向き・感度比ライブプレビュー */}
        <div className="stage stage-col">
          <div className="row-label" style={{ flex: "none" }}>
            <span className="row-title">軸マッピング ライブプレビュー</span>
            <span className="row-desc">{scalerSummary}</span>
          </div>

          <svg viewBox="0 0 220 190" style={{ width: "100%", maxWidth: 220, margin: "auto" }}>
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

          <div className="stat-pair" style={{ gap: 8 }}>
            <div className="badge" style={{ justifyContent: "center" }}>
              <span className="status-dot accent" aria-hidden="true" />
              上転がし → {dirLabel(upX, upY)} ({upEffCpi})
            </div>
            <div className="badge" style={{ justifyContent: "center" }}>
              <span className="status-dot online" aria-hidden="true" />
              右転がし → {dirLabel(rightX, rightY)} ({rightEffCpi})
            </div>
          </div>
          <p className="row-desc" style={{ margin: 0 }}>
            {live
              ? "軸の向きなど、感度以外の設定は保存後、「ビルド & 書込」で再ビルドすると実機へ反映されます"
              : "保存後、「ビルド & 書込」で再ビルドすると実機へ反映されます"}
          </p>
        </div>
      </div>

      {/* 下段: ボールスクロール + トラックボールジェスチャ */}
      <div className="two-col">
        {/* スクロール */}
        <div className="stage stage-col">
          <div>
            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">ボール・スクロール発動レイヤー</span>
                <span className="row-desc">
                  選択したレイヤーが有効な間、トラックボール操作が上下左右スクロールになります（複数選択可）
                </span>
              </div>
            </div>
            <div className="layer-chip-grid" role="group" aria-label="スクロール発動レイヤー">
              {layers.map((l, idx) => {
                const active = config.scrollLayers.includes(l.studioId ?? idx);
                return (
                  <button
                    key={l.id + idx}
                    type="button"
                    className={`layer-chip${active ? " active" : ""}`}
                    aria-pressed={active}
                    onClick={() => {
                      const scrollLayers = toggleLayerInList(config.scrollLayers, l.studioId ?? idx);
                      onChange({ ...config, scrollLayers });
                      dropBlockedPrecision({ scrollLayers });
                    }}
                  >
                    {idx}: {l.displayName}
                  </button>
                );
              })}
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="tb-scroll-speed" className="row-title">
                  ボール・スクロール感度
                </label>
                <span className="row-desc">
                  {live ? "" : "zip_scroll_scaler "}
                  {config.scrollScaleMul}/{config.scrollScaleDiv}（標準比 ×{scrollRelSpeed}）
                </span>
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
                  aria-valuetext={`スクロール倍率 ${config.scrollScaleMul}/${config.scrollScaleDiv}`}
                  onChange={(e) => {
                    const [mul, div] = SCROLL_SPEED_STEPS[Number(e.target.value)] ?? [1, 12];
                    updateScroll(mul, div);
                  }}
                />
                <output htmlFor="tb-scroll-speed" className="slider-val">
                  {config.scrollScaleMul}/{config.scrollScaleDiv}
                </output>
              </div>
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">ボール・スクロール上下を反転</span>
                <span className="row-desc">
                  縦スクロール方向を逆にします（INPUT_TRANSFORM_Y_INVERT）
                </span>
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
                <span className="row-title">ボール・スクロール左右を反転</span>
                <span className="row-desc">
                  横スクロール方向を逆にします（INPUT_TRANSFORM_X_INVERT）
                </span>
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
                  <span className="row-title">macOS 時はスクロール方向を自動反転（本体ライブ設定）</span>
                  <span className="row-desc">
                    macOS モード接続時のみ上下左右スクロールを自動で逆にします（エンコーダーと連動・再ビルド不要）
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

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">左ロータリーエンコーダー設定</span>
                <span className="row-desc">
                  ウィンドウスイッチャーやレイヤー別回転動作・スクロール速度・ライブ切替は専用タブへ移動しました
                </span>
              </div>
              <button type="button" className="btn btn-sm" onClick={onOpenEncoder}>
                エンコーダー設定を開く <ArrowRight size={14} strokeWidth={1.5} />
              </button>
            </div>
          </div>
        </div>

        {/* トラックボール・ジェスチャ */}
        <div className="stage stage-col">
          <div className="row-label" style={{ flex: "none" }}>
            <span className="row-title">トラックボール・4方向ジェスチャ</span>
            <span className="row-desc">
              指定レイヤーでボールを上下左右に素早く弾いたときのショートカットを設定します
            </span>
          </div>

          {config.gestures.length === 0 ? (
            <p className="row-desc" style={{ margin: 0 }}>
              m2r_right.overlay にジェスチャ定義（zip_gesture_*）が見つかりませんでした。
            </p>
          ) : (
            <div className="stage-col" style={{ gap: 12 }}>
              {config.gestures.map((g, gIdx) => (
                <div key={g.id} className="gesture-card">
                  <div className="gesture-card-head">
                    <span className="row-title">
                      {GESTURE_TITLES[g.id] ?? g.id}
                    </span>
                    <span className="keycap">{g.processorId}</span>
                  </div>

                  <div className="layer-chip-grid" role="group" aria-label={`${g.id} の発動レイヤー`}>
                    {layers.map((l, idx) => {
                      const active = g.layers.includes(l.studioId ?? idx);
                      return (
                        <button
                          key={l.id + idx}
                          type="button"
                          className={`layer-chip${active ? " active" : ""}`}
                          aria-pressed={active}
                          onClick={() => {
                            const nextLayers = toggleLayerInList(g.layers, l.studioId ?? idx);
                            if (nextLayers.length > 0) {
                              updateGesture(gIdx, { layers: nextLayers });
                              dropBlockedPrecision({
                                gestureLayers: config.gestures.map((x, i) =>
                                  i === gIdx ? nextLayers : x.layers
                                ),
                              });
                            }
                          }}
                        >
                          {idx}: {l.displayName}
                        </button>
                      );
                    })}
                  </div>

                  <div className="gesture-params-row">
                    <label className="inline-field">
                      <span className="row-desc">ストローク</span>
                      <input
                        type="number"
                        className="input input-sm mono"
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
                      <span className="row-desc">クールダウン (ms)</span>
                      <input
                        type="number"
                        className="input input-sm mono"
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

                  <div className="gesture-dir-grid">
                    {(
                      [
                        ["up", "↑ 上"],
                        ["down", "↓ 下"],
                        ["left", "← 左"],
                        ["right", "→ 右"],
                      ] as const
                    ).map(([dir, lbl]) => {
                      const rawBind = g[dir];
                      const osParsed = parseOsKpBinding(rawBind);
                      return (
                        <div key={dir} className="gesture-dir-cell">
                          <div className="gesture-dir-top">
                            <span className="row-desc">{lbl}</span>
                            <div style={{ display: "flex", alignItems: "center", gap: 4, minWidth: 0 }}>
                              <span className="gesture-dir-preview" title={formatBindingSummary(rawBind)}>
                                {formatBindingSummary(rawBind)}
                              </span>
                              {osParsed && (
                                <button
                                  type="button"
                                  className={`gesture-os-split-btn${osParsed.isOsSplit ? " active" : ""}`}
                                  title={
                                    osParsed.isOsSplit
                                      ? "クリックで Win / Mac 共通キー (&kp) に統合"
                                      : "クリックで Win / Mac 別キー (&os_kp) に分割"
                                  }
                                  onClick={() => {
                                    if (osParsed.isOsSplit) {
                                      updateGesture(gIdx, { [dir]: `&kp ${osParsed.winKey}` });
                                    } else {
                                      updateGesture(gIdx, {
                                        [dir]: `&os_kp ${osParsed.winKey} ${osParsed.macKey}`,
                                      });
                                    }
                                  }}
                                >
                                  {osParsed.isOsSplit ? "OS別" : "共通"}
                                </button>
                              )}
                            </div>
                          </div>
                          {osParsed?.isOsSplit ? (
                            <>
                              <div className="gesture-os-row">
                                <span className="gesture-os-tag">Win</span>
                                <input
                                  className="input input-sm mono"
                                  aria-label={`${g.id} ${lbl} Windows キー`}
                                  value={osParsed.winKey}
                                  onChange={(e) =>
                                    updateGesture(gIdx, {
                                      [dir]: `&os_kp ${e.target.value.trim() || "NONE"} ${osParsed.macKey}`,
                                    })
                                  }
                                  placeholder="LC(T)"
                                />
                              </div>
                              <div className="gesture-os-row">
                                <span className="gesture-os-tag">Mac</span>
                                <input
                                  className="input input-sm mono"
                                  aria-label={`${g.id} ${lbl} macOS キー`}
                                  value={osParsed.macKey}
                                  onChange={(e) =>
                                    updateGesture(gIdx, {
                                      [dir]: `&os_kp ${osParsed.winKey} ${e.target.value.trim() || "NONE"}`,
                                    })
                                  }
                                  placeholder="LG(T)"
                                />
                              </div>
                            </>
                          ) : (
                            <input
                              className="input input-sm mono"
                              aria-label={`${g.id} ${lbl} バインディング`}
                              value={rawBind}
                              onChange={(e) => updateGesture(gIdx, { [dir]: e.target.value })}
                              onBlur={(e) => {
                                // 手動で &os_kp で同キーを入れた場合も壊さずそのまま保持
                                const p = parseOsKpBinding(e.target.value);
                                if (p && !p.isOsSplit) {
                                  const nextVal = buildOsKpBinding(p.winKey, p.macKey);
                                  if (nextVal !== e.target.value) {
                                    updateGesture(gIdx, { [dir]: nextVal });
                                  }
                                }
                              }}
                              placeholder="&kp LC(T) / &os_kp LC(T) LG(T)"
                            />
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          )}

          <div className="stage-footer-actions">
            <button
              type="button"
              className={`btn btn-sm${dirty ? " btn-primary" : ""}`}
              onClick={onSaveConfig}
            >
              <Save size={14} strokeWidth={1.5} /> overlay / keymap へ保存
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
