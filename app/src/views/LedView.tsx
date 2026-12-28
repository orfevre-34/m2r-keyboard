import { useState } from "react";
import { Save } from "lucide-react";
import { LED_COLORS } from "../data/m2rLayout";
import type { LedConfig } from "../types";

interface LedViewProps {
  config: LedConfig;
  onChange: (next: LedConfig) => void;
  onSaveConfig: () => void;
  dirty: boolean;
}

function resolveColor(pct: number, cfg: LedConfig) {
  if (!cfg.enabled) return LED_COLORS[0];
  let cid = cfg.colorLow;
  if (pct >= cfg.levelHigh) cid = cfg.colorHigh;
  else if (pct >= cfg.levelLow) cid = cfg.colorMedium;
  return LED_COLORS.find((c) => c.id === cid) ?? LED_COLORS[0];
}

export function LedView({ config, onChange, onSaveConfig, dirty }: LedViewProps) {
  const [simPct, setSimPct] = useState(54);
  const preview = resolveColor(simPct, config);

  const renderColorRow = (
    title: string,
    selectedId: number,
    onPick: (id: number) => void
  ) => (
    <div className="section-row">
      <span className="row-title">{title}</span>
      <span className="led-color">
        <span
          className="swatch-dot"
          style={{ background: LED_COLORS.find((c) => c.id === selectedId)?.hex }}
          aria-hidden="true"
        />
        <select
          className="select input-sm"
          aria-label={title}
          value={selectedId}
          onChange={(e) => onPick(Number(e.target.value))}
        >
          {LED_COLORS.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
      </span>
    </div>
  );

  return (
    <div className="stage">
          <div className="section-row">
            <div className="row-label">
              <span className="row-title">起動時に電池残量を LED で表示</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={config.enabled}
              aria-label="起動時LEDインジケータ"
              className="toggle"
              onClick={() => onChange({ ...config, enabled: !config.enabled })}
            />
          </div>

          <div className="led-threshold-grid">
            <div className="led-threshold-cell">
              <div className="led-threshold-head">
                <label htmlFor="led-high" className="row-title">
                  「多い」とみなす残量
                </label>
                <span className="slider-val">{config.levelHigh}% 以上</span>
              </div>
              <input
                id="led-high"
                type="range"
                min={50}
                max={95}
                step={5}
                value={config.levelHigh}
                onChange={(e) => onChange({ ...config, levelHigh: Number(e.target.value) })}
              />
            </div>

            <div className="led-threshold-cell">
              <div className="led-threshold-head">
                <label htmlFor="led-low" className="row-title">
                  「少ない」とみなす残量
                </label>
                <span className="slider-val">{config.levelLow}% 未満</span>
              </div>
              <input
                id="led-low"
                type="range"
                min={10}
                max={45}
                step={5}
                value={config.levelLow}
                onChange={(e) => onChange({ ...config, levelLow: Number(e.target.value) })}
              />
            </div>
          </div>

          {renderColorRow(
            `${config.levelHigh}% 以上の色`,
            config.colorHigh,
            (id) => onChange({ ...config, colorHigh: id })
          )}
          {renderColorRow(
            `${config.levelLow}〜${config.levelHigh - 1}% の色`,
            config.colorMedium,
            (id) => onChange({ ...config, colorMedium: id })
          )}
          {renderColorRow(
            `${config.levelLow}% 未満の色`,
            config.colorLow,
            (id) => onChange({ ...config, colorLow: id })
          )}

          <div className="section-row">
            <div className="row-label">
              <label htmlFor="led-blink" className="row-title">
                点灯時間 (ms)
              </label>
            </div>
            <input
              id="led-blink"
              type="number"
              className="input input-sm"
              style={{ width: 92 }}
              min={500}
              max={5000}
              step={250}
              value={config.blinkMs}
              onChange={(e) => onChange({ ...config, blinkMs: Number(e.target.value) || 2000 })}
            />
          </div>
          <div className="section-row wrap-row">
            <label htmlFor="sim-pct" className="row-title">
              点灯色の確認
            </label>
            <div className="slider-control">
              <span className="led-preview" aria-live="polite">
                <span className="swatch-dot" style={{ background: preview.hex }} />
                {preview.name}
              </span>
              <input
                id="sim-pct"
                type="range"
                min={0}
                max={100}
                value={simPct}
                onChange={(e) => setSimPct(Number(e.target.value))}
              />
              <span className="slider-val">{simPct}%</span>
            </div>
          </div>

          <div className="section-row wrap-row">
            <span className="row-desc">変更は、保存して「ビルド & 書込」で左右に書き込むと反映されます</span>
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
