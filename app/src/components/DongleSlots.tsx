import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Trash2 } from "lucide-react";
import type { DongleDevice, KeyboardStatus } from "../types";

/** 2.4GHz ドングルの登録と切り替え。番号は BT レイヤーの「ドングル 1〜5」のキーと同じ */
export function DongleSlots({ status, busy, onBusy, notify }: {
  status: KeyboardStatus;
  busy: boolean;
  onBusy: (busy: boolean) => void;
  notify: (message: string) => void;
}) {
  const [devices, setDevices] = useState<DongleDevice[] | null>(null);
  const [target, setTarget] = useState<Record<string, number>>({});
  const [adding, setAdding] = useState("");
  // 登録中は右手がドングルから離れて番号の情報が途切れるので、直前の内容を表示し続ける
  const live = status.hostOs.dongle?.slots ?? null;
  const [kept, setKept] = useState(live);
  const slots = live ?? (adding ? kept : null);

  const refresh = useCallback(async () => {
    try {
      setDevices(await invoke<DongleDevice[]>("list_dongles"));
    } catch {
      setDevices([]);
    }
  }, []);
  useEffect(() => {
    void refresh();
    const timer = setInterval(() => void refresh(), 2000);
    return () => clearInterval(timer);
  }, [refresh, status.linkMode, live?.current]);

  const run = async (command: string, args: Record<string, unknown>, done: string) => {
    onBusy(true);
    try {
      await invoke(command, args);
      notify(done);
    } catch (e) {
      notify(String(e));
    } finally {
      onBusy(false);
      setAdding("");
      void refresh();
    }
  };

  if (!slots) {
    if (!status.connected || !status.hostOs.available || !devices?.length) return null;
    return (
      <div className="stage">
        <div className="section-row">
          <div className="row-label">
            <span className="row-title">ドングル</span>
            <span className="row-desc">複数のドングルを登録するには、「ビルド & 書込」で左右のファームウェアを更新してください</span>
          </div>
        </div>
      </div>
    );
  }

  const onDongle = Boolean(slots.active);
  const inSlot = (i: number) =>
    slots.registered[i] ? devices?.find(d => d.keyId !== null && d.keyId === slots.ids[i]) : undefined;
  const known = new Set(slots.ids.map((_, i) => inSlot(i)?.id));
  // 識別子を返さない古いドングルは、いまつながっているなら登録済みとして扱う
  const others = (devices ?? []).filter(d => !known.has(d.id) && !(d.keyId === null && d.right));
  const free = slots.registered.findIndex(r => !r);

  return (
    <div className="stage">
      <div className="section-row">
        <div className="row-label">
          <span className="row-title">ドングル</span>
          <span className="row-desc">BT レイヤーの「ドングル 1〜5」のキーでも切り替えられます</span>
        </div>
      </div>

      {slots.registered.map((registered, i) => {
        const current = onDongle && slots.current === i;
        const device = inSlot(i);
        return (
          <div key={i} className="section-row wrap-row">
            <div className="row-label">
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <span className={`keycap${current ? " keycap-accent" : ""}`}>ドングル {i + 1}</span>
                {current && status.linkMode === "dongle" && (
                  <span className="status-chip" style={{ height: 22, padding: "0 4px" }}>
                    <span className="status-dot online" aria-hidden="true" />
                    接続中
                  </span>
                )}
                <span className="row-desc">
                  {!registered ? "空き" : device ? `登録済み（この PC の ${device.name}）` : "登録済み"}
                </span>
              </div>
            </div>
            {registered && (
              <div className="row-control">
                <button type="button" className="btn btn-sm" disabled={busy || current}
                  onClick={() => run("select_dongle", { slot: i }, `ドングル ${i + 1} に切り替えています`)}>
                  切替
                </button>
                <button type="button" className="btn btn-sm btn-ghost" disabled={busy || current}
                  title={current ? "使用中のドングルは解除できません。先に別の接続先へ切り替えてください" : undefined}
                  onClick={() => {
                    if (window.confirm(`ドングル ${i + 1} の登録を解除しますか？使うには登録し直す必要があります。`)) {
                      void run("forget_dongle", { slot: i, id: device?.manageable ? device.id : null },
                        `ドングル ${i + 1} の登録を解除しました`);
                    }
                  }}>
                  <Trash2 size={14} strokeWidth={1.5} /> 解除
                </button>
              </div>
            )}
          </div>
        );
      })}

      {others.map(d => {
        const slot = target[d.id] ?? (free < 0 ? 0 : free);
        return (
          <div key={d.id} className="section-row wrap-row">
            <div className="row-label">
              <span className="row-title">{d.name}</span>
              <span className="row-desc">
                {adding === d.id
                  ? "登録中です。キーボードをドングルの近くに置いてください"
                  : d.paired && d.keyId === null ? "登録済みですが、番号を確認できません。ドングルのファームウェアを更新すると表示されます"
                  : d.paired ? "この PC に挿してあります。このキーボードには未登録です" : "新しいドングルです。登録できます"}
              </span>
            </div>
            <div className="row-control">
              <select className="select" aria-label={`${d.name} を登録する番号`} value={slot} disabled={busy}
                onChange={e => setTarget(t => ({ ...t, [d.id]: Number(e.target.value) }))}>
                {slots.registered.map((r, i) => (
                  <option key={i} value={i}
                    disabled={r}>{i + 1} 番{r ? "（登録済み）" : ""}</option>
                ))}
              </select>
              <button type="button" className="btn btn-sm btn-primary"
                disabled={busy || !status.connected || slots.registered[slot]}
                onClick={() => {
                  setKept(slots);
                  setAdding(d.id);
                  void run("register_dongle", { id: d.id, slot }, `${d.name} を ${slot + 1} 番に登録しました`);
                }}>
                <Plus size={14} strokeWidth={1.5} /> {adding === d.id ? "登録中…" : "登録"}
              </button>
            </div>
          </div>
        );
      })}
      {devices?.length === 0 && (
        <div className="section-row">
          <span className="row-desc">登録するドングルを、この PC に挿してください</span>
        </div>
      )}
    </div>
  );
}
