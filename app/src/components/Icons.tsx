import type { ReactNode } from "react";
import type { LucideProps } from "lucide-react";

/**
 * 画面ごとのアイコンと、ドングルのアイコン。
 * 18 × 18 の格子に 1.25px の線で描く。小さくても形が分かるよう、部品を減らして角を大きく丸める。
 * im- で始まるクラスは、メニューで選んだときに動く部品 (動きは app.css の「メニューのアイコンの動き」)。
 */
function icon(children: ReactNode) {
  return function Icon({ size = 18, strokeWidth: _, ...props }: LucideProps) {
    return (
      <svg
        viewBox="0 0 18 18"
        width={size}
        height={size}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.25}
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        {...props}
      >
        {children}
      </svg>
    );
  };
}

/** キーボード */
export const KeymapIcon = icon(
  <>
    <rect x={1.5} y={3.5} width={15} height={11} rx={3.5} />
    <g strokeWidth={1.6}>
      <path className="im-key" d="M4.5 7.5h.01" />
      <path className="im-key" d="M7.5 7.5h.01" />
      <path className="im-key" d="M10.5 7.5h.01" />
      <path className="im-key" d="M13.5 7.5h.01" />
    </g>
    <path className="im-space" d="M6.5 11.5h5" />
  </>
);

/** 押すと再生するキー */
export const MacroIcon = icon(
  <>
    <rect className="im-press" x={1.5} y={1.5} width={15} height={15} rx={4.5} />
    <path className="im-play" d="M7.4 6.3v5.4L11.8 9Z" fill="currentColor" />
  </>
);

/** 打鍵と通信の波形 */
export const DiagnosticsIcon = icon(
  <path className="im-signal" pathLength={1} d="M1.5 9h3l2.3-6.5 4.1 13L13.4 9h3.1" />
);

/** 電池 */
export const BatteryIcon = icon(
  <>
    <rect x={1.5} y={4.5} width={13} height={9} rx={3} />
    <rect className="im-charge" x={3.8} y={6.8} width={5} height={4.4} rx={1.3} fill="currentColor" stroke="none" />
    <path d="M16.7 7.8v2.4" />
  </>
);

/** 受けに載ったボール */
export const TrackballIcon = icon(
  <>
    <circle cx={9} cy={7.2} r={5.7} />
    <path d="M1.6 10.5a7.6 7.6 0 0 0 14.8 0" />
    <circle className="im-roll" cx={7.2} cy={5.4} r={1.2} fill="currentColor" stroke="none" />
  </>
);

/** 溝の入ったローラーと、回す向き */
export const EncoderIcon = icon(
  <>
    <rect x={2.5} y={1.5} width={7} height={15} rx={3.5} />
    <path className="im-groove" d="M5 6.5h2M5 9h2M5 11.5h2" />
    <path className="im-up" d="m12.5 6 2-2 2 2" />
    <path className="im-down" d="m12.5 12 2 2 2-2" />
  </>
);

/** 光っている LED */
export const LedIcon = icon(
  <>
    <path d="M5.5 12.5V9a3.5 3.5 0 0 1 7 0v3.5" />
    <path d="M3.5 12.5h11M7.5 12.5v4M10.5 12.5v4" />
    <path className="im-rays" d="M9 1.5v1.2M3.4 4l.8.8M14.6 4l-.8.8" />
  </>
);

/** 画面の下端 (macOS は上端) のバー */
export const TaskbarIcon = icon(
  <>
    <rect x={1.5} y={2.5} width={15} height={13} rx={3.8} />
    <path className="im-bar-bottom" d="M5.5 12h7" strokeWidth={2} />
  </>
);

export const MenuBarIcon = icon(
  <>
    <rect x={1.5} y={2.5} width={15} height={13} rx={3.8} />
    <path className="im-bar-top" d="M5.5 6h7" strokeWidth={2} />
  </>
);

/** 本体に書き込む */
export const FirmwareIcon = icon(
  <>
    <path className="im-tray" d="M5.5 7H5a3 3 0 0 0-3 3v3.5a3 3 0 0 0 3 3h8a3 3 0 0 0 3-3V10a3 3 0 0 0-3-3h-.5" />
    <path className="im-drop" d="M9 1.5v10M6 8.8l3 3 3-3" />
  </>
);

/** つまみを動かす調整 */
export const SettingsIcon = icon(
  <>
    <path className="im-rail-grow im-rail-left" d="M1.5 5.5h6.4" />
    <path className="im-rail-shrink im-rail-right" d="M13.1 5.5h3.4" />
    <path className="im-rail-shrink im-rail-left" d="M1.5 12.5h3.4" />
    <path className="im-rail-grow im-rail-right" d="M10.1 12.5h6.4" />
    <circle className="im-knob-right" cx={10.5} cy={5.5} r={2.6} />
    <circle className="im-knob-left" cx={7.5} cy={12.5} r={2.6} fill="currentColor" />
  </>
);

/** M2R の 2.4GHz ドングル。ケース (hardware/dongle-case) を上から見た形で、左が USB 端子、丸はロゴの球を兼ねたボタン */
export const DongleIcon = icon(
  <>
    <rect x={5.5} y={3.5} width={11} height={11} rx={3.2} />
    <path d="M5.5 6.5h-3a1 1 0 0 0-1 1v3a1 1 0 0 0 1 1h3" />
    <circle cx={12.8} cy={10.8} r={1.25} fill="currentColor" stroke="none" />
  </>
);
