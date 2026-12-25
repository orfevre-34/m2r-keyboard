import { useEffect, useState, type KeyboardEvent } from "react";

interface HoldTimingProps {
  value: { modMs: number; layerMs: number; preferHold: boolean; dirty: boolean } | null;
  busy: boolean;
  onApply: (modMs: number, layerMs: number, preferHold: boolean, save: boolean) => Promise<void>;
}

const defaults = { modMs: 160, layerMs: 200, preferHold: false };
const ranges = [
  ["modMs", "Ctrl / Shift", "&mt"],
  ["layerMs", "レイヤー", "&lt"],
] as const;

function CtrlTest({ disabled }: { disabled: boolean }) {
  const [feedback, setFeedback] = useState("");

  function test(event: KeyboardEvent<HTMLButtonElement>) {
    const key = event.key.toLowerCase();
    if ((key !== "a" && key !== "c") || event.altKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (event.ctrlKey && key === "c") {
      setFeedback("Ctrl+C を検出");
    } else if (!event.ctrlKey && key === "a") {
      setFeedback("a を検出");
    } else if (!event.ctrlKey && key === "c") {
      setFeedback((last) => last === "a を検出" ? "a → c（Ctrl なし）" : "c（Ctrl なし）");
    }
  }

  return (
    <div className="section-row wrap-row">
      <div className="row-label">
        <span className="row-title">Ctrl+C テスト</span>
        <span className="row-desc">テスト欄を選び、A（Ctrl）を押しながら C を押してください。</span>
      </div>
      <button
        type="button"
        className="btn btn-sm"
        disabled={disabled}
        onClick={(event) => event.currentTarget.focus()}
        onFocus={() => setFeedback("入力待ち…")}
        onBlur={() => setFeedback("")}
        onKeyDown={test}
      >
        <span aria-live="polite">{feedback || "テスト欄を選択"}</span>
      </button>
    </div>
  );
}

export function HoldTiming({ value, busy, onApply }: HoldTimingProps) {
  const { modMs, layerMs, preferHold } = value ?? defaults;
  const available = value !== null;
  const disabled = !available || busy;
  const [draft, setDraft] = useState({ modMs, layerMs, preferHold });
  const [failed, setFailed] = useState(false);

  // 本体の再取得や保存状態だけの変化では編集中の値を上書きしない。
  useEffect(() => {
    setDraft({ modMs, layerMs, preferHold });
    setFailed(false);
  }, [available, modMs, layerMs, preferHold]);

  async function apply(save: boolean) {
    setFailed(false);
    try {
      await onApply(draft.modMs, draft.layerMs, draft.preferHold, save);
    } catch {
      setFailed(true);
    }
  }

  return (
    <section className="stage stage-col" aria-label="長押し判定">
      <div className="section-row wrap-row">
        <div className="row-label">
          <span className="row-title">長押し判定</span>
          <span className="row-desc">
            {available
              ? "時間を短くすると、長押しが早く確定します。"
              : "キーボードの接続を確認し、対応ファームウェアに更新してください。"}
          </span>
        </div>
        <button type="button" className="btn btn-sm" disabled={disabled} onClick={() => setDraft(defaults)}>
          初期値に戻す
        </button>
      </div>
      {ranges.map(([key, title, behavior]) => (
        <div className="section-row wrap-row" key={key}>
          <label className="row-title" htmlFor={`hold-${key}`}>
            {title} <span className="row-desc mono">{behavior}</span>
          </label>
          <div className="slider-control">
            <input
              id={`hold-${key}`}
              type="range"
              min={80}
              max={350}
              step={10}
              disabled={disabled}
              value={draft[key]}
              aria-valuetext={`${draft[key]} ミリ秒`}
              onChange={(event) => setDraft({ ...draft, [key]: event.currentTarget.valueAsNumber })}
            />
            <span className="slider-val">{draft[key]} ms</span>
          </div>
        </div>
      ))}
      <div className="section-row">
        <div className="row-label">
          <span className="row-title" id="hold-priority">同時押しで修飾キーを優先</span>
          <span className="row-desc" id="hold-priority-desc">
            Ctrl+C が「ac」になるときはオンにします。A を押したまま C を押すとすぐ Ctrl+C になります。Shift などにも適用され、速い文字入力が同時押しになることがあります。
          </span>
        </div>
        <button
          type="button"
          role="switch"
          className="toggle"
          aria-labelledby="hold-priority"
          aria-describedby="hold-priority-desc"
          aria-checked={draft.preferHold}
          disabled={disabled}
          onClick={() => setDraft({ ...draft, preferHold: !draft.preferHold })}
        />
      </div>
      <div className="section-row wrap-row">
        <div className="row-label">
          {value?.dirty && <span className="row-title">本体で試用中・未保存</span>}
          <span className="row-desc">「試す」で一時的に反映します。再起動後も使うには「本体に保存」を押してください。</span>
          {available && failed && <span role="alert" className="row-desc">設定を反映できませんでした。</span>}
        </div>
        <div className="row-control">
          <button type="button" className="btn btn-sm" disabled={disabled} onClick={() => apply(false)}>
            試す
          </button>
          <button type="button" className="btn btn-sm btn-accent" disabled={disabled} onClick={() => apply(true)}>
            本体に保存
          </button>
        </div>
      </div>
      <CtrlTest disabled={disabled} />
    </section>
  );
}
