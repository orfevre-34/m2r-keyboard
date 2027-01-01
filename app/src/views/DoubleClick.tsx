import { useRef, useState } from "react";
import type { EncoderLiveState } from "../types";

import { alphabet, onishi, rows } from "../data/alphabet";

const storageKey = "m2r.alternateAlphabet";

function localKeys() {
  let keys;
  try { keys = localStorage.getItem(storageKey); } catch { return null; }
  return keys && [...keys].sort().join("") === alphabet ? keys : null;
}

interface Props {
  assignment: EncoderLiveState["doubleClick"];
  busy: boolean;
  onSave: (alternate: boolean, keys: string) => Promise<void>;
}

export function DoubleClick({ assignment, busy, onSave }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [alternate, setAlternate] = useState(false);
  const [keys, setKeys] = useState(onishi);
  const [selected, setSelected] = useState<number | null>(null);
  const [message, setMessage] = useState("");

  function choose(next: string) {
    setKeys(next);
    setSelected(null);
    setMessage("");
  }

  function open() {
    setAlternate(assignment?.[0] ?? true);
    choose(assignment && assignment[1] !== alphabet ? assignment[1] : localKeys() ?? onishi);
    dialog.current?.showModal();
  }

  function swap(index: number) {
    if (selected === null) {
      setSelected(index);
      return;
    }
    const next = [...keys];
    [next[index], next[selected]] = [next[selected], next[index]];
    choose(next.join(""));
  }

  async function save() {
    try {
      await onSave(alternate, !alternate && assignment ? assignment[1] : keys);
      dialog.current?.close();
    } catch (e) {
      setMessage(String(e));
    }
  }

  return (
    <div className="section-row">
      <div className="row-label">
        <span className="row-title">左エンコーダーのダブルクリック</span>
        <span className="row-desc">
          {assignment ? (assignment[0] ? "英字配列の切り替え" : "ゲームモード") :
            "本体への保存には、対応する右側ファームウェアと接続が必要です。"}
        </span>
      </div>
      <button className="btn btn-sm" onClick={open} disabled={busy}>動作を設定</button>
      <dialog ref={dialog} className="m2r-dialog alphabet-dialog" aria-labelledby="double-click-title"
        onCancel={e => { if (busy) e.preventDefault(); }}>
        <h1 id="double-click-title">左エンコーダーのダブルクリック</h1>
        <select className="select" aria-label="ダブルクリックの動作" value={Number(alternate)}
          onChange={e => { setAlternate(e.target.value === "1"); setMessage(""); setSelected(null); }}>
          <option value="0">ゲームモード</option>
          <option value="1">英字配列の切り替え</option>
        </select>
        {alternate ? <>
          <p>ベースレイヤーの英字だけを切り替えます。記号と長押しの動作は変わりません。もう一度ダブルクリックすると元に戻ります。</p>
          <div className="row-control">
            <button className="btn btn-sm" onClick={() => choose(onishi)}>大西配列（記号固定）</button>
            <button className="btn btn-sm" disabled={!localKeys()} onClick={() => choose(localKeys() ?? onishi)}>ローカルから読込</button>
            <button className="btn btn-sm" onClick={() => choose(alphabet)}>QWERTY</button>
          </div>
          <div className="alphabet-grid">
            {rows.map(row => <div key={row}>
              {[...row].map(key => {
                const index = alphabet.indexOf(key);
                return <button key={key} className="btn" aria-pressed={selected === index}
                  aria-label={key + " → " + keys[index]} onClick={() => swap(index)}>
                  <small>{key}</small>{keys[index]}
                </button>;
              })}
            </div>)}
          </div>
          <p>小さい字が元の英字です。2つ選ぶと交換できます。
            {keys === onishi && " 大西配列の M・J・H・B は記号を残すため R・T・G・B の位置にあります。"}</p>
        </> : <p>長押しによるレイヤー切り替えを一時停止します。もう一度ダブルクリックすると解除します。</p>}
        {!assignment && <p>本体に保存するには、右側を v0.24.0 以降に更新して接続してください。</p>}
        {message && <p role="status">{message}</p>}
        <div className="dialog-actions">
          {alternate && <button className="btn" onClick={() => {
            try {
              localStorage.setItem(storageKey, keys);
              setMessage("この端末に英字配列を保存しました。");
            } catch {
              setMessage("この端末に保存できませんでした。");
            }
          }}>ローカルに保存</button>}
          <button className="btn" disabled={busy} onClick={() => dialog.current?.close()}>閉じる</button>
          <button className="btn btn-primary" disabled={!assignment || busy || (alternate && keys === alphabet)}
            onClick={save}>本体に保存</button>
        </div>
      </dialog>
    </div>
  );
}
