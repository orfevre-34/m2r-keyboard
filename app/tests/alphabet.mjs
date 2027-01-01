import assert from "node:assert/strict";
import { alphabet, alternateBinding, onishi, rows } from "../src/data/alphabet.ts";

assert.equal([...onishi].sort().join(""), alphabet);
assert.deepEqual(rows.map(row => [...row].map(key => onishi[alphabet.indexOf(key)]).join("")),
  ["QLUMJFWRYP", "EIAOHKTNS", "ZXCVBGD"]);
assert.equal(alternateBinding("&kp E", onishi), "&kp U");
assert.equal(alternateBinding("&mt LCTRL A", onishi), "&mt LCTRL E");
assert.equal(alternateBinding("&lt 8 B", [...alphabet].reverse().join("")), "&lt 8 Y");
for (const key of ["&mt RCTRL MINUS", "&kp DOT", "&lt 2 SPACE", "&kp LC(E)", "&macro E"]) {
  assert.equal(alternateBinding(key, onishi), key);
}

import { deviceLayout, letterIndex, libraryKey, readLibrary, swapKeys } from "../src/data/alphabet.ts";
assert.equal(letterIndex("&mt LCTRL A"), 0);
assert.equal(letterIndex("&lt 8 B"), 1);
assert.equal(letterIndex("&kp LC(A)"), -1);
assert.equal(letterIndex("&mt RCTRL MINUS"), -1);
for (let i = 0; i < 26; i++) {
  for (let j = 0; j < 26; j++) {
    const keys = swapKeys(onishi, i, j);
    assert.equal(keys[i], onishi[j]);
    assert.equal(swapKeys(keys, i, j), onishi);
  }
}
const assigned = { id: "practice", name: "練習", keys: onishi };
const lib = { items: [{ ...assigned, name: "改名後" }], assigned };
assert.equal(deviceLayout(lib, onishi).name, "改名後");
lib.items[0].keys = swapKeys(onishi, 0, 1);
assert.equal(deviceLayout(lib, onishi).id, "device");
assert.equal(deviceLayout(lib, onishi).keys, onishi);
const storage = new Map([["m2r.alternateAlphabet", onishi]]);
Object.defineProperty(globalThis, "localStorage", { value: { getItem: key => storage.get(key) } });
assert.equal(readLibrary().items[0].keys, onishi);
storage.set(libraryKey, JSON.stringify(lib));
assert.deepEqual(readLibrary(), lib);
storage.set(libraryKey, JSON.stringify({ items: [] }));
assert.deepEqual(readLibrary().items, []);
