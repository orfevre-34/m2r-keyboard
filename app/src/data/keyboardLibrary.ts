import type { KeymapMacro } from "../types";
import { findHidUsage, formatHidUsageKeycode } from "./m2rLayout";

export interface Library {
  revision: number;
  labels: Record<string, string>;
  macros: KeymapMacro[];
}

// Matches m2r_library.c. A zero revision is reserved for a never-initialized device.
export function encodeLibrary({ revision, labels, macros }: Library): number[] {
  const bytes = [1];
  const u16 = (v: number) => bytes.push(v & 255, (v >>> 8) & 255);
  const u32 = (v: number) => { u16(v); u16(v >>> 16); };
  const string = (value: string) => {
    const text = new TextEncoder().encode(value);
    if (text.length > 255) throw new Error("名前はUTF-8で255バイト以内にしてください");
    bytes.push(text.length, ...text);
  };
  u32(revision + 1);
  for (let i = 0; i < 5; i++) string(labels[i] ?? "");
  const used = new Set<string>();
  for (const m of macros) {
    if (!/^m2r_live[1-8]$/.test(m.id) || used.has(m.id)) throw new Error("本体マクロは8件までです");
    used.add(m.id);
    bytes.push(Number(m.id.slice(-1)));
    string(m.displayName);
    for (const ms of [m.waitMs, m.tapMs]) {
      if (!Number.isInteger(ms) || ms < 0 || ms > 500) throw new Error("時間は0〜500msで指定してください");
      u16(ms);
    }
    if (m.bindings.length > 100) throw new Error("1マクロにつき100ステップまでです");
    bytes.push(m.bindings.length);
    for (const binding of m.bindings) {
      const usage = findHidUsage(binding);
      if (!binding.startsWith("&kp ") || !usage || ![7, 12].includes((usage >>> 16) & 255) || !formatHidUsageKeycode(usage)) {
        throw new Error(`本体マクロ未対応のステップ: ${binding}`);
      }
      u32(usage);
    }
  }
  if (bytes.length > 512) throw new Error(`本体容量を超えています (${bytes.length}/512 バイト)`);
  return bytes;
}

export function decodeLibrary(bytes: number[]): Library {
  const data = new DataView(Uint8Array.from(bytes).buffer);
  let p = 0;
  const invalid = new Error("本体データの形式が不正です");
  const byte = () => data.getUint8(p++);
  const u16 = () => byte() | (byte() << 8);
  const u32 = () => (u16() | (u16() << 16)) >>> 0;
  const string = () => {
    const length = byte();
    const text = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(data.buffer, p, length));
    p += length;
    return text;
  };
  if (bytes.length > 512 || byte() !== 1) throw invalid;
  const revision = u32();
  const labels: Record<string, string> = {};
  for (let i = 0; i < 5; i++) {
    const label = string();
    if (label) labels[i] = label;
  }
  const macros: KeymapMacro[] = [];
  while (p < bytes.length) {
    const slot = byte();
    const id = `m2r_live${slot}`;
    if (!slot || slot > 8 || macros.some(m => m.id === id)) throw invalid;
    const displayName = string(), waitMs = u16(), tapMs = u16(), count = byte();
    if (waitMs > 500 || tapMs > 500 || count > 100) throw invalid;
    const bindings = Array.from({ length: count }, () => {
      const usage = u32();
      const key = formatHidUsageKeycode(usage);
      if (!key || findHidUsage(`&kp ${key}`) !== usage) throw invalid;
      return `&kp ${key}`;
    });
    macros.push({ id, displayName, waitMs, tapMs, bindings });
  }
  return { revision, labels, macros };
}
