export const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
export const rows = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];
// 大西配列で記号と重なる M・J・H・B は R・T・G・B の位置に割り当てます。
const onishiRows = ["QLUMJFWRYP", "EIAOHKTNS", "ZXCVBGD"].join("");
export const onishi = [...alphabet].map((key) => onishiRows[rows.join("").indexOf(key)]).join("");

export function alternateBinding(binding: string, keys: string) {
  return binding.replace(
    /^(&(?:kp|(?:mt|lt)\s+\S+)\s+)([A-Z])$/,
    (_, prefix, key) => prefix + keys[alphabet.indexOf(key)],
  );
}

export const libraryKey = "m2r.alphabets.v1";
export type Layout = { id: string; name: string; keys: string };
export type LayoutLibrary = { items: Layout[]; assigned?: Layout };
export const presets: Layout[] = [
  { id: "onishi", name: "大西配列（記号固定）", keys: onishi },
  { id: "base", name: "QWERTY", keys: alphabet },
];

function validKeys(value: unknown): value is string {
  return typeof value === "string" && [...value].sort().join("") === alphabet;
}

function validLayout(item: Layout) {
  return (
    item &&
    typeof item.id === "string" &&
    typeof item.name === "string" &&
    item.name.trim().length > 0 &&
    validKeys(item.keys)
  );
}

export function readLibrary(): LayoutLibrary {
  try {
    const saved = localStorage.getItem(libraryKey);
    if (saved) {
      const data = JSON.parse(saved);
      if (
        Array.isArray(data.items) &&
        data.items.every(validLayout) &&
        (!data.assigned || validLayout(data.assigned))
      )
        return data;
    }
    const legacy = localStorage.getItem("m2r.alternateAlphabet");
    if (validKeys(legacy)) return { items: [{ id: "legacy", name: "以前の配列", keys: legacy }] };
  } catch {
    /* 保存できない場合は編集時に通知します。 */
  }
  return { items: [] };
}

// 同じ文字配置の複製や、保存後の編集があっても、本体に送った時点の配列を識別します。
export function deviceLayout(library: LayoutLibrary, keys: string): Layout {
  const all = [...library.items, ...presets];
  if (library.assigned?.keys === keys) {
    const saved = library.assigned;
    return (
      all.find((l) => l.id === saved.id && l.keys === keys) ?? {
        ...saved,
        id: "device",
        name: saved.name + "（本体）",
      }
    );
  }
  return all.find((l) => l.keys === keys) ?? { id: "device", name: "本体の配列", keys };
}

export function swapKeys(keys: string, index: number, target: number) {
  if (index < 0 || target < 0 || index >= 26 || target >= 26) return keys;
  const next = [...keys];
  [next[index], next[target]] = [next[target], next[index]];
  return next.join("");
}

export function letterIndex(binding: string) {
  const letter = /^&(?:kp|(?:mt|lt)\s+\S+)\s+([A-Z])$/.exec(binding.trim())?.[1];
  return letter ? alphabet.indexOf(letter) : -1;
}
