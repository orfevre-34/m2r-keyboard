import { Bluetooth, Laptop, RefreshCw, Trash2, Usb } from "lucide-react";
import { linkInfo } from "../components/LinkStatus";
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
  onSetMacInvertScroll: (enabled: boolean) => void;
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
    elapsedMin >= 60 ? `${Math.round(elapsedMin / 60)}時間前比` : `${elapsedMin}分前比`;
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
  onSetMacInvertScroll,
}: BatteryViewProps) {
  const link = linkInfo(status);
  const onDongle = status.linkMode === "dongle";
  const updatedStr =
    status.updatedAt > 0
      ? new Date(status.updatedAt * 1000).toLocaleTimeString("ja-JP")
      : "未取得";
  const tb = status.transportBt;
  const ho = status.hostOs;
  const pairedCount = tb.profiles.filter((p) => p.paired).length;
  const outputLabel =
    tb.selectedTransport === "usb"
      ? "USB 出力モード"
      : tb.selectedTransport === "ble"
      ? `Bluetooth 出力モード (BT #${tb.activeProfile})`
      : tb.selectedTransport === "none"
      ? "出力先未接続"
      : "未取得";

  const dongleOs = ho.available && ho.dongle ? dongleOsInfo(ho.dongle) : null;
  const autoSyncRow = (
    <div className="section-row">
      <div className="row-label">
        <span className="row-title">接続 PC の OS を自動で本体へ伝える</span>
        <span className="row-desc">
          ドングル接続ではこの PC の OS（Windows / macOS）を通知し、Bluetooth では未設定のスロットへ保存します
        </span>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={settings.autoSyncHostOs}
        aria-label="接続 PC の OS を自動で本体へ伝える"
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
      {/* いまの接続モード */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="link-now">
            <link.Icon size={24} strokeWidth={1.5} aria-hidden="true" />
            <div className="row-label">
              <span className="link-now-label">{link.label}</span>
              <span className="row-desc">{link.detail}</span>
            </div>
          </div>
          {status.dongle && (status.dongle.left || status.dongle.right) && (
            <div className="row-control" aria-label="ドングルとの接続">
              <span className="status-chip">
                <span className={`status-dot${status.dongle.left ? " online" : ""}`} aria-hidden="true" />
                左 {status.dongle.left ? "ドングル接続中" : "ドングル未接続"}
              </span>
              <span className="status-chip">
                <span className={`status-dot${status.dongle.right ? " online" : ""}`} aria-hidden="true" />
                右 {status.dongle.right ? "ドングル接続中" : "ドングル未接続"}
              </span>
            </div>
          )}
        </div>
      </div>

      <div className="stat-pair">
        {/* 左ハーフ */}
        <div className="stage">
          <div className="bat-stat-head">
            <span className="row-title">左 · Peripheral / エンコーダ</span>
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
            <span className="mono">{formatBatteryDelta(history, (p) => p.left)}</span>
            <span className="mono">更新 {updatedStr}</span>
          </div>
        </div>

        {/* 右ハーフ */}
        <div className="stage">
          <div className="bat-stat-head">
            <span className="row-title">右 · Central / トラックボール</span>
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
            <span className="mono">{formatBatteryDelta(history, (p) => p.right)}</span>
            <span className="mono">更新 {updatedStr}</span>
          </div>
        </div>
      </div>

      {/* 出力モードとキーボード本体の Bluetooth 登録一覧 */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">出力モード (USB / Bluetooth)</span>
            <span className="row-desc">
              {onDongle && !tb.available
                ? "ドングル接続中は Bluetooth が止まっています"
                : tb.available
                ? `現在: ${outputLabel}。選んだ出力先は本体に保存され、無線がつながっていない間だけ自動で USB を使います`
                : "出力モードと BT スロット管理を使うには最新の右ファームウェアを書き込んでください"}
            </span>
          </div>
          <div className="row-control">
            {tb.available && (
              <>
                {ho.available && (
                  <span className="status-chip">
                    <Laptop size={14} strokeWidth={1.5} />
                    {ho.activeOs === "macos" ? "macOS" : "Windows"}
                  </span>
                )}
                <div className="segment" role="group" aria-label="出力モード切替">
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
                    <Bluetooth size={14} strokeWidth={1.5} /> BLE
                  </button>
                </div>
              </>
            )}
          </div>
        </div>

        {ho.dongle && dongleOs && (
          <div className="section-row wrap-row">
            <div className="row-label">
              <span className="row-title">ドングル接続時のホスト OS</span>
              <span className="row-desc">
                {ho.dongle.active ? "現在" : "次のドングル接続の開始時"}: {dongleOs.label}（{dongleOs.reason}
                ）。Bluetooth スロットの OS 設定は使いません
              </span>
            </div>
            <div className="row-control">
              <div className="segment" role="group" aria-label="ドングル接続時のホスト OS">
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

        {!tb.available ? (
          <div className="notice-inline" style={{ marginTop: 10 }}>
            {onDongle
              ? "Bluetooth の接続先と出力の設定は、キーボードの切り替えキーで Bluetooth に戻すか、右手を USB でつないで「USB 接続へ」を押すと変更できます。"
              : "カスタム GATT 状態サービス (7d2e0002) が見つかりません。ビルド & 書込タブから右ファームウェアを再ビルド・書き込み後、再接続すると出力モードと BT 登録スロット 0〜4 が表示されます。"}
          </div>
        ) : (
          <>
            {ho.available && (
              <>
                <div className="section-row wrap-row">
                  <div className="row-label">
                    <span className="row-title">USB 接続時のホスト OS</span>
                    <span className="row-desc">
                      USB 出力モード時に使うエンコーダー・ボールジェスチャーの OS 動作（本体 NVS へ保存）
                    </span>
                  </div>
                  <div className="row-control">
                    {ho.usbOs === "auto" && <span className="badge">未設定 (既定 Win)</span>}
                    <div className="segment" role="group" aria-label="USB 接続時のホスト OS">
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

                <div className="section-row">
                  <div className="row-label">
                    <span className="row-title">macOS 時はスクロール方向を自動反転</span>
                    <span className="row-desc">
                      macOS モード時にエンコーダーとトラックボールのスクロール向きを自動で逆にします（ナチュラルスクロール補正・即時反映）
                    </span>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={ho.macInvertScroll}
                    aria-label="macOS 時はスクロール方向を自動反転"
                    className="toggle"
                    disabled={btBusy}
                    onClick={() => onSetMacInvertScroll(!ho.macInvertScroll)}
                  />
                </div>

                {autoSyncRow}
              </>
            )}

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">
                  Bluetooth 登録スロット ({pairedCount} / {tb.profiles.length})
                </span>
                <span className="row-desc">
                  Bluetooth 接続では、スロットごとの OS 設定に応じてエンコーダーやジェスチャーが自動で切り替わります
                </span>
              </div>
              <div className="row-control">
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={btBusy || pairedCount === 0}
                  onClick={() => {
                    if (
                      window.confirm(
                        "キーボード本体の全 Bluetooth 登録 (BT 0〜4) を削除します。この PC との接続も切断されます。よろしいですか？"
                      )
                    ) {
                      onClearAllBtProfiles();
                    }
                  }}
                >
                  <Trash2 size={14} strokeWidth={1.5} /> 全削除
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
                        BT #{slot.index}
                      </span>
                      <span className="status-chip" style={{ height: 22, padding: "0 4px" }}>
                        <span
                          className={`status-dot${
                            slot.connected ? " online" : slot.active ? " accent" : ""
                          }`}
                          aria-hidden="true"
                        />
                        {slot.connected ? "接続中" : slot.paired ? "登録済" : "空き"}
                      </span>
                      <span className="row-desc mono">
                        {slot.paired ? slot.address : "未ペアリング"}
                      </span>
                    </div>
                  </div>
                  <div className="row-control">
                    {ho.available && (
                      <div className="segment" role="group" aria-label={`BT #${slot.index} ホスト OS`}>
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
                      aria-label={`BT #${slot.index} デバイス名`}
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
                          ? `BT #${slot.index} は現在接続中です。削除すると Bluetooth 接続が切断されます。よろしいですか？`
                          : `BT #${slot.index} (${slot.address}) のペアリング登録を削除しますか？`;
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

      {/* 接続状態と GATT チャンネル */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">BLE デバイス接続状態</span>
            <span className="row-desc mono">
              {onDongle && !tb.available
                ? "ドングル接続中は停止しています"
                : status.found
                ? `${status.deviceName} (${status.bluetoothAddress}) / 最終更新 ${updatedStr}`
                : status.lastError ?? "未検出"}
            </span>
          </div>
          <div className="row-control">
            <span className="status-chip">
              <span
                className={`status-dot${status.connected && !onDongle ? " online" : ""}`}
                aria-hidden="true"
              />
              {onDongle ? "停止中" : status.connected ? "接続中" : "未接続"}
            </span>
            <button type="button" className="btn btn-sm" onClick={onRefresh} disabled={refreshing}>
              <RefreshCw size={14} strokeWidth={1.5} /> 今すぐ更新
            </button>
          </div>
        </div>

        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">監視対象デバイス名フィルタ</span>
            <span className="row-desc">ペアリング済み BLE デバイスから名前一致で自動取得します</span>
          </div>
          <div className="row-control">
            <input
              className="input input-sm"
              style={{ width: 152 }}
              aria-label="デバイス名フィルタ"
              value={settings.deviceNameFilter}
              onChange={(e) => onUpdateSettings({ deviceNameFilter: e.target.value })}
            />
            <button type="button" className="btn btn-sm" onClick={onScanDevices}>
              ペアリング一覧
            </button>
          </div>
        </div>

        {devices.length > 0 && (
          <div className="section-row wrap-row">
            <div className="row-label">
              <span className="row-title">検出済みペアリング BLE デバイス</span>
              <span className="row-desc">クリックすると監視対象にセットします</span>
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

        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">
              検出された GATT Battery Service ({status.channels.length} 系統)
            </span>
            <span className="row-desc">
              ZMK の BATTERY_LEVEL_PROXY により右 (0) と左 (1) が別チャンネルで配信されます
            </span>
          </div>
          <div className="row-control">
            {status.channels.length === 0 ? (
              <span className="row-desc">未検出</span>
            ) : (
              status.channels.map((ch) => (
                <span key={ch.index} className="badge mono">
                  #{ch.index} {ch.label}: {ch.percent}%
                </span>
              ))
            )}
          </div>
        </div>
      </div>
    </>
  );
}
