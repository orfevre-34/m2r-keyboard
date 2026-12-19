import { useEffect, useState } from "react";
import { ArrowRight, Plus, Save, Trash2, X } from "lucide-react";
import {
  MACRO_STEP_PRESETS,
  formatBindingSummary,
  textToMacroBindings,
  tryDecodeMacroText,
} from "../data/m2rLayout";
import type { KeymapMacro } from "../types";

interface MacroViewProps {
  live: boolean;
  macros: KeymapMacro[];
  onChange: (next: KeymapMacro[]) => void;
  onSaveConfig: () => void;
  onJumpToKeymap: () => void;
  dirty: boolean;
}

type EditorMode = "text" | "steps";

function nextMacroId(macros: KeymapMacro[], live: boolean): string {
  const used = new Set(macros.map((m) => m.id));
  for (let i = 1; i <= 99; i++) {
    const candidate = live ? `m2r_live${i}` : `m2r_m${i}`;
    if (!used.has(candidate)) return candidate;
  }
  return `m2r_m${Date.now().toString().slice(-4)}`;
}

function macroPreview(m: KeymapMacro): string {
  const decoded = tryDecodeMacroText(m.bindings);
  if (decoded && decoded.text.length > 0) {
    const body = decoded.text.replace(/\n/g, "↵");
    return `"${body}"${decoded.appendEnter ? " + Enter" : ""}`;
  }
  if (m.bindings.length === 0) return "（未設定）";
  return m.bindings.map((b) => formatBindingSummary(b)).join(" → ");
}

