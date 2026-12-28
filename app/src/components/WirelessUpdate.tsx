import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { Bluetooth, RadioReceiver, X } from "lucide-react";
import type { FirmwareProgress, KeyboardStatus, Uf2Artifact } from "../types";

type Side = "left" | "right";
type Method = "rf" | "ota";
const SIDE_LABEL = { left: "左", right: "右" };

const PHASE_LABEL: Record<string, string> = {
  prepare: "準備中",
  search: "検索中",
  reboot: "更新用に再起動中",
  connect: "接続中",
  erase: "消去中",
  transfer: "転送中",
  verify: "検証中",
  swap: "入れ替え中",
  reconnect: "再接続待ち",
  done: "完了",
  failed: "失敗",
};

const kb = (bytes: number) => `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} KB`;

/** 無線更新の進み具合。2.4GHz と Bluetooth で共通 */
function UpdateProgress({ p, onCancel, onRetry }: {
  p: FirmwareProgress;
  onCancel: () => void;
  onRetry: () => void;
}) {
  const running = p.phase !== "done" && p.phase !== "failed";
  const percent = p.total > 0 ? Math.floor((p.done / p.total) * 100) : null;
  const detail = [
    p.phase === "transfer" && p.total > 0 ? `${kb(p.done)} / ${kb(p.total)}` : "",
    p.bytesPerSec ? `${kb(p.bytesPerSec)}/秒` : "",
    p.etaSec !== null ? `残り約 ${p.etaSec} 秒` : "",
  ].filter(Boolean).join("、");
  const done = p.method === "rf"
    ? "新しいファームウェアで動いていることを確認しました。"
    : "書き込みと検証が終わり、本体が再起動しました。キー入力ができることを確かめてください。";
  return (
    <div className="update-progress">
      <div className="section-row">
        <div className="row-label">
          <span className="row-title" role="status">
            {SIDE_LABEL[p.side]}（{p.method === "rf" ? "2.4GHz" : "Bluetooth"}）: {PHASE_LABEL[p.phase] ?? p.phase}
            {running && percent !== null && ` ${percent}%`}
          </span>
          <span className="row-desc">{running ? detail : p.phase === "done" ? done : p.message}</span>
        </div>
        <div className="row-control">
          {p.cancellable && (
            <button type="button" className="btn btn-sm" onClick={onCancel}>
              <X size={14} strokeWidth={1.5} /> 中止
            </button>
          )}
          {p.retry && (
            <button type="button" className="btn btn-sm btn-primary" onClick={onRetry}>再試行</button>
          )}
        </div>
      </div>
      {running && (percent === null
        ? <progress aria-label="進み具合" />
        : <progress aria-label="進み具合" value={p.done} max={p.total} />)}
      {running && !p.cancellable && (
        <span className="row-desc">
          {p.phase === "swap"
            ? "電源を切らないでください。入れ替えが終わると自動で再起動します。"
            : "終わるまで電源を切らないでください。"}
        </span>
      )}
    </div>
  );
}

/** 進み具合・結果・選んだファイル。画面を切り替えても残すため、App で呼ぶ */
export function useWirelessUpdate() {
  const [progress, setProgress] = useState<FirmwareProgress | null>(null);
  const [files, setFiles] = useState<Partial<Record<Side, File>>>({});
  const [message, setMessage] = useState("");

  useEffect(() => {
    const unlisten = listen<FirmwareProgress>("firmware-progress", ev => setProgress(ev.payload));
    return () => { void unlisten.then(f => f()); };
  }, []);

  return { progress, setProgress, files, setFiles, message, setMessage };
}

export type WirelessUpdateState = ReturnType<typeof useWirelessUpdate>;

