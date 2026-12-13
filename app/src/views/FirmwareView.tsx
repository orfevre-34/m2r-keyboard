import { useRef, useState } from "react";
import {
  Cpu,
  Download,
  ExternalLink,
  FolderOpen,
  Hammer,
  RefreshCw,
  Save,
  Usb,
} from "lucide-react";
import type { AppSettings, AppUpdateInfo, Uf2Artifact, Uf2DriveInfo } from "../types";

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
  appVersion: string;
  updateInfo: AppUpdateInfo | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  onToggleStudio: (v: boolean) => void;
  onToggleSleep: (v: boolean) => void;
  onSaveConfig: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onBuild: (shields: string[]) => void;
  onRefreshDrives: () => void;
  onFlash: (uf2Name: string, driveRoot: string) => void;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
  onOpenReleasePage: (url: string) => void;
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
  appVersion,
  updateInfo,
  checkingUpdate,
  installingUpdate,
  onToggleStudio,
  onToggleSleep,
  onSaveConfig,
  onUpdateSettings,
  onBuild,
  onRefreshDrives,
  onFlash,
  onCheckUpdate,
  onInstallUpdate,
  onOpenReleasePage,
}: FirmwareViewProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [pendingFlash, setPendingFlash] = useState<{ uf2: string; drive: string } | null>(null);

  const requestFlash = (uf2: string, drive: string) => {
    setPendingFlash({ uf2, drive });
    dialogRef.current?.showModal();
  };

  return (
    <>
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
                <FolderOpen size={14} strokeWidth={1.75} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                <input
                  id="zmk-path"
                  className="input input-sm mono"
                  value={settings.zmkConfigPath}
                  onChange={(e) => onUpdateSettings({ zmkConfigPath: e.target.value })}
                />
              </div>
            </div>
          </div>

          <div className="stage-footer-actions" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
            <div className="row-control">
              <button
                type="button"
                className="btn btn-sm btn-primary"
                disabled={building}
                onClick={() => onBuild(["m2r_left", "m2r_right"])}
              >
                <Hammer size={14} strokeWidth={1.75} /> 左右ビルド
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building}
                onClick={() => onBuild(["m2r_right"])}
              >
                右のみ
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building}
                onClick={() => onBuild(["m2r_left"])}
              >
                左のみ
              </button>
              <button
                type="button"
                className="btn btn-sm"
                disabled={building}
                onClick={() => onBuild(["settings_reset"])}
              >
                初期化 UF2
              </button>
            </div>

            {dirty && (
              <button type="button" className="btn btn-sm btn-primary" onClick={onSaveConfig}>
                <Save size={14} strokeWidth={1.75} /> 設定を保存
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
              <RefreshCw size={14} strokeWidth={1.75} /> 再検出
            </button>
          </div>

          {drives.length === 0 ? (
            <div className="notice-inline">
              <Usb size={14} strokeWidth={1.75} style={{ flexShrink: 0 }} />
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
                  <span className="badge badge-ok mono">{d.driveRoot}</span>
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
                        <Cpu size={14} strokeWidth={1.75} /> {a.name} を書込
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

      {/* M2R Console アプリ更新 (GitHub Releases) */}
      <div className="stage stage-col">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">
              M2R Console アップデート{" "}
              <span className="mono" style={{ fontWeight: 500, color: "var(--ink-muted)" }}>
                v{appVersion}
              </span>
            </span>
            <span className="row-desc">
              {updateInfo
                ? updateInfo.statusMessage
                : "GitHub Releases (orfevre-34/m2r-keyboard) から最新版を確認して上書き更新します"}
            </span>
          </div>
          <div className="row-control">
            <button
              type="button"
              className="btn btn-sm"
              disabled={checkingUpdate || installingUpdate}
              onClick={onCheckUpdate}
            >
              <RefreshCw size={14} strokeWidth={1.75} />
              {checkingUpdate ? "確認中..." : "更新を確認"}
            </button>
            {updateInfo?.releaseUrl && (
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => onOpenReleasePage(updateInfo.releaseUrl!)}
              >
                <ExternalLink size={14} strokeWidth={1.75} /> Release
              </button>
            )}
            {updateInfo?.hasUpdate && updateInfo.installerUrl && (
              <button
                type="button"
                className="btn btn-sm btn-primary"
                disabled={installingUpdate || checkingUpdate}
                onClick={onInstallUpdate}
              >
                <Download size={14} strokeWidth={1.75} />
                {installingUpdate
                  ? "ダウンロード & 更新中..."
                  : `v${updateInfo.latestVersion} へアップデート`}
              </button>
            )}
          </div>
        </div>
        {updateInfo?.hasUpdate && updateInfo.releaseNotes && (
          <div
            className="log-box"
            style={{ maxHeight: 110, whiteSpace: "pre-wrap", fontSize: 12 }}
          >
            {updateInfo.releaseNotes}
          </div>
        )}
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
            onFlash(pendingFlash.uf2, pendingFlash.drive);
          }
          setPendingFlash(null);
        }}
      >
        <h1 id="flash-confirm-title">UF2 を書き込みますか？</h1>
        <p>
          <span className="mono">{pendingFlash?.uf2}</span> を{" "}
          <span className="mono">{pendingFlash?.drive}</span> に書き込みます。完了すると XIAO
          は自動で再起動します。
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
