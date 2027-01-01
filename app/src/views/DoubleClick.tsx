import { useEffect, useRef, useState } from "react";
import { Copy, Plus, Trash2, Undo2, X } from "lucide-react";
import { KeyboardMap } from "../components/KeyboardMap";
import {
  alphabet,
  alternateBinding,
  deviceLayout,
  letterIndex,
  libraryKey,
  presets,
  readLibrary,
  swapKeys,
  type Layout,
  type LayoutLibrary,
} from "../data/alphabet";
import type { EncoderLiveState } from "../types";

export function useLayouts(
  bindings: string[],
  assignment: EncoderLiveState["doubleClick"],
  busy: boolean,
  save: (alternate: boolean, keys: string) => Promise<void>,
  notify: (text: string) => void,
) {
  const [lib, setLib] = useState(readLibrary);
  const [editing, setEditing] = useState<string | null>(null);
  const [error, setError] = useState("");
  const device = assignment && deviceLayout(lib, assignment[1]);
  const active = assignment?.[0] ? device : null;
  const layouts = [...presets, ...lib.items];
  if (device?.id === "device") layouts.push(device);

  function store(next: LayoutLibrary) {
    try {
      localStorage.setItem(libraryKey, JSON.stringify(next));
      setLib(next);
      setError("");
      return true;
    } catch {
      setError("この端末に保存できませんでした。空き容量を確認してください。");
      return false;
    }
  }

  async function apply(layout?: Layout) {
    if (!assignment || busy) return;
    setError("");
    try {
      await save(Boolean(layout), layout?.keys ?? assignment[1]);
      if (layout && layout.id !== "device" && !store({ ...lib, assigned: layout })) {
        setError("本体に割り当てましたが、配列名をこの端末に保存できませんでした。");
        return;
      }
      notify("ダブルクリックの動作を本体に保存しました");
    } catch (e) {
      setError(String(e));
    }
  }

  function open() {
    setError("");
    setEditing(device && device.keys !== alphabet ? device.id : (lib.items[0]?.id ?? "onishi"));
  }

  const controls = (
    <div className="section-row wrap-row">
      <div className="row-label">
        <span className="row-title">左エンコーダーのダブルクリック</span>
        <span className="row-desc">
          {assignment ? "選ぶと本体に保存します。" : "右側を v0.24.0 以降に更新して接続してください。"}
        </span>
        {error && !editing && <span role="alert">{error}</span>}
      </div>
      <div className="row-control">
        <select
          className="select input-sm"
          style={{ maxWidth: 210 }}
          aria-label="ダブルクリックの動作"
          disabled={!assignment || busy}
          value={assignment ? (active?.id ?? "game") : ""}
          onChange={(e) => void apply(layouts.find((l) => l.id === e.target.value))}
        >
          {!assignment && <option value="">未接続・未対応</option>}
          <option value="game">ゲームモード</option>
          <optgroup label="英字配列">
            {layouts
              .filter((l) => l.keys !== alphabet)
              .map((l) => (
                <option key={l.id} value={l.id}>
                  {l.name}
                </option>
              ))}
          </optgroup>
        </select>
        <button className="btn btn-sm" disabled={busy} onClick={open}>
          配列を管理
        </button>
      </div>
    </div>
  );

  return {
    open,
    controls,
    active,
    editor: editing && (
      <LayoutEditor
        bindings={bindings}
        layouts={layouts}
        id={editing}
        select={setEditing}
        active={active?.id}
        error={error}
        busy={busy}
        connected={!!assignment}
        apply={apply}
        save={(items) => store({ ...lib, items })}
        close={() => {
          setEditing(null);
          setError("");
        }}
      />
    ),
  };
}

interface EditorProps {
  layouts: Layout[];
  id: string;
  active?: string;
  select: (id: string) => void;
  save: (items: Layout[]) => boolean;
  close: () => void;
  connected: boolean;
  busy: boolean;
  apply: (layout: Layout) => Promise<void>;
  error: string;
  bindings: string[];
}

