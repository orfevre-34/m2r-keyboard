import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { M2R_KEYS, type PhysicalKey } from "../data/m2rLayout";
import type { Diagnostics, EncoderLiveState, KeyboardStatus } from "../types";
import "../styles/diagnostics.css";

const fingers = ["小指", "薬指", "中指", "人差し指", "親指"];
function finger(key: PhysicalKey) {
  const column = key.side === "L" ? key.col : 5 - key.col;
  return key.row === 3 && column >= 3 ? 4 : Math.min(column, 3);
}

function KeyStats({ data, testing }: { data: Diagnostics; testing: boolean }) {
  const counts = data.presses;
  const map = useRef<SVGSVGElement>(null);
  const previous = useRef(counts);
  useEffect(() => {
    const before = previous.current;
    previous.current = counts;
    if (!window.matchMedia("(prefers-reduced-motion: no-preference)").matches) return;
    map.current?.querySelectorAll<SVGGElement>(".diag-cap").forEach((cap, i) => {
      // A short tap may have been released before the next sample arrives.
      if (counts[i] <= before[i]) return;
      cap.animate([{ transform: "scale(1)" }, { transform: "scale(.86)", offset: .28 },
        { transform: "scale(1)" }], { duration: 250, easing: "ease-out" });
      cap.querySelector(".diag-ring")?.animate([
        { opacity: .9, transform: "scale(.92)" }, { opacity: 0, transform: "scale(1.3)" },
      ], { duration: 410, easing: "ease-out" });
    });
  }, [counts]);
  const total = counts.reduce((sum, n) => sum + n, 0);
  const max = Math.max(1, ...counts);
  const checked = counts.filter(Boolean).length;
  const byHand = { L: [0, 0, 0, 0, 0], R: [0, 0, 0, 0, 0] };
  for (const key of M2R_KEYS) byHand[key.side][finger(key)] += counts[key.index];
  return <>
    {testing ? <div className="diag-line">
      <strong role="status">確認済み {checked} / 43</strong>
      <progress aria-label="反応を確認したスイッチ" max={43} value={checked} />
      <span>数字は未確認、● は押下中、✓ は確認済み</span>
    </div> : <div className="diag-line">
      <strong>合計 {total.toLocaleString()} 打</strong>
      <span>色が濃いほど打鍵数が多くなります</span>
    </div>}
    <svg ref={map} className="diag-map" viewBox="0 0 1354 532" aria-label={testing ? "キーテスター" : "打鍵ヒートマップ"}>
      {M2R_KEYS.map(key => {
        const { index, rot, rx, ry, x, y, isEncoder } = key;
        const n = counts[index];
        const down = data.held[index];
        const strength = testing || down ? 1 : Math.sqrt(n / max);
        const filled = down || n > 0;
        return <g key={index} transform={`rotate(${rot} ${rx} ${ry}) translate(${x} ${y})`}>
          <title>{`#${index + 1} ${key.side === "L" ? "左" : "右"}${fingers[finger(key)]} · ${n} 打${down ? "（押下中）" : ""}`}</title>
          <g className="diag-arrival" style={{ animationDelay: `${(key.side === "L" ? 5 - key.col : key.col) * 38 + key.row * 24}ms` }}>
          <g className="diag-cap">
          <rect x="4" y="4" width="92" height="92" rx={isEncoder ? 46 : 15} fill="var(--surface-subtle)" />
          {filled && <rect x="4" y="4" width="92" height="92" rx={isEncoder ? 46 : 15}
            fill={down ? "var(--status-green)" : "var(--accent)"} opacity={strength} />}
          <text x="50" y="51" textAnchor="middle" dominantBaseline="central" fontSize={n >= 1000 ? 24 : 32}
            fill={filled && strength > 0.65 ? "var(--accent-ink)" : "var(--ink)"}>
            {testing ? down ? "●" : n ? "✓" : index + 1 : n || "·"}
          </text>
          <rect className="diag-ring" x="4" y="4" width="92" height="92" rx={isEncoder ? 46 : 15}
            stroke="var(--accent)" strokeWidth="4" fill="none" opacity="0" />
          </g>
          </g>
        </g>;
      })}
    </svg>
    {!testing && <>
      <table className="diag-hands">
        <caption>指別の打鍵数（標準的な指使いで推定）</caption>
        <thead><tr><th>使用率</th>{fingers.map(f => <th key={f}>{f}</th>)}</tr></thead>
        <tbody>{(["L", "R"] as const).map(side => {
          const sum = byHand[side].reduce((a, b) => a + b, 0);
          return <tr key={side}><th scope="row">{side === "L" ? "左" : "右"} {total ? `${(100 * sum / total).toFixed(1)}%` : "—"}</th>
            {byHand[side].map((n, i) => <td key={i}>{n.toLocaleString()}
              <span className="diag-meter" aria-hidden="true"><span style={{ transform: `scaleX(${n / Math.max(1, ...byHand.L, ...byHand.R)})` }} /></span>
            </td>)}
          </tr>;
        })}</tbody>
      </table>
    </>}
  </>;
}

