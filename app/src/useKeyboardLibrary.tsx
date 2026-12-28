import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import type { KeymapMacro } from "./types";
import { decodeLibrary, encodeLibrary, type Library } from "./data/keyboardLibrary";

interface Draft { device: string; value: Library; modified: boolean }

export function useKeyboardLibrary(device: string, legacy: KeymapMacro[], labels: Library["labels"],
  cache: (labels: Library["labels"]) => void, notify: (message: string) => void) {
  const [draft, setDraft] = useState<Draft | null>(null);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const generation = useRef(0);
  const library = draft?.device === device ? draft.value : null;
  const latest = useRef({ legacy, labels, cache });
  latest.current = { legacy, labels, cache };
  const publish = (value: Library) => {
    const local = latest.current;
    if (JSON.stringify(local.labels) !== JSON.stringify(value.labels)) local.cache(value.labels);
    void emit("macros-updated", [...value.macros, ...local.legacy]);
  };
  useEffect(() => {
    const request = ++generation.current;
    setDraft(null);
    setError("");
    setSaving(false);
    if (!device) return;
    invoke<number[]>("keyboard_library", { deviceId: device, data: null })
      .then(bytes => {
        if (request !== generation.current) return;
        const value = decodeLibrary(bytes);
        if (!value.revision) {
          value.labels = { ...latest.current.labels };
          value.macros = latest.current.legacy.map((m, i) => ({ ...m, id: `m2r_live${i + 1}`,
            bindings: m.bindings.filter(b => b !== "&none") }));
        } else {
          publish(value);
        }
        setDraft({ device, value, modified: !value.revision });
      })
      .catch(e => { if (request === generation.current) setError(String(e)); });
    return () => { generation.current++; };
  }, [device, attempt]);

  function edit(patch: Partial<Library>) {
    setDraft(prev => prev && prev.device === device
      ? { ...prev, modified: true, value: { ...prev.value, ...patch } } : prev);
  }
  async function save() {
    if (!library || saving) return;
    const request = generation.current;
    setSaving(true);
    try {
      const data = encodeLibrary(library);
      const verified = decodeLibrary(data);
      await invoke("keyboard_library", { deviceId: device, data });
      if (request !== generation.current) return;
      setDraft(prev => prev && (prev.value === library
        ? { device, modified: false, value: verified }
        : { ...prev, value: { ...prev.value, revision: verified.revision } }));
      publish(verified);
      notify("マクロと接続先名を本体に保存しました");
    } catch (e) {
      notify(`本体保存に失敗: ${String(e)}`);
    } finally {
      if (request === generation.current) setSaving(false);
    }
  }
  const controls = device && (
    <div className="section-row wrap-row">
      <span className="row-desc" style={{ marginRight: "auto" }}>{library
        ? !library.revision ? "本体は未設定です。このPCのマクロ・接続先名を確認して保存してください。旧マクロのキーは本体版に再割り当てが必要です。"
          : draft?.modified ? "マクロ・接続先名に未保存の変更があります" : "マクロ・接続先名を本体から読み込み済み"
        : error || "本体から読み込み中…"}</span>
      {(library || error) && <button className="btn btn-sm" disabled={saving}
        onClick={() => setAttempt(n => n + 1)}>{draft?.modified ? "変更を破棄して再読込" : "再読込"}</button>}
      {library && <button className="btn btn-sm btn-primary" disabled={saving || !draft?.modified}
        onClick={save}>{saving ? "保存中…" : "マクロ・接続先名を本体に保存"}</button>}
    </div>
  );
  return { library, edit, controls, loading: !!device && !library && !error };
}
