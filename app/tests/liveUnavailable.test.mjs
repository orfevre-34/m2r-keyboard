import assert from "node:assert/strict";
import test from "node:test";
import { liveUnavailable } from "../src/liveUnavailable.ts";

const status = (linkMode, connected, encoderLiveAvailable = false) => ({ linkMode, connected, encoderLiveAvailable });

test("ドングル接続中は、ファームウェアの更新を求めない", () => {
  const r = liveUnavailable(status("dongle", true), false);
  assert.equal(r.outdated, false);
  assert.match(r.text, /ドングル/);
  assert.match(liveUnavailable(status("dongle", true, true), false).text, /読み込んでいます/);
});

test("未接続と読み込み中は、ファームウェアの更新を求めない", () => {
  assert.equal(liveUnavailable(status("", false), false).outdated, false);
  assert.equal(liveUnavailable(status("ble", true, true), false).outdated, false);
});

test("接続できているのに対応していないときだけ、更新を求める", () => {
  assert.equal(liveUnavailable(status("ble", true), false).outdated, true);
  assert.equal(liveUnavailable(status("usb", true, true), true).outdated, true);
  // 右側を USB でつなげば、2.4GHz の間も設定を読める
  assert.equal(liveUnavailable(status("dongle", true, true), true).outdated, true);
});
