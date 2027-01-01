import { M2R_KEYS, formatBindingLabel, formatBindingSummary } from "../data/m2rLayout";
import type { KeymapMacro } from "../types";

interface KeyboardMapProps {
  bindings: string[];
  macros?: KeymapMacro[];
  selectedIndex: number;
  editKey?: (index: number) => React.ButtonHTMLAttributes<HTMLButtonElement>;
  onSelect: (index: number) => void;
}

const CANVAS_W = 1360;
const CANVAS_H = 535;

export function KeyboardMap({ bindings, macros, selectedIndex, onSelect, editKey }: KeyboardMapProps) {
  return (
    <div className="kb-stage" role="group" aria-label="M2R 物理キーレイアウト">
      {M2R_KEYS.map((k) => {
        const raw = bindings[k.index] ?? "&trans";
        const { main, hold, sub } = formatBindingLabel(raw, macros);
        const summary = formatBindingSummary(raw, macros);
        const isSingle = [...main].length === 1;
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
            className={`kb-key${selectedIndex === k.index ? " selected" : ""}${
              k.isEncoder ? " encoder" : ""
            }`}
            style={{
              left: `${leftPct}%`,
              top: `${topPct}%`,
              width: `${wPct}%`,
              height: `${hPct}%`,
              transform: k.rot !== 0 ? `rotate(${k.rot}deg)` : undefined,
            }}
            onClick={() => onSelect(k.index)}
            {...editKey?.(k.index)}
            title={`${summary} (${raw})`}
            aria-pressed={selectedIndex === k.index}
            aria-label={`${k.side === "L" ? "左" : "右"} R${k.row}C${k.col}${
              k.isEncoder ? " エンコーダ" : ""
            }: ${summary}`}
          >
            {sub && <span className="kb-key-sub">{sub}</span>}
            <span className={mainClass}>{main}</span>
            {hold && <span className="kb-key-hold">{hold}</span>}
          </button>
        );
      })}

      {/* 右手 25mm トラックボールの物理位置インジケータ */}
      <div
        className="kb-trackball"
        aria-hidden="true"
        style={{
          left: `${(960 / CANVAS_W) * 100}%`,
          top: `${(332 / CANVAS_H) * 100}%`,
          width: `${(188 / CANVAS_W) * 100}%`,
          height: `${(188 / CANVAS_H) * 100}%`,
        }}
      />
    </div>
  );
}
