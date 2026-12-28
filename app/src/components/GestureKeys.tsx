import { useState } from "react";
import {
  buildOsKpBinding,
  formatBindingSummary,
  labelForKeycode,
  parseOsKpBinding,
} from "../data/m2rLayout";

const DIRECTIONS = [
  ["up", "上"],
  ["down", "下"],
  ["left", "左"],
  ["right", "右"],
] as const;

type Direction = (typeof DIRECTIONS)[number][0];

/** ふだんは読める名前 (Ctrl+T) を表示し、編集中だけ ZMK のコード (LC(T)) を表示する */
function KeyField({ label, code, name, wide, onCommit }: {
  label: string;
  code: string;
  name: string;
  wide?: boolean;
  onCommit: (text: string) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <input
      className={`input input-sm${draft !== null ? " mono" : ""}${wide ? " wide" : ""}`}
      aria-label={label}
      title={code}
      spellCheck={false}
      value={draft ?? name}
      onFocus={() => setDraft(code)}
      onChange={(e) => setDraft(e.target.value)}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Enter" && draft !== null) {
          const text = draft.trim();
          if (text && text !== code) onCommit(text);
        } else if (e.key === "Escape") setDraft(code);
      }}
      onBlur={() => {
        const text = draft?.trim();
        if (text && text !== code) onCommit(text);
        setDraft(null);
      }}
    />
  );
}

/** 上下左右 × Windows / macOS の割り当て表。両方が同じなら &kp、違えば &os_kp で保存する */
export function GestureKeys({ title, bindings, onChange }: {
  title: string;
  bindings: Record<Direction, string>;
  onChange: (dir: Direction, binding: string) => void;
}) {
  return (
    <div className="gesture-keys">
      <span />
      <span className="row-desc">Windows</span>
      <span className="row-desc">macOS</span>
      {DIRECTIONS.map(([dir, dirLabel]) => {
        const raw = bindings[dir];
        const keys = parseOsKpBinding(raw);
        const commit = (text: string, os?: "windows" | "macos") => {
          // & で始まる入力は、マクロなども指定できるように式全体として扱う
          if (text.startsWith("&")) return onChange(dir, text);
          const code = text.replace(/\s+/g, "");
          if (!keys || !os) return onChange(dir, `&kp ${code}`);
          onChange(dir, os === "windows"
            ? buildOsKpBinding(code, keys.macKey)
            : buildOsKpBinding(keys.winKey, code));
        };
        return [
          <span key={dir} className="gesture-keys-dir">{dirLabel}</span>,
          ...(keys
            ? (["windows", "macos"] as const).map((os) => {
                const code = os === "windows" ? keys.winKey : keys.macKey;
                return (
                  <KeyField
                    key={dir + os}
                    label={`${title} ${dirLabel} ${os === "windows" ? "Windows" : "macOS"}`}
                    code={code}
                    name={labelForKeycode(code, os)}
                    onCommit={(text) => commit(text, os)}
                  />
                );
              })
            : [
                <KeyField
                  key={`${dir}raw`}
                  label={`${title} ${dirLabel}`}
                  code={raw}
                  name={formatBindingSummary(raw)}
                  wide
                  onCommit={(text) => commit(text)}
                />,
              ]),
        ];
      })}
    </div>
  );
}
