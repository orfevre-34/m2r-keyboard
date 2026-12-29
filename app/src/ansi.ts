/** 端末の色コード (ANSI エスケープ) を、画面に出せる書式へ変換する */
export interface AnsiStyle {
  /** CSS の色。undefined は既定の色 */
  color?: string;
  bold?: boolean;
  dim?: boolean;
  italic?: boolean;
  underline?: boolean;
}

export interface AnsiSpan {
  text: string;
  style: AnsiStyle;
}

// ログの暗い背景で読める 16 色 (30-37、90-97 の順)
const COLORS = [
  "#8b8b94", "#f87171", "#4ade80", "#facc15", "#7aa7ff", "#e08bf5", "#38d3e8", "#d4d4d8",
  "#a1a1aa", "#fca5a5", "#86efac", "#fde047", "#a5c4ff", "#f0abfc", "#7ee7f5", "#ffffff",
];

function color256(n: number): string | undefined {
  if (!(n >= 0 && n <= 255)) return undefined;
  if (n < 16) return COLORS[n];
  if (n >= 232) {
    const v = 8 + (n - 232) * 10;
    return `rgb(${v}, ${v}, ${v})`;
  }
  const level = (v: number) => (v === 0 ? 0 : 55 + v * 40);
  const i = n - 16;
  return `rgb(${level(Math.floor(i / 36))}, ${level(Math.floor(i / 6) % 6)}, ${level(i % 6)})`;
}

function applySgr(style: AnsiStyle, params: string): AnsiStyle {
  const codes = params.split(/[;:]/).map((p) => Number(p || 0));
  let next = { ...style };
  for (let i = 0; i < codes.length; i++) {
    const c = codes[i];
    if (c === 0) next = {};
    else if (c === 1) next.bold = true;
    else if (c === 2) next.dim = true;
    else if (c === 3) next.italic = true;
    else if (c === 4) next.underline = true;
    else if (c === 22) next.bold = next.dim = undefined;
    else if (c === 23) next.italic = undefined;
    else if (c === 24) next.underline = undefined;
    else if (c >= 30 && c <= 37) next.color = COLORS[c - 30];
    else if (c >= 90 && c <= 97) next.color = COLORS[c - 90 + 8];
    else if (c === 39) next.color = undefined;
    else if (c === 38 || c === 48) {
      // 背景色 (48) は表示しないが、続く引数は読み飛ばす
      let color: string | undefined;
      if (codes[i + 1] === 5) {
        color = color256(codes[i + 2]);
        i += 2;
      } else if (codes[i + 1] === 2) {
        const rgb = codes.slice(i + 2, i + 5);
        if (rgb.length === 3 && rgb.every((v) => v >= 0 && v <= 255)) color = `rgb(${rgb.join(", ")})`;
        i += 4;
      }
      if (c === 38 && color) next.color = color;
    }
  }
  return next;
}

// CSI (色・カーソル移動など)、OSC (タイトル・リンク)、その他の 2 文字のエスケープ、残りの制御文字
const CONTROL =
  /\x1b\[([0-9;:<=>?]*)[ -/]*([@-~])|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)?|\x1b[ -/]*[0-~]?|[\x00-\x08\x0b-\x1f\x7f]/g;

/** 1 行を書式ごとに分ける。色は次の行へ続くことがあるので、終わりの書式も返す */
export function parseAnsiLine(line: string, start: AnsiStyle = {}): { spans: AnsiSpan[]; end: AnsiStyle } {
  const spans: AnsiSpan[] = [];
  let style = start;
  let pos = 0;
  const push = (text: string) => {
    if (text) spans.push({ text, style });
  };
  for (const m of line.matchAll(CONTROL)) {
    push(line.slice(pos, m.index));
    pos = m.index + m[0].length;
    if (m[2] === "m" && /^[0-9;:]*$/.test(m[1])) style = applySgr(style, m[1]);
  }
  push(line.slice(pos));
  return { spans, end: style };
}