function LayoutEditor({
  layouts,
  id,
  active,
  select,
  save,
  close,
  connected,
  busy,
  apply,
  error,
  bindings,
}: EditorProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const name = useRef<HTMLInputElement>(null);
  const drag = useRef<number | null>(null);
  const [selected, setSelected] = useState(-1);
  const [history, setHistory] = useState<string[]>([]);
  const [removing, setRemoving] = useState(false);
  const [warning, setWarning] = useState("");
  const current = layouts.find((l) => l.id === id) ?? layouts[0];
  const items = layouts.filter((l) => l.id !== "device" && !presets.includes(l));
  const custom = items.includes(current);
  const indices = bindings.map((b, i) => (i === 15 ? -1 : letterIndex(b)));
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  function choose(next: string) {
    drag.current = null;
    select(next);
    setSelected(-1);
    setHistory([]);
    setRemoving(false);
    setWarning("");
  }
  function duplicate(source: Layout, keys = source.keys, focus = true) {
    const stem = source.id === "base" ? "新しい配列" : source.name.slice(0, 18) + " のコピー";
    let title = stem;
    for (let i = 2; layouts.some((l) => l.name === title); i++) title = stem + " " + i;
    const copy = { id: crypto.randomUUID(), name: title, keys };
    if (!save([...items, copy])) return;
    choose(copy.id);
    if (focus) requestAnimationFrame(() => name.current?.select());
    else setHistory([source.keys]);
  }
  function update(changes: Partial<Layout>) {
    return save(items.map((l) => (l === current ? { ...l, ...changes } : l)));
  }
  function swap(from: number, to: number) {
    const keys = swapKeys(current.keys, from, to);
    if (keys === current.keys) return;
    if (!custom) duplicate(current, keys, false);
    else if (update({ keys })) setHistory([...history, current.keys]);
    setSelected(-1);
  }
  function rename(input: HTMLInputElement) {
    const title = input.value.trim();
    if (!title || layouts.some((l) => l !== current && l.name === title)) {
      setWarning("ほかの配列と異なる名前を入力してください。");
      input.value = current.name;
    } else if (title !== current.name) {
      input.value = title;
      if (!update({ name: title })) input.value = current.name;
      setWarning("");
    }
  }
  return (
    <dialog
      className="m2r-dialog layouts"
      ref={dialog}
      aria-label="英字配列"
      onClose={close}
      onCancel={(e) => {
        if (busy) e.preventDefault();
      }}
    >
      <header>
        <h1>英字配列</h1>
        <button className="btn btn-sm" onClick={() => duplicate(presets[1])} disabled={busy}>
          <Plus size={14} />
          新規
        </button>
        <button
          className="btn btn-sm btn-icon btn-ghost"
          aria-label="閉じる"
          disabled={busy}
          onClick={() => dialog.current?.close()}
        >
          <X size={17} />
        </button>
      </header>
      <div className="layouts-body">
        <aside>
          {layouts.map((l, i) => (
            <div key={l.id}>
              {(i === 0 || i === 2 || l.id === "device") && (
                <small>{i === 0 ? "プリセット" : l.id === "device" ? "本体" : "この端末"}</small>
              )}
              <button
                aria-pressed={current === l}
                onClick={() => choose(l.id)}
                disabled={busy}
                title={l.name}
              >
                <span>{l.name}</span>
                {active === l.id && <small>割当中</small>}
              </button>
            </div>
          ))}
        </aside>
        <section>
          <header>
            {custom ? (
              <input
                key={current.id}
                ref={name}
                className="input"
                aria-label="配列名"
                maxLength={28}
                disabled={busy}
                defaultValue={current.name}
                onBlur={(e) => rename(e.currentTarget)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter") e.currentTarget.blur();
                  if (e.key === "Escape") {
                    e.preventDefault();
                    e.currentTarget.value = current.name;
                    e.currentTarget.blur();
                  }
                }}
              />
            ) : (
              <strong>{current.name}</strong>
            )}
            <button className="btn btn-sm" disabled={busy} onClick={() => duplicate(current)}>
              <Copy size={14} />
              複製
            </button>
            <button
              className="btn btn-sm"
              disabled={busy || !history.length}
              onClick={() => {
                if (update({ keys: history[history.length - 1] })) setHistory(history.slice(0, -1));
              }}
            >
              <Undo2 size={14} />
              元に戻す
            </button>
            {custom && (
              <button
                className="btn btn-sm btn-icon"
                aria-label="削除"
                disabled={busy}
                onClick={() => setRemoving(true)}
              >
                <Trash2 size={14} />
              </button>
            )}
          </header>
          <div className="layout-board">
            <KeyboardMap
              bindings={bindings.map((b, i) =>
                indices[i] < 0 ? b : alternateBinding(b.trim(), current.keys),
              )}
              selectedIndex={selected}
              onSelect={(i) => setSelected(i)}
              editKey={(i) => ({
                disabled: busy || indices[i] < 0,
                draggable: !busy && indices[i] >= 0,
                onKeyDown: (e) => {
                  if (
                    e.metaKey ||
                    e.altKey ||
                    e.ctrlKey ||
                    e.nativeEvent.isComposing ||
                    !/^[a-z]$/i.test(e.key)
                  )
                    return;
                  e.preventDefault();
                  if (!e.repeat) swap(indices[i], current.keys.indexOf(e.key.toUpperCase()));
                },
                onClick: (e) => {
                  e.currentTarget.focus();
                  setSelected(i);
                },
                onBlur: () => setSelected(-1),
                onDragStart: (e) => {
                  drag.current = indices[i];
                  e.dataTransfer.setData("text/plain", current.keys[indices[i]]);
                },
                onDragOver: (e) => {
                  if (drag.current !== null && indices[i] >= 0) {
                    e.preventDefault();
                    setSelected(i);
                  }
                },
                onDrop: (e) => {
                  e.preventDefault();
                  if (drag.current !== null) swap(drag.current, indices[i]);
                  drag.current = null;
                },
                onDragEnd: () => {
                  drag.current = null;
                  setSelected(-1);
                },
              })}
            />
          </div>
          <span className="row-desc">
            英字をドラッグして交換するか、キーを選んで希望の英字を入力します。記号と長押しはそのままです。
          </span>
          <span className="row-desc">
            {custom
              ? "配列名は上の欄で変更できます。編集内容はこの端末に自動保存します。"
              : "編集すると、この端末にコピーを作成します。"}
          </span>
        </section>
      </div>
      <footer>
        {removing ? (
          <>
            <span>「{current.name}」をこの端末から削除しますか？</span>
            <button className="btn" onClick={() => setRemoving(false)}>
              キャンセル
            </button>
            <button
              className="btn"
              onClick={() => {
                if (save(items.filter((l) => l !== current))) choose("onishi");
              }}
            >
              削除
            </button>
          </>
        ) : (
          <>
            <span role="status">
              {error ||
                warning ||
                (!connected
                  ? "本体への保存には対応する右側の接続が必要です。"
                  : current.keys === alphabet
                    ? "通常配列と同じです。英字を交換すると割り当てられます。"
                    : active === current.id
                      ? "左エンコーダーのダブルクリックに割り当て済みです。"
                      : "本体には切り替え先を1つ保存できます。")}
            </span>
            <button
              className="btn btn-primary"
              disabled={!connected || busy || current.keys === alphabet || active === current.id}
              onClick={() => void apply(current)}
            >
              ダブルクリックに割り当てる
            </button>
          </>
        )}
      </footer>
    </dialog>
  );
}
