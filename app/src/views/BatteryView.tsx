import { Bluetooth, Laptop, RefreshCw, Trash2, Usb } from "lucide-react";
import type {
  AppSettings,
  BatteryHistoryPoint,
  BleDeviceInfo,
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
  onSetMacInvertScroll: (enabled: boolean) => void;
}

function barColor(pct: number | null): string {
  if (pct === null) return "var(--ink-muted)";
  if (pct >= 80) return "var(--status-green)";
  if (pct >= 20) return "var(--status-amber)";
  return "var(--status-red)";
}

function Sparkline({
  points,
  pick,
  color,
}: {
  points: BatteryHistoryPoint[];
  pick: (p: BatteryHistoryPoint) => number | null;
  color: string;
}) {
  const vals = points.map(pick).filter((v): v is number => v !== null);
  if (vals.length < 2) {
    return (
      <div className="sparkline-slot">
        <span className="row-desc">計測履歴を収集中</span>
      </div>
    );
  }
  const w = 220;
  const h = 38;
  const coords = vals
    .map((v, i) => {
      const x = (i / (vals.length - 1)) * w;
      const y = h - (v / 100) * (h - 6) - 3;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  return (
    <div className="sparkline-slot">
      <svg className="sparkline-svg" viewBox={`0 0 ${w} ${h}`} aria-hidden="true">
        <polyline
          fill="none"
          stroke={color}
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
          points={coords}
        />
      </svg>
    </div>
  );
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
  onSetMacInvertScroll,
}: BatteryViewProps) {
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
            <span className="row-title">左（Peripheral / エンコーダ）</span>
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
          <Sparkline points={history} pick={(p) => p.left} color={barColor(status.leftBattery)} />
        </div>

        {/* 右ハーフ */}
        <div className="stage">
          <div className="bat-stat-head">
            <span className="row-title">右（Central / トラックボール）</span>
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
          <Sparkline points={history} pick={(p) => p.right} color={barColor(status.rightBattery)} />
        </div>
      </div>

      {/* 出力モードとキーボード本体の Bluetooth 登録一覧 */}
      <div className="stage">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">出力モード (USB / Bluetooth)</span>
            <span className="row-desc">
              {tb.available
                ? `現在: ${outputLabel}（ZMK Studio の BLE 接続は Bluetooth モード時のみ有効）`
                : "出力モードと BT スロット管理を使うには最新の右ファームウェアを書き込んでください"}
            </span>
          </div>
          <div className="row-control">
            {tb.available && (
              <>
                <span
                  className={`badge ${
                    tb.selectedTransport === "usb"
                      ? "badge-accent"
                      : tb.selectedTransport === "ble"
                      ? "badge-ok"
                      : ""
                  }`}
                >
                  {tb.selectedTransport === "usb" ? (
                    <>
                      <Usb size={13} strokeWidth={1.75} /> USB
                    </>
                  ) : tb.selectedTransport === "ble" ? (
                    <>
                      <Bluetooth size={13} strokeWidth={1.75} /> BLE #{tb.activeProfile}
                    </>
                  ) : (
                    "未出力"
                  )}
                </span>
                {ho.available && (
                  <span className={`badge ${ho.activeOs === "macos" ? "badge-accent" : ""}`}>
                    <Laptop size={13} strokeWidth={1.75} />
                    {ho.activeOs === "macos" ? "macOS モード" : "Windows モード"}
                  </span>
                )}
                <div className="segment" role="group" aria-label="出力モード切替">
                  <button
                    type="button"
                    className={`segment-btn${tb.preferredTransport === "usb" ? " active" : ""}`}
                    disabled={btBusy}
                    onClick={() => onSetOutputTransport("usb")}
                  >
                    <Usb size={13} strokeWidth={1.75} /> USB
                  </button>
                  <button
                    type="button"
                    className={`segment-btn${tb.preferredTransport === "ble" ? " active" : ""}`}
                    disabled={btBusy}
                    onClick={() => onSetOutputTransport("ble")}
                  >
                    <Bluetooth size={13} strokeWidth={1.75} /> BLE
                  </button>
                </div>
              </>
            )}
          </div>
        </div>

        {!tb.available ? (
          <div className="notice-inline" style={{ marginTop: 10 }}>
            カスタム GATT 状態サービス (7d2e0002) が見つかりません。ビルド & 書込タブから右ファームウェアを再ビルド・書き込み後、再接続すると出力モードと BT 登録スロット 0〜4 が表示されます。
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

                <div className="section-row">
                  <div className="row-label">
                    <span className="row-title">未設定スロットへ接続 PC の OS を自動記憶</span>
                    <span className="row-desc">
                      新規ペアリングした未設定 (Auto) スロットに接続したとき、この PC の OS（Windows / macOS）を自動でキーボードへ保存します
                    </span>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={settings.autoSyncHostOs}
                    aria-label="未設定スロットへ接続 PC の OS を自動記憶"
                    className="toggle"
                    onClick={() => onUpdateSettings({ autoSyncHostOs: !settings.autoSyncHostOs })}
                  />
                </div>
              </>
            )}

            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">
                  キーボード本体の Bluetooth 登録一覧 ({pairedCount} / {tb.profiles.length} スロット使用中)
                </span>
                <span className="row-desc">
                  各スロットごとに OS（Windows / macOS）を記憶しておくと、接続先切替時にエンコーダーやボールジェスチャーが自動で切り替わります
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
                  <Trash2 size={14} strokeWidth={1.75} /> 全削除 (BT_CLR_ALL)
                </button>
              </div>
            </div>

            {tb.profiles.map((slot) => {
              const memo = settings.btProfileLabels?.[String(slot.index)] ?? "";
              const slotOs = ho.btOs[slot.index] ?? "auto";
              return (
                <div key={slot.index} className="section-row wrap-row">
                  <div className="row-label">
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                      <span className="badge mono">BT #{slot.index}</span>
                      {slot.connected ? (
                        <span className="badge badge-ok">接続中</span>
                      ) : slot.paired ? (
                        <span className="badge badge-accent">登録済</span>
                      ) : (
                        <span className="badge">空き</span>
                      )}
                      {slot.active && <span className="badge badge-warn">選択中</span>}
                      {ho.available && slotOs === "auto" && (
                        <span className="badge" title="未設定（既定は Windows。接続時に自動学習可能）">
                          OS未設定
                        </span>
                      )}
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
                      aria-label={`BT #${slot.index} メモ名`}
                      placeholder="メモ名 (例: MacBook)"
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
                      className="btn btn-sm"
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
                      <Trash2 size={13} strokeWidth={1.75} /> 削除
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
              {status.found
                ? `${status.deviceName} (${status.bluetoothAddress}) / 最終更新 ${updatedStr}`
                : status.lastError ?? "未検出"}
            </span>
          </div>
          <div className="row-control">
            <span className={`badge ${status.connected ? "badge-ok" : ""}`}>
              <Bluetooth size={13} strokeWidth={1.75} />
              {status.connected ? "接続中" : "未接続"}
            </span>
            <button type="button" className="btn btn-sm" onClick={onRefresh} disabled={refreshing}>
              <RefreshCw size={14} strokeWidth={1.75} /> 今すぐ更新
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
