import { useEffect, useRef, useState } from "react";

export interface LayerOption {
  id: number;
  label: string;
  /** 選べない理由 (短い表示と、マウスを重ねたときの説明) */
  blocked?: { short: string; detail: string } | null;
}

interface LayerSelectProps {
  label: string;
  options: LayerOption[];
  selected: number[];
  disabled?: boolean;
  /** 最後の 1 つを外せないようにする */
  required?: boolean;
  onToggle: (id: number) => void;
}

/** 複数のレイヤーを選ぶドロップダウン。閉じている間は、選んだレイヤーだけを表示する */
export function LayerSelect({ label, options, selected, disabled, required, onToggle }: LayerSelectProps) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const chosen = options.filter((o) => !o.blocked && selected.includes(o.id));
  const summary = chosen.map((o) => o.label).join("、") || "なし";

  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", close);
    return () => document.removeEventListener("pointerdown", close);
  }, [open]);

  return (
    <div
      ref={root}
      className="layer-select"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.stopPropagation();
        setOpen(false);
        button.current?.focus();
      }}
      onBlur={(e) => {
        if (e.relatedTarget && !root.current?.contains(e.relatedTarget)) setOpen(false);
      }}
    >
      <button
        ref={button}
        type="button"
        className="select input-sm"
        aria-expanded={open}
        aria-label={`${label}: ${summary}`}
        title={summary}
        disabled={disabled}
        onClick={() => setOpen(!open)}
      >
        {summary}
      </button>
      {open && (
        <div className="layer-select-menu" role="group" aria-label={label}>
          {options.map((o) => {
            const checked = chosen.includes(o);
            return (
              <label key={o.id} title={o.blocked?.detail}>
                <input
                  type="checkbox"
                  checked={checked}
                  disabled={disabled || !!o.blocked || (required && checked && chosen.length === 1)}
                  onChange={() => onToggle(o.id)}
                />
                <span>{o.label}</span>
                {o.blocked && <span className="row-desc">{o.blocked.short}</span>}
              </label>
            );
          })}
        </div>
      )}
    </div>
  );
}