export function MacroView({
  live,
  macros,
  onChange,
  onSaveConfig,
  onJumpToKeymap,
  dirty,
}: MacroViewProps) {
  const [selectedId, setSelectedId] = useState<string | null>(macros[0]?.id ?? null);
  const [mode, setMode] = useState<EditorMode>("text");
  const [textDraft, setTextDraft] = useState("");
  const [prependEisu, setPrependEisu] = useState(true);
  const [appendEnter, setAppendEnter] = useState(false);
  const [unsupportedChars, setUnsupportedChars] = useState<string[]>([]);
  const [stepInput, setStepInput] = useState("");

  const selected = macros.find((m) => m.id === selectedId) ?? macros[0] ?? null;
  const activeId = selected?.id ?? null;

  // マクロ選択が切り替わったら入力欄を同期
  useEffect(() => {
    if (!selected) return;
    setSelectedId(selected.id);
    const decoded = tryDecodeMacroText(selected.bindings);
    if (decoded) {
      setMode("text");
      setTextDraft(decoded.text);
      setPrependEisu(decoded.prependEisu);
      setAppendEnter(decoded.appendEnter);
      setUnsupportedChars([]);
    } else {
      setMode("steps");
      setUnsupportedChars([]);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeId]);

  const updateSelected = (patch: Partial<KeymapMacro>) => {
    if (!selected) return;
    onChange(macros.map((m) => (m.id === selected.id ? { ...m, ...patch } : m)));
  };

  const applyTextEdit = (nextText: string, nextEisu: boolean, nextEnter: boolean) => {
    setTextDraft(nextText);
    setPrependEisu(nextEisu);
    setAppendEnter(nextEnter);
    const { bindings, unsupportedChars: bad } = textToMacroBindings(nextText, {
      prependEisu: nextEisu,
      appendEnter: nextEnter,
    });
    setUnsupportedChars(bad);
    updateSelected({ bindings });
  };

  const createMacro = (preset?: {
    displayName: string;
    text?: string;
    prependEisu?: boolean;
    appendEnter?: boolean;
    bindings?: string[];
  }) => {
    const id = nextMacroId(macros, live);
    let bindings = preset?.bindings ?? [];
    if (preset?.text !== undefined) {
      bindings = textToMacroBindings(preset.text, {
        prependEisu: preset.prependEisu ?? true,
        appendEnter: preset.appendEnter ?? false,
      }).bindings;
    }
    const created: KeymapMacro = {
      id,
      displayName: preset?.displayName ?? `マクロ ${macros.length + 1}`,
      waitMs: 10,
      tapMs: 10,
      bindings,
    };
    onChange([...macros, created]);
    setSelectedId(id);
  };

  const deleteMacro = (id: string) => {
    const next = macros.filter((m) => m.id !== id);
    onChange(next);
    if (selectedId === id) {
      setSelectedId(next[0]?.id ?? null);
    }
  };

  const appendStep = (code: string) => {
    if (!selected || !code.trim()) return;
    updateSelected({ bindings: [...selected.bindings, code.trim()] });
  };

  const removeStep = (stepIdx: number) => {
    if (!selected) return;
    updateSelected({ bindings: selected.bindings.filter((_, i) => i !== stepIdx) });
  };

  return (
    <div className="two-col">
      {/* 左カラム: 登録済みマクロ一覧 */}
      <div className="stage stage-col">
        <div className="section-row" style={{ paddingTop: 0 }}>
          <div className="row-label">
            <span className="row-title">{live ? "本体マクロ" : "PC側マクロ"} ({macros.length}{live && "/8"})</span>
            <span className="row-desc">
              作成したマクロはキーマップ画面の「マクロ」カテゴリから任意のキーに割り当てられます
            </span>
          </div>
          <button type="button" className="btn btn-sm btn-primary" disabled={live && macros.length >= 8} onClick={() => createMacro()}>
            <Plus size={14} strokeWidth={1.5} /> 新規作成
          </button>
        </div>

        {macros.length === 0 ? (
          <div className="macro-empty">
            <p className="row-desc" style={{ margin: 0 }}>
              まだマクロが登録されていません。メールアドレス・よく使うコマンドの自動入力や、複数ショートカットの連続実行を作成できます。
            </p>
            <div className="picker-grid">
              <button
                type="button"
                className="btn btn-sm"
                onClick={() =>
                  createMacro({
                    displayName: "定型テキスト",
                    text: "example@gmail.com",
                    prependEisu: true,
                    appendEnter: false,
                  })
                }
              >
                <Plus size={14} strokeWidth={1.5} /> 文字列入力サンプルを作る
              </button>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() =>
                  createMacro({
                    displayName: "コピペ切替",
                    bindings: ["&kp LC(C)", "&kp LA(TAB)", "&kp LC(V)"],
                  })
                }
              >
                <Plus size={14} strokeWidth={1.5} /> ショートカット列サンプルを作る
              </button>
            </div>
          </div>
        ) : (
          <div className="macro-list" role="listbox" aria-label="マクロ一覧">
            {macros.map((m) => {
              const isSel = selected?.id === m.id;
              return (
                <div
                  key={m.id}
                  role="option"
                  tabIndex={0}
                  aria-selected={isSel}
                  className={`macro-item${isSel ? " selected" : ""}`}
                  onClick={() => setSelectedId(m.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setSelectedId(m.id);
                    }
                  }}
                >
                  <div className="macro-item-main">
                    <div className="macro-item-head">
                      <span className="row-title">{m.displayName || m.id}</span>
                      <span className="keycap">&amp;{m.id}</span>
                    </div>
                    <span className="macro-item-preview">{macroPreview(m)}</span>
                  </div>
                  <button
                    type="button"
                    className="btn btn-sm btn-ghost btn-icon"
                    aria-label={`${m.displayName || m.id} を削除`}
                    title="マクロを削除"
                    onClick={(e) => {
                      e.stopPropagation();
                      deleteMacro(m.id);
                    }}
                  >
                    <Trash2 size={14} strokeWidth={1.5} />
                  </button>
                </div>
              );
            })}
          </div>
        )}

        <div className="stage-footer-actions">
          <button type="button" className="btn btn-sm" onClick={onJumpToKeymap}>
            キーマップで割り当てる <ArrowRight size={14} strokeWidth={1.5} />
          </button>
          {!live && <button
            type="button"
            className={`btn btn-sm${dirty ? " btn-primary" : ""}`}
            onClick={onSaveConfig}
          >
            <Save size={14} strokeWidth={1.5} /> m2r.keymap へ保存
          </button>}
        </div>
      </div>

      {/* 右カラム: 選択中マクロのエディタ */}
      <div className="stage stage-col">
        {!selected ? (
          <div className="macro-empty">
            <span className="row-title">マクロを選択または新規作成してください</span>
            <span className="row-desc">
              左の「新規作成」から文字列の自動入力やショートカット列を追加できます。
            </span>
          </div>
        ) : (
          <>
            <div className="section-row wrap-row" style={{ paddingTop: 0 }}>
              <div className="inline-field" style={{ flex: 1 }}>
                <label htmlFor="macro-name" className="row-title">
                  マクロ名
                </label>
                <input
                  id="macro-name"
                  className="input input-sm"
                  value={selected.displayName}
                  onChange={(e) => updateSelected({ displayName: e.target.value })}
                  placeholder="例: メールアドレス"
                />
              </div>
              <span className="keycap keycap-accent">&amp;{selected.id}</span>
            </div>

            <div className="segment" role="tablist" aria-label="マクロ編集モード">
              <button
                type="button"
                role="tab"
                aria-selected={mode === "text"}
                className={`segment-btn${mode === "text" ? " active" : ""}`}
                onClick={() => {
                  const decoded = tryDecodeMacroText(selected.bindings);
                  if (decoded) {
                    setTextDraft(decoded.text);
                    setPrependEisu(decoded.prependEisu);
                    setAppendEnter(decoded.appendEnter);
                  } else {
                    setTextDraft("");
                    setPrependEisu(true);
                    setAppendEnter(false);
                  }
                  setUnsupportedChars([]);
                  setMode("text");
                }}
              >
                文字列を自動入力
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={mode === "steps"}
                className={`segment-btn${mode === "steps" ? " active" : ""}`}
                onClick={() => setMode("steps")}
              >
                キー・ショートカット列
              </button>
            </div>

            {mode === "text" ? (
              <div className="stage-col" style={{ gap: 10 }}>
                <label className="stage-col" style={{ gap: 4 }}>
                  <span className="row-desc">
                    入力する半角英数字・記号（改行は Enter に変換されます）
                  </span>
                  <textarea
                    className="macro-textarea mono"
                    rows={3}
                    value={textDraft}
                    onChange={(e) => applyTextEdit(e.target.value, prependEisu, appendEnter)}
                    placeholder="user@example.com"
                  />
                </label>

                {unsupportedChars.length > 0 && (
                  <div className="notice-inline" style={{ color: "var(--status-amber)" }}>
                    非対応文字（全角等）はスキップされます: {unsupportedChars.join(" ")}
                  </div>
                )}

                <div className="section-row">
                  <div className="row-label">
                    <span className="row-title">先頭に「英数 (LANG2)」を挟む</span>
                    <span className="row-desc">
                      日本語入力（IME ON）の状態でも確実に半角で入力します
                    </span>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prependEisu}
                    aria-label="先頭に英数を挟む"
                    className="toggle"
                    onClick={() => applyTextEdit(textDraft, !prependEisu, appendEnter)}
                  />
                </div>

                <div className="section-row">
                  <div className="row-label">
                    <span className="row-title">末尾に Enter を押す</span>
                    <span className="row-desc">コマンド実行やフォーム送信を同時に行います</span>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={appendEnter}
                    aria-label="末尾にEnterを押す"
                    className="toggle"
                    onClick={() => applyTextEdit(textDraft, prependEisu, !appendEnter)}
                  />
                </div>
              </div>
            ) : (
              <div className="stage-col" style={{ gap: 10 }}>
                <div className="row-label" style={{ flex: "none" }}>
                  <span className="row-title">実行ステップ ({selected.bindings.length})</span>
                  <span className="row-desc">
                    下のボタンから追加し、チップの × で削除できます
                  </span>
                </div>

                <div className="macro-steps">
                  {selected.bindings.length === 0 ? (
                    <span className="row-desc">ステップがまだありません</span>
                  ) : (
                    selected.bindings.map((step, i) => (
                      <span key={`${step}-${i}`} className="macro-step-chip">
                        <span>{formatBindingSummary(step)}</span>
                        <button
                          type="button"
                          className="macro-step-del"
                          aria-label={`${formatBindingSummary(step)} を削除`}
                          onClick={() => removeStep(i)}
                        >
                          <X size={12} strokeWidth={1.5} />
                        </button>
                      </span>
                    ))
                  )}
                </div>

                <div className="picker-grid">
                  {MACRO_STEP_PRESETS.map((p) => (
                    <button
                      key={p.code}
                      type="button"
                      className="picker-chip"
                      onClick={() => appendStep(p.code)}
                    >
                      + {p.label}
                    </button>
                  ))}
                </div>

                <form
                  className="inline-field"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (stepInput.trim()) {
                      appendStep(stepInput);
                      setStepInput("");
                    }
                  }}
                >
                  <input
                    className="input input-sm mono"
                    aria-label="ZMK キー式を追加"
                    value={stepInput}
                    onChange={(e) => setStepInput(e.target.value)}
                    placeholder="カスタム追加 (例: &kp LG(L))"
                  />
                  <button type="submit" className="btn btn-sm">
                    追加
                  </button>
                  {selected.bindings.length > 0 && (
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => updateSelected({ bindings: [] })}
                    >
                      全消去
                    </button>
                  )}
                </form>
              </div>
            )}

            {/* 送信タイミング & 生成コード確認 */}
            <div className="gesture-params-row">
              <label className="inline-field">
                <span className="row-desc">キー間隔 wait-ms</span>
                <input
                  type="number"
                  className="input input-sm mono"
                  min={0}
                  max={500}
                  step={5}
                  value={selected.waitMs}
                  onChange={(e) => updateSelected({ waitMs: Number(e.target.value) || 0 })}
                />
              </label>
              <label className="inline-field">
                <span className="row-desc">押下時間 tap-ms</span>
                <input
                  type="number"
                  className="input input-sm mono"
                  min={0}
                  max={500}
                  step={5}
                  value={selected.tapMs}
                  onChange={(e) => updateSelected({ tapMs: Number(e.target.value) || 0 })}
                />
              </label>
            </div>

            <div className="macro-code-preview mono">
              {selected.bindings.length > 0 ? selected.bindings.join(" ") : "&none"}
            </div>

            <p className="row-desc" style={{ margin: 0 }}>
              {live ? "本体保存後は再ビルド不要です。&kp のみ、各100ステップまで。名前を含む全体で512バイト。削除後のスロット再利用時はキー割り当てを確認してください。" : "保存後に「ビルド & 書込」から右側（m2r_right.uf2）を再ビルドして実機へ反映します"}
            </p>
          </>
        )}
      </div>
    </div>
  );
}
