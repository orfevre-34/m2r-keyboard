import { invoke } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import {
  Cpu,
  FolderOpen,
  Hammer,
  RefreshCw,
  Save,
  Usb,
} from "lucide-react";
import type { AppSettings, Uf2Artifact, Uf2DriveInfo } from "../types";

interface FirmwareViewProps {
  settings: AppSettings;
  studioEnabled: boolean;
  sleepEnabled: boolean;
  dirty: boolean;
  drives: Uf2DriveInfo[];
  artifacts: Uf2Artifact[];
  buildLogs: { line: string; isError: boolean }[];
  building: boolean;
  flashing: boolean;
  onToggleStudio: (v: boolean) => void;
  onToggleSleep: (v: boolean) => void;
  onSaveConfig: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onBuild: (shields: string[]) => void;
  onRefreshDrives: () => void;
  onFlash: (uf2Name: string, driveRoot: string, mode?: string) => void;
}

export function FirmwareView({
  settings,
  studioEnabled,
  sleepEnabled,
  dirty,
  drives,
  artifacts,
  buildLogs,
  building,
  flashing,
  onToggleStudio,
  onToggleSleep,
  onSaveConfig,
  onUpdateSettings,
  onBuild,
  onRefreshDrives,
  onFlash,
}: FirmwareViewProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [pendingFlash, setPendingFlash] = useState<{ uf2: string; drive: string; mode?: string } | null>(null);

  const [mode, setMode] = useState("serial");
  const [targets, setTargets] = useState<string[]>([]);
  const [scanning, setScanning] = useState(false);
  const [message, setMessage] = useState("");
  const scan = async () => {
    setScanning(true);
    setTargets([]);
    setMessage("");
    try {
      const list = await invoke<string[]>("dfu", { mode });
      setTargets(list);
      if (!list.length) setMessage("対象が見つかりません。起動時のキーと接続を確認してください。");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setScanning(false);
    }
  };

  const requestFlash = (uf2: string, drive: string, mode?: string) => {
    setPendingFlash({ uf2, drive, mode });
    dialogRef.current?.showModal();
  };

  return (
    <>
      <div className="stage stage-col">
        <div className="section-row">
          <div className="row-label">
            <span className="row-title">ファームウェア更新（DFU）</span>
            <span className="row-desc">対応ファーム導入済みの片側だけを起動し、6秒以内に上段の3キーを3秒間押してください。</span>
          </div>
          <div className="row-control">
            <select aria-label="DFU 方式" value={mode} disabled={scanning || flashing}
              onChange={e => { setMode(e.target.value); setTargets([]); setMessage(""); }}>
              <option value="serial">USB シリアル DFU</option>
              <option value="ota">Bluetooth OTA</option>
            </select>
            <button type="button" className="btn btn-sm" disabled={scanning || flashing} onClick={scan}>
              {scanning ? "検索中…" : "更新先を検索"}
            </button>
          </div>
        </div>
        <div className="row-desc">
          {mode === "serial" ? "USB 接続で左は Q + W + T、右は Y + U + P。リセット2回はストレージとして認識されます。"
            : "USB を外し、左は Q + R + T、右は Y + O + P。信頼できる場所で AdaDFU を選択してください。"}
          {" "}uv が必要です。初回の検索時に通信します。左右は自動判定できません。
        </div>
        <div role="status">{flashing ? "書き込み中です。電源と接続を維持してください。" : message}</div>
        {targets.map(target => <div className="section-row" key={target}>
          <span className="mono">{target}</span>
          <div className="row-control">
            {["left", "right"].map(side => {
              const file = "m2r_" + side + ".uf2";
              return <button key={side} type="button" className="btn btn-sm btn-primary"
                disabled={building || flashing || !artifacts.some(a => a.name === file)}
                onClick={() => requestFlash(file, target, mode)}>
                {side === "left" ? "左" : "右"}を書き込む
              </button>;
            })}
          </div>
        </div>)}
      </div>
      <div className="two-col">
        {/* ビルド操作 */}
        <div className="stage stage-col">
          <div>
            <div className="section-row">
              <div className="row-label">
                <span className="row-title">ZMK Studio リアルタイム編集を有効化</span>
                <span className="row-desc">右側へ CONFIG_ZMK_STUDIO=y を組み込みます</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={studioEnabled}
                aria-label="ZMK Studio を有効化"
                className="toggle"
                onClick={() => onToggleStudio(!studioEnabled)}
              />
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">ディープスリープ (CONFIG_ZMK_SLEEP)</span>
                <span className="row-desc">待機電流を抑えるため通常は ON を推奨</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={sleepEnabled}
                aria-label="ディープスリープを有効化"
                className="toggle"
                onClick={() => onToggleSleep(!sleepEnabled)}
              />
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="zmk-path" className="row-title">
                  zmk-config パス
                </label>
                <span className="row-desc">
                  {typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent)
                    ? "既定: ~/Library/Application Support/m2r-console/zmk-config（iCloud / Dropbox 等で別 PC 同期可）"
                    : "既定: %APPDATA%\\m2r-console\\zmk-config（OneDrive 等で別 PC 同期可）"}
                </span>
              </div>
              <div className="inline-field" style={{ flex: "1 1 220px", maxWidth: 260 }}>
                <FolderOpen size={14} strokeWidth={1.5} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                <input
                  id="zmk-path"
                  className="input input-sm mono"
                  value={settings.zmkConfigPath}
                  onChange={(e) => onUpdateSettings({ zmkConfigPath: e.target.value })}
                />
              </div>
            </div>
          </div>

          <div className="row-desc">左右とも、Bluetooth と 2.4GHz ドングルの両方に対応したファームウェアを作ります。</div>
          <div className="stage-footer-actions" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
            <div className="row-control">
              <button
                type="button"
                className="btn btn-sm btn-primary"
                disabled={building || flashing}
                onClick={() => onBuild(["m2r_left", "m2r_right"])}
              >
                <Hammer size={14} strokeWidth={1.5} /> 左右ビルド
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building || flashing}
                onClick={() => onBuild(["m2r_right"])}
              >
                右のみ
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building || flashing}
                onClick={() => onBuild(["m2r_left"])}
              >
                左のみ
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building || flashing}
                onClick={() => onBuild(["settings_reset"])}
              >
                初期化 UF2
              </button>
            </div>

            {dirty && (
              <button type="button" className="btn btn-sm btn-primary" onClick={onSaveConfig}>
                <Save size={14} strokeWidth={1.5} /> 設定を保存
              </button>
            )}
          </div>
        </div>

        {/* UF2 ブートローダー書き込み */}
        <div className="stage stage-col">
          <div className="section-row">
            <div className="row-label">
              <span className="row-title">UF2 ワンクリック書き込み</span>
              <span className="row-desc">リセット 2 回押しで認識された XIAO-BOOT へ転送</span>
            </div>
            <button type="button" className="btn btn-sm" onClick={onRefreshDrives}>
              <RefreshCw size={14} strokeWidth={1.5} /> 再検出
            </button>
          </div>

          {drives.length === 0 ? (
            <div className="notice-inline">
              <Usb size={14} strokeWidth={1.5} style={{ flexShrink: 0 }} />
              <span>ブートローダードライブ未検出（XIAO のリセットを 2 回押してください）</span>
            </div>
          ) : (
            drives.map((d) => (
              <div
                key={d.driveRoot}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                  padding: 10,
                  borderRadius: 8,
                  background: "var(--surface-subtle)",
                  border: "1px solid var(--border)",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span className="keycap">{d.driveRoot}</span>
                  <span className="row-desc">{d.model || d.boardId}</span>
                </div>
                <div className="row-control">
                  {artifacts
                    .filter((a) =>
                      ["m2r_right.uf2", "m2r_left.uf2", "settings_reset.uf2"].includes(a.name)
                    )
                    .map((a) => (
                      <button
                        key={a.name}
                        type="button"
                        className="btn btn-sm btn-primary"
                        disabled={flashing}
                        onClick={() => requestFlash(a.name, d.driveRoot)}
                      >
                        <Cpu size={14} strokeWidth={1.5} /> {a.name} を書込
                      </button>
                    ))}
                </div>
              </div>
            ))
          )}

          <div className="artifact-list">
            <span className="row-desc">out/ の生成済み UF2 ({artifacts.length})</span>
            {artifacts.slice(0, 5).map((a) => (
              <div key={a.name} className="artifact-row">
                <span className="mono">{a.name}</span>
                <span className="mono">{Math.round(a.sizeBytes / 1024)} KB</span>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* ビルドログ出力 */}
      <div className="stage stage-col">
        <div className="log-header">
          <span className="row-title">ビルドログ</span>
          {building ? (
            <span className="badge badge-accent">Docker ビルド実行中</span>
          ) : (
            <span className="row-desc">待機中</span>
          )}
        </div>
        <div className="log-box" role="log" aria-live="polite">
          {buildLogs.length === 0
            ? "ビルドを開始すると Docker / west の出力がここにリアルタイム表示されます。"
            : buildLogs.map((l, i) => (
                <div key={i} style={{ color: l.isError ? "#fca5a5" : undefined }}>
                  {l.line}
                </div>
              ))}
        </div>
      </div>

      {/* ネイティブ <dialog> による書き込み確認モーダル */}
      <dialog
        ref={dialogRef}
        className="m2r-dialog"
        aria-labelledby="flash-confirm-title"
        onClose={() => {
          const dlg = dialogRef.current;
          if (!dlg) return;
          const val = dlg.returnValue;
          dlg.returnValue = "";
          if (val === "confirm" && pendingFlash) {
            onFlash(pendingFlash.uf2, pendingFlash.drive, pendingFlash.mode);
          }
          setPendingFlash(null);
        }}
      >
        <h1 id="flash-confirm-title">{pendingFlash?.mode ? "DFU" : "UF2"} で書き込みますか？</h1>
        <p>
          <span className="mono">{pendingFlash?.uf2}</span> を{" "}
          <span className="mono">{pendingFlash?.drive}</span> に書き込みます。完了すると XIAO
          は自動で再起動します。
          {pendingFlash?.mode && "対象の左右とファイル名を確認してください。中断時は UF2 による復旧が必要になる場合があります。"}
        </p>
        <form method="dialog" className="dialog-actions">
          <button type="submit" value="cancel" className="btn" autoFocus>
            キャンセル
          </button>
          <button type="submit" value="confirm" className="btn btn-primary">
            書き込む
          </button>
        </form>
      </dialog>
    </>
  );
}
