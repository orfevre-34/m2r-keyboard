import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Bluetooth, Usb } from "lucide-react";
import { DongleIcon } from "../components/DongleIcon";
import type { OsdNotice } from "../types";

type Phase = "hidden" | "visible" | "leaving";

function applyOsdTheme(theme: string) {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (meta) {
    meta.content = theme === "system" ? "light dark" : theme || "light";
  }
}

export function OsdView() {
  const [notice, setNotice] = useState<OsdNotice | null>(null);
  const [phase, setPhase] = useState<Phase>("hidden");
  const fadeTimerRef = useRef<number | null>(null);
  const hideTimerRef = useRef<number | null>(null);
  const lastSeqRef = useRef<number>(0);

  const clearTimers = useCallback(() => {
    if (fadeTimerRef.current !== null) {
      window.clearTimeout(fadeTimerRef.current);
      fadeTimerRef.current = null;
    }
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
  }, []);

  const present = useCallback(
    (next: OsdNotice) => {
      if (next.seq > 0 && next.seq === lastSeqRef.current) {
        return;
      }
      lastSeqRef.current = next.seq;
      clearTimers();
      applyOsdTheme(next.theme);
      setNotice(next);
      setPhase("visible");

      const holdMs = Math.max(800, next.durationMs || 2000);
      fadeTimerRef.current = window.setTimeout(() => {
        setPhase("leaving");
        hideTimerRef.current = window.setTimeout(() => {
          setPhase("hidden");
        }, 220);
      }, holdMs);
    },
    [clearTimers]
  );

  useEffect(() => {
    document.documentElement.classList.add("osd-root");
    document.body.classList.add("osd-root");

    // ウィンドウ初期化直前に発火した通知も取りこぼさないよう現在アクティブな OSD を確認
    invoke<OsdNotice | null>("get_active_osd")
      .then((initial) => {
        if (initial) present(initial);
      })
      .catch(() => {});

    const unlisten = listen<OsdNotice>("osd-notice", (ev) => {
      if (ev.payload) {
        present(ev.payload);
      }
    });

    return () => {
      clearTimers();
      unlisten.then((f) => f());
    };
  }, [clearTimers, present]);

  if (!notice || phase === "hidden") {
    return null;
  }

  const isUsb = notice.kind === "usb";
  const isDongle = notice.kind === "dongle";
  // ドングル接続中の USB 出力では、BT スロットの情報が無い
  const showSlots = !isDongle && notice.kind !== "ble-switch" && !(isUsb && notice.profiles.length === 0);
  const isBleSelected = notice.selectedTransport === "ble";
  const slots =
    notice.profiles.length > 0
      ? notice.profiles
      : Array.from({ length: 5 }, (_, i) => ({
          index: i,
          paired: false,
          connected: false,
          active: i === notice.activeProfile,
        }));

  return (
    <div className="osd-stage" role="status" aria-live="polite" aria-atomic="true">
      <div className={`osd-card ${phase} tone-${notice.stateKind}`}>
        <div className="osd-main-row">
          <div key={`icon-${notice.seq}`} className={`osd-icon-box tone-${notice.stateKind}`}>
            {isDongle ? (
              <DongleIcon size={16} strokeWidth={1.5} aria-hidden="true" />
            ) : isUsb ? (
              <Usb size={16} strokeWidth={1.5} aria-hidden="true" />
            ) : (
              <Bluetooth size={16} strokeWidth={1.5} aria-hidden="true" />
            )}
          </div>

          <div className="osd-copy">
            <div className="osd-title-row">
              <span className="osd-title">{notice.title}</span>
              {notice.osLabel && <span className="osd-os-tag">{notice.osLabel}</span>}
            </div>
            <span className="osd-subtitle">{notice.subtitle}</span>
          </div>
        </div>

        <div className="osd-foot-row">
          <div className="osd-slot-strip" aria-hidden="true">
            {showSlots && slots.map((slot) => {
              const cls = [
                "osd-slot-chip",
                slot.active ? (isBleSelected ? "active-ble" : "active-standby") : "",
                !slot.active && slot.connected ? "connected" : "",
                !slot.active && !slot.connected && slot.paired ? "paired" : "",
              ]
                .filter(Boolean)
                .join(" ");
              return (
                <span key={slot.index} className={cls}>
                  {slot.index}
                </span>
              );
            })}
          </div>

          <span className={`osd-state-chip tone-${notice.stateKind}`}>
            <span className="osd-state-dot" aria-hidden="true" />
            {isDongle ? "ドングル" : notice.selectedTransport === "usb" ? "USB" : "Bluetooth"} {notice.stateLabel}
          </span>
        </div>
      </div>
    </div>
  );
}
