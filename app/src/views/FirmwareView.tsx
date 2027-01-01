import { invoke } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import {
  FolderOpen,
  Hammer,
  RefreshCw,
  Save,
  Usb,
} from "lucide-react";
import { BuildLog, type BuildLogLine } from "../components/BuildLog";
import { FirmwareIcon } from "../components/Icons";
import { WirelessUpdate, type WirelessUpdateState } from "../components/WirelessUpdate";
import type { AppSettings, KeyboardStatus, Uf2Artifact, Uf2DriveInfo } from "../types";

interface FirmwareViewProps {
  wirelessUpdate: WirelessUpdateState;
  status: KeyboardStatus;
  settings: AppSettings;
  studioEnabled: boolean;
  sleepEnabled: boolean;
  dirty: boolean;
  drives: Uf2DriveInfo[];
  artifacts: Uf2Artifact[];
  buildLogs: BuildLogLine[];
  building: boolean;
  flashing: boolean;
  onToggleStudio: (v: boolean) => void;
  onToggleSleep: (v: boolean) => void;
  onSaveConfig: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  dockerStatus: string;
  dockerIssue: { message: string; canStart: boolean; shields: string[] } | null;
  onBuild: (shields: string[], start?: boolean) => void;
  onRefreshDrives: () => void;
  onFlash: (uf2Name: string, driveRoot: string, serial?: boolean) => void;
  onBusy: (busy: boolean) => void;
}

