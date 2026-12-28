import type { ReactNode } from "react";
import type { LucideProps } from "lucide-react";

/**
 * 画面ごとのアイコン。M2R の実物と、その画面で設定するものを題材にしている。
 * 16px で表示したときに線がにじまないよう、16 × 16 の格子に 1px の線で描く。
 * 塗りつぶすのは、その画面で操作・注目する部分だけにする。
 */
function navIcon(children: ReactNode) {
  return function NavIcon({ size = 16, strokeWidth: _, ...props }: LucideProps) {
    return (
      <svg
        viewBox="0 0 16 16"
        width={size}
        height={size}
        fill="none"
        stroke="currentColor"
        strokeWidth={1}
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

/** 列ごとに段差のあるキー。1 つだけ選んでいる */
export const KeymapIcon = navIcon(
  <>
    <rect x={1.5} y={4.5} width={3} height={4} rx={0.5} />
    <rect x={1.5} y={10.5} width={3} height={4} rx={0.5} />
    <rect x={6.5} y={1.5} width={3} height={4} rx={0.5} fill="currentColor" />
    <rect x={6.5} y={7.5} width={3} height={4} rx={0.5} />
    <rect x={11.5} y={3.5} width={3} height={4} rx={0.5} />
    <rect x={11.5} y={9.5} width={3} height={4} rx={0.5} />
  </>
);

/** 1 つのキーから、複数の操作が続けて出る */
export const MacroIcon = navIcon(
  <>
    <rect x={1.5} y={5.5} width={5} height={6} rx={0.75} fill="currentColor" />
    <path d="M9.5 3.5h5M9.5 8.5h3M9.5 13.5h5" />
  </>
);

/** 電池と電波 */
export const BatteryIcon = navIcon(
  <>
    <rect x={1.5} y={4.5} width={8} height={7} rx={1.5} />
    <rect x={3} y={6} width={3.5} height={4} rx={0.5} fill="currentColor" stroke="none" />
    <path d="M11.5 6.2a3 3 0 0 1 0 3.6M13.2 4.2a6 6 0 0 1 0 7.6" />
  </>
);

/** ケースの受けに載ったボール */
export const TrackballIcon = navIcon(
  <>
    <circle cx={8} cy={6.5} r={5} />
    <path d="M1.5 9.5v3a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-3" />
    <circle cx={6.5} cy={5} r={1.25} fill="currentColor" stroke="none" />
  </>
);

/** 溝の入ったローラーと、回す向き */
export const EncoderIcon = navIcon(
  <>
    <rect x={1.5} y={1.5} width={7} height={12} rx={2} />
    <path d="M1.5 4.5h7M1.5 7.5h7M1.5 10.5h7" />
    <path d="m11.5 5.5 1.5-2 1.5 2M11.5 9.5l1.5 2 1.5-2" />
  </>
);

/** 光っている LED */
export const LedIcon = navIcon(
  <>
    <path d="M4.5 10.5V8a3 3 0 0 1 6 0v2.5Z" fill="currentColor" />
    <path d="M2.5 10.5h10M5.5 10.5v4M9.5 10.5v3M7.5 1.5v1M2 3.5l1 1M13 3.5l-1 1" />
  </>
);

/** 画面の下端 (macOS は上端) のバーに載った表示 */
export const TaskbarIcon = navIcon(
  <>
    <rect x={1.5} y={2.5} width={13} height={11} rx={1.5} />
    <path d="M1.5 9.5h13" />
    <rect x={10} y={11} width={3} height={1} fill="currentColor" stroke="none" />
  </>
);
export const MenuBarIcon = navIcon(
  <>
    <rect x={1.5} y={2.5} width={13} height={11} rx={1.5} />
    <path d="M1.5 6.5h13" />
    <rect x={10} y={4} width={3} height={1} fill="currentColor" stroke="none" />
  </>
);

/** マイコンに書き込む */
export const FirmwareIcon = navIcon(
  <>
    <path d="M5.5 5.5h-1a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-7a1 1 0 0 0-1-1h-1" />
    <path d="M1.5 8.5h2M1.5 11.5h2M11.5 8.5h2M11.5 11.5h2" />
    <path d="M7.5 1.5v10M5.5 9.5l2 2 2-2" />
  </>
);

/** つまみを動かす調整 */
export const SettingsIcon = navIcon(
  <>
    <path d="M1.5 4.5h7M12.5 4.5h2M1.5 11.5h2M7.5 11.5h7" />
    <circle cx={10.5} cy={4.5} r={2} />
    <circle cx={5.5} cy={11.5} r={2} fill="currentColor" />
  </>
);
