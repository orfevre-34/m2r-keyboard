import assert from "node:assert/strict";
import test from "node:test";
import {
  TrackballLiveSender,
  hasIdle,
  hasPrecision,
  hasSensitivity,
} from "../src/trackballLiveSender.ts";
import {
  layerIdsToMask,
  maskToLayerIds,
  precisionBlockReason,
  sanitizePrecisionMask,
  togglePrecisionLayer,
} from "../src/trackballPrecision.ts";

// ---- 選べないレイヤーの判定 ----

const ctx = { automouseLayer: 3, scrollLayers: [4], gestureLayers: [[5, 6], [6]] };

test("レイヤー 0・オートマウス・スクロール・ジェスチャーは選べず、理由を返します", () => {
  assert.match(precisionBlockReason(0, ctx).detail, /レイヤー 0/);
  assert.equal(precisionBlockReason(3, ctx).short, "オートマウス");
  assert.equal(precisionBlockReason(4, ctx).short, "スクロール");
  assert.equal(precisionBlockReason(5, ctx).short, "ジェスチャー");
  assert.equal(precisionBlockReason(6, ctx).short, "ジェスチャー");
  for (const id of [1, 2, 7, 31]) assert.equal(precisionBlockReason(id, ctx), null, `id ${id}`);
});

test("マスクに入らないレイヤー番号は選べません", () => {
  for (const id of [-1, 32, 1.5, NaN]) {
    assert.notEqual(precisionBlockReason(id, ctx), null, `id ${id}`);
  }
});

test("マスクとレイヤー id の変換は、最上位ビット (id 31) も符号なしで往復します", () => {
  assert.equal(layerIdsToMask([1, 2, 5]), 0b100110);
  assert.deepEqual(maskToLayerIds(0b100110), [1, 2, 5]);
  assert.equal(layerIdsToMask([31]), 0x8000_0000);
  assert.deepEqual(maskToLayerIds(0x8000_0002), [1, 31]);
  assert.equal(layerIdsToMask([32, -1, 2.5]), 0);
});

test("あとからスクロール等に指定されたレイヤーは、送るマスクから外します", () => {
  // 1・2・3・4・5・7 を指定済みのマスク。0 (bit0) も混ざっていても外す
  const mask = layerIdsToMask([0, 1, 2, 3, 4, 5, 7]);
  assert.deepEqual(maskToLayerIds(sanitizePrecisionMask(mask, ctx)), [1, 2, 7]);
  // 外すものがなければ変わらない
  assert.equal(sanitizePrecisionMask(layerIdsToMask([1, 2]), ctx), layerIdsToMask([1, 2]));
});

test("選べるレイヤーだけ入れ替えられ、選べないレイヤーは押しても増えません", () => {
  let mask = 0;
  mask = togglePrecisionLayer(mask, 2, ctx);
  assert.deepEqual(maskToLayerIds(mask), [2]);
  mask = togglePrecisionLayer(mask, 31, ctx);
  assert.deepEqual(maskToLayerIds(mask), [2, 31]);
  mask = togglePrecisionLayer(mask, 2, ctx);
  assert.deepEqual(maskToLayerIds(mask), [31]);
  for (const id of [0, 3, 4, 5]) {
    assert.deepEqual(maskToLayerIds(togglePrecisionLayer(mask, id, ctx)), [31], `id ${id}`);
  }
});

// ---- 送信の間引き・まとめ・保存 ----