export function WirelessUpdate({ update, status, artifacts, busy, onBusy }: {
  update: WirelessUpdateState;
  status: KeyboardStatus;
  artifacts: Uf2Artifact[];
  busy: boolean;
  onBusy: (busy: boolean) => void;
}) {
  const { progress, setProgress, files, setFiles, message, setMessage } = update;
  const [switching, setSwitching] = useState(false);
  const [pending, setPending] = useState<{ side: Side; method: Method } | null>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);

  const start = async (side: Side, method: Method, retry = false) => {
    setProgress(null);
    setMessage("");
    onBusy(true);
    try {
      const file = files[side];
      const data = file ? Array.from(new Uint8Array(await file.arrayBuffer())) : null;
      await invoke("update_firmware", { method, side, data, retry });
    } catch (e) {
      setMessage(String(e)); // 開始前の検査で止まったときは、進み具合が届かない
    } finally {
      onBusy(false);
    }
  };

  const switchToDongle = async () => {
    setSwitching(true);
    setMessage("");
    try {
      await invoke("switch_to_dongle");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setSwitching(false);
    }
  };

  const dongle = status.dongle;
  const blocked = busy || switching;
  const guide = !dongle
    ? "2.4GHz で更新するには、この PC にドングルを挿してください。"
    : !dongle.right && status.connected
      ? "キーボードは Bluetooth で動いています。2.4GHz で更新するには、接続をドングルに切り替えてください（BT レイヤーの J でも切り替わります）。"
      : !dongle.right || !dongle.left
        ? `${!dongle.right ? "右" : "左"}がドングルにつながっていません。キーを押して接続を確かめてください。`
        : "左右ともドングルにつながっています。更新中もキーとカーソルを使えます。";

  return (
    <div className="stage stage-col">
      <div className="section-row">
        <div className="row-label">
          <span className="row-title">無線で更新</span>
          <span className="row-desc">
            ふだんは 2.4GHz、使えないときは Bluetooth で更新します。対応前のファームウェアからは、USB で 1 回書き込んでください。
          </span>
        </div>
      </div>
      <div className="notice-inline">
        <RadioReceiver size={14} strokeWidth={1.5} style={{ flexShrink: 0 }} />
        <span>{guide}</span>
        {dongle && !dongle.right && status.connected && (
          <button type="button" className="btn btn-sm" disabled={blocked} onClick={switchToDongle}>
            {switching ? "切り替え中…" : "ドングルへ切り替える"}
          </button>
        )}
      </div>
      {(["left", "right"] as const).map(side => {
        const name = `m2r_${side}.uf2`;
        const file = files[side];
        const ready = Boolean(file) || artifacts.some(a => a.name === name);
        return (
          <div className="section-row wrap-row" key={side}>
            <div className="row-label">
              <span className="row-title">{SIDE_LABEL[side]}</span>
              <span className="row-desc mono">{file?.name ?? (ready ? name : "ファイルがありません")}</span>
            </div>
            <div className="row-control">
              <label className="btn btn-sm">
                ファイルを選ぶ
                <input type="file" accept=".uf2" className="file-input" disabled={blocked}
                  aria-label={`${SIDE_LABEL[side]}に書き込むファイル`}
                  onChange={e => {
                    const next = e.target.files?.[0];
                    setFiles(f => ({ ...f, [side]: next }));
                    e.target.value = "";
                  }} />
              </label>
              <button type="button" className="btn btn-sm btn-primary"
                disabled={blocked || !ready || !dongle?.[side]}
                onClick={() => start(side, "rf")}>
                <RadioReceiver size={14} strokeWidth={1.5} /> 2.4GHz で更新
              </button>
              <button type="button" className="btn btn-sm" disabled={blocked || !ready || !status.connected}
                onClick={() => { setPending({ side, method: "ota" }); dialogRef.current?.showModal(); }}>
                <Bluetooth size={14} strokeWidth={1.5} /> Bluetooth で更新
              </button>
            </div>
          </div>
        );
      })}
      {progress && (
        <UpdateProgress p={progress} onCancel={() => { void invoke("cancel_update"); }}
          onRetry={() => { if (!busy) void start(progress.side, progress.method, true); }} />
      )}
      {message && progress?.phase !== "failed" && <div role="alert">{message}</div>}

      <dialog ref={dialogRef} className="m2r-dialog" aria-labelledby="ota-confirm-title"
        onClose={() => {
          const dlg = dialogRef.current;
          if (dlg?.returnValue === "confirm" && pending) void start(pending.side, pending.method);
          if (dlg) dlg.returnValue = "";
          setPending(null);
        }}>
        <h1 id="ota-confirm-title">{pending && SIDE_LABEL[pending.side]}を Bluetooth で更新しますか？</h1>
        <p>
          本体が再起動し、終わるまでその側は使えません。転送の途中で切れると USB での書き込みが必要です。
          この方法で更新した後は、USB (UF2) で 1 回書き込むまで 2.4GHz で更新できません。uv が必要です。
        </p>
        <form method="dialog" className="dialog-actions">
          <button type="submit" value="cancel" className="btn" autoFocus>キャンセル</button>
          <button type="submit" value="confirm" className="btn btn-primary">更新する</button>
        </form>
      </dialog>
    </div>
  );
}
