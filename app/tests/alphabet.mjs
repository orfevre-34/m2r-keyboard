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