function harness() {
  let now = 0;
  let nextId = 1;
  const timers = new Map();
  const log = { sent: [], saved: 0 };
  const pendingSends = [];
  const pendingSaves = [];
  const sender = new TrackballLiveSender({
    send: (values) =>
      new Promise((resolve) => {
        log.sent.push(values);
        pendingSends.push(() => resolve("ok"));
      }),
    save: () =>
      new Promise((resolve) => {
        log.saved++;
        pendingSaves.push(() => resolve("saved"));
      }),
    onSent: () => {},
    onSaved: () => {},
    onError: () => {},
    now: () => now,
    setTimer: (fn, ms) => {
      const id = nextId++;
      timers.set(id, { at: now + ms, fn });
      return id;
    },
    clearTimer: (id) => timers.delete(id),
  });
  const advance = (ms) => {
    const target = now + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= target).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      now = due[1].at;
      timers.delete(due[0]);
      due[1].fn();
    }
    now = target;
  };
  const settle = async () => {
    for (let i = 0; i < 5; i++) {
      while (pendingSends.length) pendingSends.shift()();
      while (pendingSaves.length) pendingSaves.shift()();
      await Promise.resolve();
      await Promise.resolve();
    }
  };
  return { sender, log, advance, settle };
}

const sens = (cpiX) => ({ cpiX, cpiY: cpiX, scrollMul: 1, scrollDiv: 12 });
const prec = (percent, mask) => ({ precisionPercent: percent, precisionMask: mask });

test("精密モードの操作も 150ms 以上あけて送り、最後の値を送ります", async () => {
  const h = harness();
  h.sender.push(prec(50, 0b10)); // 最初は待たずに送る
  assert.equal(h.log.sent.length, 1);
  for (let p = 55; p <= 90; p += 5) {
    h.advance(10);
    h.sender.push(prec(p, 0b10));
  }
  assert.equal(h.log.sent.length, 1, "送信中は次を送らない");
  await h.settle();
  h.advance(200);
  await h.settle();
  assert.deepEqual(h.log.sent.map((s) => s.precisionPercent), [50, 90]);
});

test("送信待ちの感度・精密モード・動き出しの速さは、項目ごとに最後の値へまとめます", async () => {
  const h = harness();
  h.sender.push(sens(300)); // すぐ送る
  h.advance(10);
  h.sender.push(prec(40, 0b100));
  h.sender.push(sens(800));
  h.sender.push({ idleCode: 2 });
  h.sender.push(prec(30, 0b110));
  await h.settle();
  h.advance(200);
  await h.settle();
  assert.equal(h.log.sent.length, 2);
  const merged = h.log.sent[1];
  assert.equal(merged.cpiX, 800);
  assert.equal(merged.precisionPercent, 30);
  assert.equal(merged.precisionMask, 0b110);
  assert.equal(merged.idleCode, 2);
  assert.ok(hasSensitivity(merged) && hasPrecision(merged) && hasIdle(merged));
  // 感度だけ・精密モードだけの変更は、他の項目を含まない
  assert.ok(!hasPrecision(h.log.sent[0]) && !hasIdle(h.log.sent[0]));
  assert.ok(!hasSensitivity({ idleCode: 1 }) && !hasPrecision({ precisionPercent: 50 }));
});

test("感度と精密モードを続けて操作しても、保存は送信が終わってから 1 回だけです", async () => {
  const h = harness();
  h.sender.push(sens(300));
  await h.settle();
  h.advance(300);
  h.sender.push(prec(50, 0b10));
  await h.settle();
  h.advance(300);
  h.sender.push({ idleCode: 1 });
  await h.settle();
  assert.equal(h.log.saved, 0, "操作中は保存しない");
  h.advance(801);
  await h.settle();
  assert.equal(h.log.saved, 1);
  h.advance(5000);
  await h.settle();
  assert.equal(h.log.saved, 1);
  assert.equal(h.log.sent.length, 3, "どの変更も送られ、保存の予約に打ち消されない");
  assert.equal(h.sender.busy, false);
});

test("送信がまだ終わらないうちに保存の時刻が来ても、送信後に保存します", async () => {
  const h = harness();
  h.sender.push(prec(50, 0b10));
  h.advance(900);
  assert.equal(h.log.saved, 0);
  await h.settle();
  assert.equal(h.log.saved, 1);
});
