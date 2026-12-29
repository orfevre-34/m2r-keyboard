import { useLayoutEffect, useRef } from "react";
import type { AnsiSpan } from "../ansi";

export interface BuildLogLine {
  id: number;
  isError: boolean;
  spans: AnsiSpan[];
}

/** 最新の行を追って表示する。上へスクロールしている間は止め、一番下へ戻すと再開する */
export function BuildLog({ lines }: { lines: BuildLogLine[] }) {
  const boxRef = useRef<HTMLDivElement>(null);
  const follow = useRef(true);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    // 次のビルドで空になったら、また最新の行を追う
    if (lines.length === 0) follow.current = true;
    if (follow.current) box.scrollTop = box.scrollHeight;
  }, [lines]);

  return (
    <div
      ref={boxRef}
      className="log-box"
      role="log"
      aria-live="polite"
      aria-label="ビルドログ"
      tabIndex={0}
      onScroll={(e) => {
        const box = e.currentTarget;
        follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
      }}
    >
      {lines.map((l) => (
        <div key={l.id} className={l.isError ? "log-error" : undefined}>
          {l.spans.length === 0 ? "\u00a0" : l.spans.map(({ text, style }, i) => (
            <span
              key={i}
              style={{
                color: style.color,
                fontWeight: style.bold ? 700 : undefined,
                opacity: style.dim ? 0.7 : undefined,
                fontStyle: style.italic ? "italic" : undefined,
                textDecoration: style.underline ? "underline" : undefined,
              }}
            >
              {text}
            </span>
          ))}
        </div>
      ))}
    </div>
  );
}
