import assert from "node:assert/strict";
import test from "node:test";
import { parseAnsiLine } from "../src/ansi.ts";

const text = (line) => parseAnsiLine(line).spans.map((s) => s.text).join("");

test("PowerShell の見出しは、色コードを消して緑の太字にします", () => {
  const { spans, end } = parseAnsiLine("\x1b[32;1mName \x1b[0m\x1b[32;1mLength\x1b[0m m2r.uf2");
  assert.deepEqual(spans.map((s) => s.text), ["Name ", "Length", " m2r.uf2"]);
  assert.deepEqual(spans[0].style, { color: "#4ade80", bold: true });
  assert.deepEqual(spans[2].style, {});
  assert.deepEqual(end, {});
});

test("色は、リセットされるまで次の行へ続きます", () => {
  const first = parseAnsiLine("\x1b[31mline 1");
  const second = parseAnsiLine("line 2\x1b[m end", first.end);
  assert.equal(second.spans[0].style.color, "#f87171");
  assert.deepEqual(second.spans[1].style, {});
});

test("256 色と RGB を読み、背景色の引数を文字色と取り違えません", () => {
  const color = (line) => parseAnsiLine(line).spans[0].style.color;
  assert.equal(color("\x1b[38;5;196mx"), "rgb(255, 0, 0)");
  assert.equal(color("\x1b[38;2;1;2;3mx"), "rgb(1, 2, 3)");
  assert.equal(color("\x1b[48;5;31mx"), undefined);
  assert.equal(color("\x1b[48;2;31;32;33;35mx"), "#e08bf5");
});

test("色以外の制御文字は消し、普通の角かっこと日本語は残します", () => {
  assert.equal(text("\x1b[2K\x1b[?25l[1/2] ビルド中\x1b[K\r"), "[1/2] ビルド中");
  assert.equal(text("\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x07"), "link");
  assert.equal(text("a\tb"), "a\tb");
  assert.deepEqual(parseAnsiLine("").spans, []);
});
