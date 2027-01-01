import { Download, ExternalLink, Monitor, Moon, RefreshCw, Sun } from "lucide-react";
import type { AppSettings, AppUpdateInfo, ThemeMode } from "../types";

interface SettingsViewProps {
  settings: AppSettings;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  appVersion: string;
  updateInfo: AppUpdateInfo | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
  onOpenReleasePage: (url: string) => void;
}

const IS_MAC = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

const startupOptions = [
  ["autoStart", "ログイン時に自動起動する", ""],
  ["startHidden", "起動時にウィンドウを非表示にする", "手動で起動した場合も非表示になります。トレイやメニューバーから開けます"],
  [
    "closeToTray",
    "ウィンドウを閉じた後も常駐する",
    IS_MAC ? "オンのときは⌘Qでも常駐します。完全に終了するにはメニューバーのアイコンから「終了」を選びます。" : "",
  ],
] as const;

export function SettingsView({
  settings,
  onUpdateSettings,
  appVersion,
  updateInfo,
  checkingUpdate,
  installingUpdate,
  onCheckUpdate,
  onInstallUpdate,
  onOpenReleasePage,
}: SettingsViewProps) {
  return (
    <>
      <div className="stage stage-col">
        {startupOptions.map(([key, title, description]) => (
          <div className="section-row" key={key}>
            <div className="row-label">
              <span className="row-title">{title}</span>
              {description && <span className="row-desc">{description}</span>}
            </div>
            <button
              type="button"
              role="switch"
              aria-label={title}
              aria-checked={settings[key]}
              className="toggle"
              onClick={() => onUpdateSettings({ [key]: !settings[key] })}
            />
          </div>
        ))}
        <div className="section-row wrap-row">
          <span className="row-title">テーマ</span>
          <div className="segment segment-fixed" role="group" aria-label="テーマ切替">
            {(
              [
                ["light", "ライト", Sun],
                ["system", "自動", Monitor],
                ["dark", "ダーク", Moon],
              ] as [ThemeMode, string, typeof Sun][]
            ).map(([mode, label, Icon]) => (
              <button
                key={mode}
                type="button"
                className={`segment-btn${settings.theme === mode ? " active" : ""}`}
                aria-pressed={settings.theme === mode}
                onClick={() => onUpdateSettings({ theme: mode })}
              >
                <Icon size={14} strokeWidth={1.5} />
                {label}
              </button>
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
            {updateInfo && <span className="row-desc">{updateInfo.statusMessage}</span>}
          </div>
          <div className="row-control">
            <button
              type="button"
              className="btn btn-sm"
              disabled={checkingUpdate || installingUpdate}
              onClick={onCheckUpdate}
            >
              <RefreshCw size={14} strokeWidth={1.5} />
              {checkingUpdate ? "確認中" : "更新を確認"}
            </button>
            {updateInfo?.releaseUrl && (
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => onOpenReleasePage(updateInfo.releaseUrl!)}
              >
                <ExternalLink size={14} strokeWidth={1.5} /> リリースノートを開く
              </button>
            )}
            {updateInfo?.hasUpdate && (
              <button
                type="button"
                className="btn btn-sm btn-accent"
                disabled={installingUpdate || checkingUpdate}
                onClick={onInstallUpdate}
              >
                <Download size={14} strokeWidth={1.5} />
                {installingUpdate
                  ? "ダウンロード・更新中"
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
    </>
  );
}
