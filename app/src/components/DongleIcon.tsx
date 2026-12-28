import type { LucideProps } from "lucide-react";

/**
 * M2R の 2.4GHz ドングル。ケース (hardware/dongle-case) を上から見た形を、Lucide の線に合わせて単純にしたもの。
 * 左が USB 端子、右の丸はロゴの球を兼ねたボタン。ロゴの m は 14〜18px でつぶれるため描かない。
 */
export function DongleIcon({ size = 24, strokeWidth = 2, ...props }: LucideProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...props}
    >
      <path d="M10 5h9.5A2.5 2.5 0 0 1 22 7.5v9a2.5 2.5 0 0 1-2.5 2.5H10l-2.5-2.5v-9Z" />
      <path d="M7.5 8.5H2v7h5.5" />
      <circle cx={17.5} cy={14.5} r={1.5} fill="currentColor" stroke="none" />
    </svg>
  );
}
