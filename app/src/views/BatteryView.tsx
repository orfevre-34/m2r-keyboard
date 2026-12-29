import { DongleSlots } from "../components/DongleSlots";
import { Bluetooth, RefreshCw, Trash2, Usb } from "lucide-react";
import type {
  AppSettings,
  BatteryHistoryPoint,
  BleDeviceInfo,
  DongleHostOs,
  HostOsSlotValue,
  KeyboardStatus,
} from "../types";

interface BatteryViewProps {
  status: KeyboardStatus;
  history: BatteryHistoryPoint[];
  devices: BleDeviceInfo[];
  settings: AppSettings;
  refreshing: boolean;
  btBusy: boolean;
  onRefresh: () => void;
  onScanDevices: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onSetOutputTransport: (mode: "usb" | "ble" | "toggle") => void;
  onSelectBtProfile: (index: number) => void;
  onClearBtProfile: (index: number) => void;
  onClearAllBtProfiles: () => void;
  onSetBtProfileHostOs: (slot: number, os: HostOsSlotValue) => void;
  onSetUsbHostOs: (os: HostOsSlotValue) => void;
  onSetDongleHostOs: (os: HostOsSlotValue) => void;
  onBusy: (busy: boolean) => void;
  notify: (message: string) => void;
}

function barColor(pct: number | null): string {
  if (pct === null) return "var(--ink-muted)";
  if (pct >= 40) return "var(--status-green)";
  if (pct >= 20) return "var(--status-amber)";
  return "var(--status-red)";
}

/** 履歴の先頭と最新を比較し、比較基準つきの変化テキストを返す */
function formatBatteryDelta(
  points: BatteryHistoryPoint[],
  pick: (p: BatteryHistoryPoint) => number | null
): string {
  const valid = points
    .map((p) => ({ ts: p.timestampSec, val: pick(p) }))
    .filter((p): p is { ts: number; val: number } => p.val !== null);
  if (valid.length < 2) {
    return "履歴を収集中";
  }
  const first = valid[0];
  const last = valid[valid.length - 1];
  const diff = last.val - first.val;
  const elapsedMin = Math.max(1, Math.round((last.ts - first.ts) / 60));
  const span =
    elapsedMin >= 60 ? `${Math.round(elapsedMin / 60)}時間前から` : `${elapsedMin}分前から`;
  if (diff === 0) return `${span} 変化なし`;
  return `${span} ${diff > 0 ? `+${diff}%` : `${diff}%`}`;
}

const DONGLE_OS_OPTIONS: { value: HostOsSlotValue; label: string }[] = [
  { value: "auto", label: "自動" },
  { value: "windows", label: "Windows" },
  { value: "macos", label: "macOS" },
];

/** ドングル接続で使う OS と、それをどう決めたか (優先順位は本体の rf_host.h と同じ) */
function dongleOsInfo(d: DongleHostOs): { label: string; reason: string } {
  const label = (os: string) => (os === "macos" ? "macOS" : "Windows");
  if (d.manual !== "auto") return { label: label(d.manual), reason: "手動設定" };
  if (d.last === "auto") return { label: "Windows", reason: "まだ判定していないため既定値" };
  if (d.last === d.notified) return { label: label(d.last), reason: "M2R Console の通知" };
  if (d.last === d.guess) return { label: label(d.last), reason: "ドングルの推定" };
  return { label: label(d.last), reason: "前回の判定" };
}

