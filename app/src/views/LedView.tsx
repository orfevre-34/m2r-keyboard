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

  const renderSwatchRow = (
    title: string,
    selectedId: number,
    onPick: (id: number) => void
  ) => (
    <div className="section-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 6 }}>
      <span className="row-title">{title}</span>
      <div className="swatch-grid">
        {LED_COLORS.map((c) => (
          <button
            key={c.id}
            type="button"
            className={`swatch-btn${selectedId === c.id ? " active" : ""}`}
            onClick={() => onPick(c.id)}
          >
            <span className="swatch-dot" style={{ background: c.hex }} />
            {c.name}
          </button>
        ))}
      </div>
    </div>
  );

  return (
    <div className="two-col">
      <div className="stage stage-col">
        <div>
          <div className="section-row">
            <div className="row-label">
              <span className="row-title">起動時バッテリー LED インジケータ</span>
              <span className="row-desc">XIAO nRF52840 オンボード RGB LED (zmk-rgbled-widget)</span>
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
                  高残量しきい値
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
                  低残量しきい値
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

          {renderSwatchRow(
            `高残量カラー (${config.levelHigh}%〜100%)`,
            config.colorHigh,
            (id) => onChange({ ...config, colorHigh: id })
          )}
          {renderSwatchRow(
            `中残量カラー (${config.levelLow}%〜${config.levelHigh - 1}%)`,
            config.colorMedium,
            (id) => onChange({ ...config, colorMedium: id })
          )}
          {renderSwatchRow(
            `低残量カラー (${config.levelLow}% 未満)`,
            config.colorLow,
            (id) => onChange({ ...config, colorLow: id })
          )}

          <div className="section-row">
            <div className="row-label">
              <label htmlFor="led-blink" className="row-title">
                残量点灯時間 (ms)
              </label>
              <span className="row-desc">起動時の残量カラー点灯時間（既定 2000ms）</span>
            </div>
            <input
              id="led-blink"
              type="number"
              className="input input-sm mono"
              style={{ width: 92 }}
              min={500}
              max={5000}
              step={250}
              value={config.blinkMs}
              onChange={(e) => onChange({ ...config, blinkMs: Number(e.target.value) || 2000 })}
            />
          </div>
        </div>

        <div className="stage-footer-actions">
          <button
            type="button"
            className={`btn btn-sm${dirty ? " btn-primary" : ""}`}
            onClick={onSaveConfig}
          >
            <Save size={14} strokeWidth={1.75} /> 左右の .conf へ保存
          </button>
        </div>
      </div>

      {/* XIAO オンボード RGB LED ライブシミュレーター */}
      <div className="stage stage-col">
        <div className="row-label" style={{ flex: "none" }}>
          <span className="row-title">XIAO オンボード LED シミュレーター</span>
          <span className="row-desc">スライダーを動かして残量ごとの点灯色を確認できます</span>
        </div>

        <div className="xiao-board">
          <div>
            <div style={{ color: "#e2e8f0", fontWeight: 600 }}>XIAO</div>
            <div>nRF52840</div>
            <div>Plus</div>
          </div>
          <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 6 }}>
            <div
              className="led-bulb"
              style={{
                background: preview.id === 0 ? "#2b3240" : preview.hex,
                boxShadow: preview.id === 0 ? "none" : `0 0 18px 4px ${preview.glow}`,
              }}
            />
            <span>RGB LED</span>
          </div>
        </div>

        <div className="led-threshold-cell">
          <div className="led-threshold-head">
            <label htmlFor="sim-pct" className="row-title">
              テスト残量
            </label>
            <span className="mono" style={{ fontWeight: 600, fontSize: 12.5 }}>
              {simPct}% → {preview.name}
            </span>
          </div>
          <input
            id="sim-pct"
            type="range"
            min={0}
            max={100}
            value={simPct}
            onChange={(e) => setSimPct(Number(e.target.value))}
          />
        </div>

        <p className="row-desc" style={{ margin: 0 }}>
          ※ 黄色は赤+緑の混色です。裸 LED で見分けにくい場合は青・シアン等の単色系が明瞭です。
        </p>
        <p className="row-desc" style={{ margin: "auto 0 0" }}>
          ※ 変更は左右のファームウェア再ビルド・書き込み後に実機へ反映されます。
        </p>
      </div>
    </div>
  );
}