export function DiagnosticsView({ status }: { status: KeyboardStatus }) {
  const [data, setData] = useState<Diagnostics | null>();
  const [testing, setTesting] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const sequence = useRef(0);
  const ready = status.connected && status.encoderLiveAvailable;
  useEffect(() => {
    if (!ready || busy) return;
    const id = ++sequence.current;
    let timer: number;
    async function poll() {
      let delay = 4000;
      try {
        const result = await invoke<EncoderLiveState>("encoder_live_read");
        if (sequence.current !== id) return;
        const next = result.diagnostics ?? null;
        setData(next);
        setError("");
        if (!next) return;
        if (next.active) delay = testing ? 250 : 400;
      } catch (e) {
        if (sequence.current !== id) return;
        setError(String(e));
      }
      timer = window.setTimeout(poll, delay);
    }
    void poll();
    return () => { sequence.current++; window.clearTimeout(timer); };
  }, [ready, busy, testing]);

  async function change(action: 0 | 1 | 2) {
    sequence.current++;
    setBusy(true);
    setError("");
    try {
      const result = await invoke<EncoderLiveState>("set_diagnostics", { action });
      setData(result.diagnostics ?? null);
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }

  return <div className="diag-page">
    <section className="stage">
      <div className="diag-line">
        <div className="segment" role="group" aria-label="打鍵の表示">
          {["ヒートマップ", "キーテスター"].map((label, i) => <button key={label}
            className={`segment-btn${testing === !!i ? " active" : ""}`}
            aria-pressed={testing === !!i} onClick={() => setTesting(!!i)}>{label}</button>)}
        </div>
        {ready && data && <div className="diag-actions">
          <button className="btn btn-sm" disabled={busy} onClick={() => change(2)}>消去</button>
          <button className="btn btn-sm btn-accent" disabled={busy} onClick={e => {
            e.currentTarget.blur();
            void change(data.active ? 0 : 1);
          }}>{data.active ? "計測を停止" : data.presses.some(Boolean) ? "新しく計測" : "計測を開始"}</button>
        </div>}
      </div>
      {!ready ? <p>対応する右側を接続してください。</p> : <>
        {error && <p role="alert">取得できません。{error}</p>}
        {data === null && <p>右側のファームウェアを v0.22.0 以降に更新してください。</p>}
        {data === undefined && !error && <p>本体から読み込み中…</p>}
        {data && <>
          <p className="row-desc">{data.active ? "計測中" : "停止中"} · 開始すると前回の結果を消去し、本体で最長1時間計測します。入力文字や順序は保存しません。</p>
          {testing && <p className="row-desc">通常のキー操作も実行されます。各キーを押して離してください。集計はヒートマップと共通です。</p>}
          <KeyStats data={data} testing={testing} />
        </>}
      </>}
    </section>
    <section className="stage">
      <strong>無線通信品質</strong>
      {status.linkMode === "dongle" && ready && data ? <>
        <div className="diag-line"><span>応答なし <b>{data.sent ? `${(100 * data.missed / data.sent).toFixed(2)}%` : "—"}</b>（{data.missed.toLocaleString()} / {data.sent.toLocaleString()} 回）</span>
          <span>再接続 <b>{data.reconnects} 回</b></span></div>
        <p className="row-desc">右側 → ドングルの起動後累計。再送で届いた場合も含むため、入力の欠落率とは異なります。</p>
      </> : <p className="row-desc">{status.linkMode === "ble" && /Mac/i.test(navigator.userAgent) && `Bluetooth 切断 ${status.linkSeq} 回。`}応答なしの割合と再接続回数はドングル接続時に表示します。</p>}
    </section>
  </div>;
}