export function BatteryView({
  status,
  history,
  devices,
  settings,
  refreshing,
  btBusy,
  onRefresh,
  onScanDevices,
  onUpdateSettings,
  onSetOutputTransport,
  onSelectBtProfile,
  onClearBtProfile,
  onClearAllBtProfiles,
  onSetBtProfileHostOs,
  onSetUsbHostOs,
  onSetDongleHostOs,
  onBusy,
  notify,
}: BatteryViewProps) {
  const onDongle = status.linkMode === "dongle";
  const updatedStr =
    status.updatedAt > 0
      ? new Date(status.updatedAt * 1000).toLocaleTimeString("ja-JP")
      : "未取得";
  const tb = status.transportBt;
  const ho = status.hostOs;
  const pairedCount = tb.profiles.filter((p) => p.paired).length;
  const dongleOs = ho.available && ho.dongle ? dongleOsInfo(ho.dongle) : null;
  const autoSyncRow = (
    <div className="section-row">
      <div className="row-label">
        <span className="row-title">この PC の OS を自動で本体へ伝える</span>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={settings.autoSyncHostOs}
        aria-label="この PC の OS を自動で本体へ伝える"
        className="toggle"
        onClick={() => onUpdateSettings({ autoSyncHostOs: !settings.autoSyncHostOs })}
      />
    </div>
  );

  const updateProfileLabel = (index: number, label: string) => {
    const next = { ...(settings.btProfileLabels ?? {}) };
    if (label.trim()) {
      next[String(index)] = label;
    } else {
      delete next[String(index)];
    }
    onUpdateSettings({ btProfileLabels: next });
  };

  return (
    <>
      <div className="stat-pair">
        {/* 左ハーフ */}
        <div className="stage">
          <div className="bat-stat-head">
            <span className="row-title">左</span>
            <span className="bat-stat-pct">
              {status.leftBattery !== null ? `${status.leftBattery}%` : "--"}
            </span>
          </div>
          <div className="bat-bar-track lg">
            <div
              className="bat-bar-fill"
              style={{
                transform: `scaleX(${(status.leftBattery ?? 0) / 100})`,
                background: barColor(status.leftBattery),
              }}
            />
          </div>
          <div className="bat-stat-meta">
            <span>{formatBatteryDelta(history, (p) => p.left)}</span>
          </div>
        </div>

        {/* 右ハーフ */}
        <div className="stage">
          <div className="bat-stat-head">
            <span className="row-title">右</span>
            <span className="bat-stat-pct">
              {status.rightBattery !== null ? `${status.rightBattery}%` : "--"}
            </span>
          </div>
          <div className="bat-bar-track lg">
            <div
              className="bat-bar-fill"
              style={{
                transform: `scaleX(${(status.rightBattery ?? 0) / 100})`,
                background: barColor(status.rightBattery),
              }}
            />
          </div>
          <div className="bat-stat-meta">
            <span>{formatBatteryDelta(history, (p) => p.right)}</span>
          </div>
        </div>
      </div>

      {/* 出力モードとキーボード本体の Bluetooth 登録一覧 */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">キー入力の送り先</span>
            <span className="row-desc">{tb.available
                ? "無線がつながっていない間は、自動で USB を使います"
                : onDongle
                ? "Bluetooth に切り替えるか、右手側を USB でつないで「USB 接続へ」を押すと変更できます"
                : "右手側のファームウェアが古いため変更できません。「ビルド & 書込」で更新してください"}</span>
          </div>
          <div className="row-control">
            {tb.available && (
              <>
                <div className="segment" role="group" aria-label="キー入力の送り先">
                  <button
                    type="button"
                    className={`segment-btn${tb.preferredTransport === "usb" ? " active" : ""}`}
                    disabled={btBusy}
                    onClick={() => onSetOutputTransport("usb")}
                  >
                    <Usb size={14} strokeWidth={1.5} /> USB
                  </button>
                  <button
                    type="button"
                    className={`segment-btn${tb.preferredTransport === "ble" ? " active" : ""}`}
                    disabled={btBusy}
                    onClick={() => onSetOutputTransport("ble")}
                  >
                    <Bluetooth size={14} strokeWidth={1.5} /> Bluetooth
                  </button>
                </div>
              </>
            )}
          </div>
        </div>

        {ho.dongle && dongleOs && (
          <div className="section-row wrap-row">
            <div className="row-label">
              <span className="row-title">ドングル接続時の OS</span>
              <span className="row-desc">{ho.dongle.active ? "現在" : "次の接続時"}: {dongleOs.label}（{dongleOs.reason}）</span>
            </div>
            <div className="row-control">
              <div className="segment" role="group" aria-label="ドングル接続時の OS">
                {DONGLE_OS_OPTIONS.map((o) => (
                  <button
                    key={o.value}
                    type="button"
                    className={`segment-btn${ho.dongle?.manual === o.value ? " active" : ""}`}
                    aria-pressed={ho.dongle?.manual === o.value}
                    disabled={btBusy}
                    onClick={() => onSetDongleHostOs(o.value)}
                  >
                    {o.label}
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}
        {ho.dongle && !tb.available && autoSyncRow}

        {tb.available && (
          <>
            {ho.available && (
              <>
                <div className="section-row wrap-row">
                  <div className="row-label">
                    <span className="row-title">USB 接続時の OS</span>
                  </div>
                  <div className="row-control">
                    {ho.usbOs === "auto" && <span className="row-desc">未設定（Windows として動作）</span>}
                    <div className="segment" role="group" aria-label="USB 接続時の OS">
                      <button
                        type="button"
                        className={`segment-btn${ho.usbOs === "windows" ? " active" : ""}`}
                        disabled={btBusy}
                        onClick={() => onSetUsbHostOs("windows")}
                      >
                        Windows
                      </button>
                      <button
                        type="button"
                        className={`segment-btn${ho.usbOs === "macos" ? " active" : ""}`}
                        disabled={btBusy}
                        onClick={() => onSetUsbHostOs("macos")}
                      >
                        macOS
                      </button>
                    </div>
                  </div>
                </div>

                {autoSyncRow}
              </>
            )}

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">Bluetooth の接続先</span>
              </div>
              <div className="row-control">
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={btBusy || pairedCount === 0}
                  onClick={() => {
                    if (
                      window.confirm(
                        "キーボード本体の全 Bluetooth 登録 (BT 1〜5) を削除します。この PC との接続も切断されます。よろしいですか？"
                      )
                    ) {
                      onClearAllBtProfiles();
                    }
                  }}
                >
                  <Trash2 size={14} strokeWidth={1.5} /> すべて削除
                </button>
              </div>
            </div>

            {tb.profiles.map((slot) => {
              const memo = settings.btProfileLabels?.[String(slot.index)] ?? "";
              const slotOs = ho.btOs[slot.index] ?? "auto";
              return (
                <div key={slot.index} className="section-row wrap-row">
                  <div className="row-label">
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <span className={`keycap${slot.active ? " keycap-accent" : ""}`}>
                        BT #{slot.index + 1}
                      </span>
                      {slot.connected && (
                        <span className="status-chip" style={{ height: 22, padding: "0 4px" }}>
                          <span className="status-dot online" aria-hidden="true" />
                          接続中
                        </span>
                      )}
                      {slot.paired ? (
                        <span className="row-desc mono">{slot.address}</span>
                      ) : (
                        <span className="row-desc">空き</span>
                      )}
                    </div>
                  </div>
                  <div className="row-control">
                    {ho.available && (
                      <div className="segment" role="group" aria-label={`BT #${slot.index + 1} ホスト OS`}>
                        <button
                          type="button"
                          className={`segment-btn${slotOs === "windows" ? " active" : ""}`}
                          disabled={btBusy}
                          onClick={() => onSetBtProfileHostOs(slot.index, "windows")}
                        >
                          Win
                        </button>
                        <button
                          type="button"
                          className={`segment-btn${slotOs === "macos" ? " active" : ""}`}
                          disabled={btBusy}
                          onClick={() => onSetBtProfileHostOs(slot.index, "macos")}
                        >
                          Mac
                        </button>
                      </div>
                    )}
                    <input
                      className="input input-sm"
                      style={{ width: 132 }}
                      aria-label={`BT #${slot.index + 1} デバイス名`}
                      placeholder="デバイス名"
                      value={memo}
                      onChange={(e) => updateProfileLabel(slot.index, e.target.value)}
                    />
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={btBusy || slot.active}
                      onClick={() => onSelectBtProfile(slot.index)}
                    >
                      切替
                    </button>
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      disabled={btBusy || !slot.paired}
                      onClick={() => {
                        const warn = slot.connected
                          ? `BT #${slot.index + 1} は現在接続中です。削除すると Bluetooth 接続が切断されます。よろしいですか？`
                          : `BT #${slot.index + 1} (${slot.address}) のペアリング登録を削除しますか？`;
                        if (window.confirm(warn)) {
                          onClearBtProfile(slot.index);
                        }
                      }}
                    >
                      <Trash2 size={14} strokeWidth={1.5} /> 削除
                    </button>
                  </div>
                </div>
              );
            })}
          </>
        )}
      </div>

      <DongleSlots status={status} busy={btBusy} onBusy={onBusy} notify={notify} />

      {/* 接続状態と GATT チャンネル */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">Bluetooth 接続</span>
            <span className="row-desc">{onDongle
                ? "ドングル接続中は停止しています"
                : status.connected
                ? `接続中（${updatedStr} 更新）`
                : status.lastError ?? "未接続"}</span>
          </div>
          <div className="row-control">
            <button type="button" className="btn btn-sm" onClick={onRefresh} disabled={refreshing}>
              <RefreshCw size={14} strokeWidth={1.5} /> 今すぐ更新
            </button>
          </div>
        </div>

        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">残量を読み取るデバイス名</span>
          </div>
          <div className="row-control">
            <input
              className="input input-sm"
              style={{ width: 152 }}
              aria-label="残量を読み取るデバイス名"
              value={settings.deviceNameFilter}
              onChange={(e) => onUpdateSettings({ deviceNameFilter: e.target.value })}
            />
            <button type="button" className="btn btn-sm" onClick={onScanDevices}>
              一覧から選ぶ
            </button>
          </div>
        </div>

        {devices.length > 0 && (
          <div className="section-row wrap-row">
            <div className="row-label">
              <span className="row-title">ペアリング済みのデバイス</span>
            </div>
            <div className="row-control" style={{ justifyContent: "flex-end" }}>
              {devices.map((d) => (
                <button
                  key={d.id}
                  type="button"
                  className="btn btn-sm"
                  onClick={() => onUpdateSettings({ deviceNameFilter: d.name })}
                >
                  <span className={`status-dot${d.connected ? " online" : ""}`} />
                  {d.name || "(無名)"}
                </button>
              ))}
            </div>
          </div>
        )}

      </div>
    </>
  );
}
