import { Bluetooth, Unplug, Usb } from "lucide-react";
import { DongleIcon } from "./Icons";
import type { KeyboardStatus } from "../types";

/** 接続モードの表示名と補足。サイドバー・上部・バッテリー画面で同じ文言を使う */
export function linkInfo(status: KeyboardStatus) {
  const slot = status.transportBt.available ? ` #${status.transportBt.activeProfile + 1}` : "";
  const registry = status.hostOs.dongle?.slots;
  const dongleSlot = registry?.active ? ` #${registry.current + 1}` : "";
  switch (status.linkMode) {
    case "dongle":
      return {
        Icon: DongleIcon,
        label: `ドングル${dongleSlot}`,
        detail: status.dongle?.left ? "左右とも接続中" : "左手が未接続",
        tone: status.dongle?.left ? "online" : "warn",
      };
    case "ble":
      return { Icon: Bluetooth, label: `Bluetooth${slot}`, detail: "接続中", tone: "online" };
    case "usb":
      return { Icon: Usb, label: "USB", detail: "有線で接続中", tone: "online" };
    default:
      return {
        Icon: Unplug,
        label: "未接続",
        detail: status.dongle ? "ドングルは待機中" : "キーボードが見つかりません",
        tone: "",
      };
  }
}

/** サイドバーに常に出す接続モード */
export function LinkStatus({ status, onOpen }: { status: KeyboardStatus; onOpen: () => void }) {
  const { Icon, label, detail: linkDetail, tone } = linkInfo(status);
  const os = status.connected && status.hostOs.available && (status.linkMode !== "dongle" || status.hostOs.dongle)
    ? status.hostOs.activeOs === "macos" ? "Mac" : "Windows"
    : null;
  const detail = os && tone === "online" ? `${os} に接続中` : linkDetail;
  return (
    <button
      type="button"
      className="link-status"
      title="接続の詳細を開く"
      aria-label={`接続モード: ${label}、${detail}`}
      onClick={onOpen}
    >
      <Icon size={18} strokeWidth={1.5} aria-hidden="true" />
      <span className="link-status-text">
        <span className="link-status-label">{label}</span>
        <span className="link-status-detail">{detail}</span>
      </span>
      <span className={`status-dot${tone ? ` ${tone}` : ""}`} aria-hidden="true" />
    </button>
  );
}