export function FirmwareView({
  wirelessUpdate,
  status,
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
  dockerStatus,
  dockerIssue,
  onBuild,
  onRefreshDrives,
  onFlash,
  onBusy,
}: FirmwareViewProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [pendingFlash, setPendingFlash] = useState<{ uf2: string; drive: string; serial?: boolean } | null>(null);

  const [targets, setTargets] = useState<string[]>([]);
  const [scanning, setScanning] = useState(false);
  const [message, setMessage] = useState("");
  const scan = async () => {
    setScanning(true);
    setTargets([]);
    setMessage("");
    try {
      const list = await invoke<string[]>("dfu");
      setTargets(list);
      if (!list.length) setMessage("対象が見つかりません。リセットを 2 回押し、USB の接続を確かめてください。");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setScanning(false);
    }
  };

  const requestFlash = (uf2: string, drive: string, serial?: boolean) => {
    setPendingFlash({ uf2, drive, serial });
    dialogRef.current?.showModal();
  };

  return (
    <>
      <WirelessUpdate update={wirelessUpdate} status={status} artifacts={artifacts} busy={building || flashing} onBusy={onBusy} />
      {(dockerIssue || dockerStatus) && (
        <div className="notice-inline" role="status" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
          <div className="row-label">
            <span className="row-title">{dockerIssue?.message ?? dockerStatus}</span>
            {dockerIssue && artifacts.length > 0 && (
              <span className="row-desc">上の更新欄には以前のファイルが表示されています。今回の設定はまだ反映されていません。</span>
            )}
          </div>
          {dockerIssue && (
            <button className="btn btn-sm btn-primary" disabled={building || flashing}
              onClick={() => onBuild(dockerIssue.shields, dockerIssue.canStart)}>
              {dockerIssue.canStart ? "Docker Desktop を起動して再試行" : "再試行"}
            </button>
          )}
        </div>
      )}
      <div className="two-col">
        {/* ビルド操作 */}
        <div className="stage stage-col">
          <div>
            <div className="section-row">
              <div className="row-label">
                <span className="row-title">本体を直接編集できるようにする（ZMK Studio 機能）</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={studioEnabled}
                aria-label="本体を直接編集できるようにする（ZMK Studio 機能）"
                className="toggle"
                onClick={() => onToggleStudio(!studioEnabled)}
              />
            </div>

            <div className="section-row">
              <div className="row-label">
                <span className="row-title">ディープスリープ</span>
                <span className="row-desc">オフにすると待機中の電池の消費が増えます</span>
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
                  zmk-config の場所
                </label>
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

          <span className="row-desc">ビルドには Docker が必要です。初回は数 GB のファイルをダウンロードします。</span>
          <div className="stage-footer-actions" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
            <div className="row-control">
              <button
                type="button"
                className={`btn btn-sm${dirty ? "" : " btn-primary"}`}
                disabled={building || flashing}
                onClick={() => onBuild(["m2r_left", "m2r_right"])}
              >
                <Hammer size={14} strokeWidth={1.5} /> 左右をビルド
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
                設定初期化用
              </button>
            </div>

            {dirty && (
              <button type="button" className="btn btn-sm btn-primary" onClick={onSaveConfig}>
                <Save size={14} strokeWidth={1.5} /> ファイルに保存
              </button>
            )}
          </div>
        </div>

        {/* UF2 ブートローダー書き込み */}
        <div className="stage stage-col">
          <div className="section-row">
            <div className="row-label">
              <span className="row-title">USB で書き込む (UF2)</span>
              <span className="row-desc">XIAO のリセットを 2 回押してから再検出してください</span>
            </div>
            <button type="button" className="btn btn-sm" onClick={onRefreshDrives}>
              <RefreshCw size={14} strokeWidth={1.5} /> 再検出
            </button>
          </div>

          {drives.length === 0 ? (
            <div className="notice-inline">
              <Usb size={14} strokeWidth={1.5} style={{ flexShrink: 0 }} />
              <span>書き込み先が見つかりません</span>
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
                        className="btn btn-sm"
                        disabled={flashing}
                        onClick={() => requestFlash(a.name, d.driveRoot)}
                      >
                        <FirmwareIcon size={16} /> {a.name} を書込
                      </button>
                    ))}
                </div>
              </div>
            ))
          )}

        </div>
      </div>

      <div className="stage stage-col">
        <div className="section-row">
          <div className="row-label">
            <span className="row-title">USB シリアルで書き込む (DFU)</span>
            <span className="row-desc">
              USB ストレージを使えない PC 向けです。XIAO のリセットを 2 回押してから検索してください。uv が必要です
            </span>
            <span className="row-desc" role="status">{message}</span>
          </div>
          <div className="row-control">
            <button type="button" className="btn btn-sm" disabled={scanning || flashing} onClick={scan}>
              {scanning ? "検索中…" : "更新先を検索"}
            </button>
          </div>
        </div>
        {targets.map(target => <div className="section-row" key={target}>
          <span className="mono">{target}</span>
          <div className="row-control">
            {["left", "right"].map(side => {
              const file = "m2r_" + side + ".uf2";
              return <button key={side} type="button" className="btn btn-sm"
                disabled={building || flashing || !artifacts.some(a => a.name === file)}
                onClick={() => requestFlash(file, target, true)}>
                {side === "left" ? "左" : "右"}を書き込む
              </button>;
            })}
          </div>
        </div>)}
      </div>

      {/* ビルドログ出力 */}
      {((building && !dockerStatus) || buildLogs.length > 0) && <div className="stage stage-col">
        <div className="log-header">
          <span className="row-title">ビルドログ</span>
          {building && <span className="row-desc">ビルド中</span>}
        </div>
        <BuildLog lines={buildLogs} />
      </div>}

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
            onFlash(pendingFlash.uf2, pendingFlash.drive, pendingFlash.serial);
          }
          setPendingFlash(null);
        }}
      >
        <h1 id="flash-confirm-title">{pendingFlash?.serial ? "DFU" : "UF2"} で書き込みますか？</h1>
        <p>
          <span className="mono">{pendingFlash?.uf2}</span> を{" "}
          <span className="mono">{pendingFlash?.drive}</span> に書き込みます。完了すると XIAO
          は自動で再起動します。
          {pendingFlash?.serial && "対象の左右とファイル名を確認してください。中断時は UF2 による復旧が必要になる場合があります。"}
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
