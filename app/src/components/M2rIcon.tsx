import type { SVGProps } from "react";

/**
 * M2R のロゴマーク(正本は assets/logo/m2r-mark.svg)。
 * 左右のアーチは分割キーボード、右足の球はトラックボールを表す。m は文字色に合わせて変わる。
 */
export function M2rIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox="0 0 512 512"
      width={28}
      height={28}
      fill="none"
      aria-hidden="true"
      {...props}
    >
      <g transform="translate(16 70) scale(1)">
        <path
          d="M0 372V140A140 140 0 0 1 280 140V372H184V140A44 44 0 0 0 96 140V372ZM248.3 22.23A140 140 0 0 1 464 140V239.07A84 84 0 0 0 368 239.07V140A44 44 0 0 0 296.3 105.81A160 160 0 0 0 248.3 22.23Z"
          fill="currentColor"
        />
        <circle cx={416} cy={308} r={64} fill="#8A94A6" />
      </g>
    </svg>
  );
}
