import assert from "node:assert/strict";
import test from "node:test";
import { TrackballLiveSender } from "../src/trackballLiveSender.ts";

// 手動で進められる時計とタイマー
function harness({ failSend = false } = {}) {
  let now = 0;
  let nextId = 1;
  const timers = new Map();
  const log = { sent: [], saved: 0, errors: [], sentFlags: [], savedResults: 0 };
  const pendingSends = [];
  const pendingSaves = [];
  const sender = new TrackballLiveSender({
    send: (values) =>
      new Promise((resolve, reject) => {
        log.sent.push(values);
        pendingSends.push(() => (failSend ? reject(new Error("fail")) : resolve({ echoed: values })));
      }),
    save: () =>
      new Promise((resolve) => {
        log.saved++;
        pendingSaves.push(() => resolve("saved"));
      }),
    onSent: (_result, values, hasNewer) => log.sentFlags.push([values.cpiX, hasNewer]),
    onSaved: () => log.savedResults++,
    onError: (error) => log.errors.push(error),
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
    // 送信・保存の応答を返し、Promise の後続処理を進める
    for (let i = 0; i < 5; i++) {
      while (pendingSends.length) pendingSends.shift()();
      while (pendingSaves.length) pendingSaves.shift()();
      await Promise.resolve();
      await Promise.resolve();
    }
  };
  return { sender, log, advance, settle, timers, pendingSends };
}

const v = (cpiX) => ({ cpiX, cpiY: cpiX, scrollMul: 1, scrollDiv: 12 });

test("ドラッグ中の送信は 150ms 以上あけ、同時に送るのは 1 件までです", async () => {
  const h = harness();
  h.sender.push(v(300)); // 最初は待たずに送る
  assert.equal(h.log.sent.length, 1);
  for (let i = 1; i <= 10; i++) {
    h.advance(10);
    h.sender.push(v(300 + i * 100));
  }
  // 送信中 (応答待ち) は次を送らない
  assert.equal(h.log.sent.length, 1);
  await h.settle();
  // 応答後も、最初の送信 (t=0) から 150ms 経つまで待つ。ここは t=100
  assert.equal(h.log.sent.length, 1);
  h.advance(40);
  assert.equal(h.log.sent.length, 1);
  h.advance(20);
  assert.equal(h.log.sent.length, 2);
  // 間の値は捨て、その時点の最新値だけを送る
  assert.deepEqual(h.log.sent[1], v(1300));
});

test("最後の値は必ず送ります", async () => {
  const h = harness();
  h.sender.push(v(300));
  await h.settle();
  h.advance(40);
  h.sender.push(v(500));
  h.advance(40);
  h.sender.push(v(900));
  h.advance(500);
  await h.settle();
  assert.deepEqual(h.log.sent.map((s) => s.cpiX), [300, 900]);
});

test("送信の応答は、さらに新しい値が待っているかを知らせます", async () => {
  const h = harness();
  h.sender.push(v(300));
  h.advance(10);
  h.sender.push(v(400)); // 送信中に新しい値が来る
  await h.settle();
  assert.deepEqual(h.log.sentFlags[0], [300, true]);
  h.advance(200);
  await h.settle();
  assert.deepEqual(h.log.sentFlags[1], [400, false]);
});

test("操作が止まって 800ms 後に 1 回だけ保存します", async () => {
  const h = harness();
  h.sender.push(v(300));
  await h.settle();
  for (let i = 0; i < 6; i++) {
    h.advance(300);
    h.sender.push(v(400 + i * 100));
    await h.settle();
  }
  assert.equal(h.log.saved, 0, "操作中は保存しない");
  h.advance(799);
  await h.settle();
  assert.equal(h.log.saved, 0);
  h.advance(2);
  await h.settle();
  assert.equal(h.log.saved, 1);
  assert.equal(h.log.savedResults, 1);
  h.advance(5000);
  await h.settle();
  assert.equal(h.log.saved, 1, "保存は 1 回だけ");
  assert.equal(h.sender.busy, false);
});

test("送信が終わる前に保存の時刻が来ても、送信後に保存します", async () => {
  const h = harness();
  h.sender.push(v(300));
  h.advance(900); // 応答がないまま保存の時刻を過ぎる
  assert.equal(h.log.saved, 0);
  await h.settle();
  assert.equal(h.log.saved, 1);
});

test("dispose すると未送信の値と保存を破棄し、以後は何も送りません", async () => {
  const h = harness();
  h.sender.push(v(300));
  await h.settle();
  h.advance(20);
  h.sender.push(v(800)); // 送信待ち
  h.sender.dispose();
  h.advance(5000);
  await h.settle();
  assert.deepEqual(h.log.sent.map((s) => s.cpiX), [300]);
  assert.equal(h.log.saved, 0);
  h.sender.push(v(900));
  h.advance(5000);
  await h.settle();
  assert.equal(h.log.sent.length, 1);
});

test("flush は待たずに最後の値を送り、続けて保存します", async () => {
  const h = harness();
  h.sender.push(v(300));
  await h.settle();
  h.advance(20);
  h.sender.push(v(700));
  h.sender.flush();
  await h.settle();
  assert.deepEqual(h.log.sent.map((s) => s.cpiX), [300, 700]);
  assert.equal(h.log.saved, 1);
  h.advance(5000);
  await h.settle();
  assert.equal(h.log.saved, 1);
});

test("送信に失敗したら通知し、未送信の値と保存は破棄します", async () => {
  const h = harness({ failSend: true });
  h.sender.push(v(300));
  h.advance(10);
  h.sender.push(v(400));
  await h.settle();
  assert.equal(h.log.errors.length, 1);
  h.advance(5000);
  await h.settle();
  assert.equal(h.log.sent.length, 1);
  assert.equal(h.log.saved, 0);
  assert.equal(h.sender.busy, false);
});

test("whenIdle は送信中の処理が終わってから解決します", async () => {
  const h = harness();
  h.sender.push(v(300));
  h.advance(10);
  h.sender.push(v(500));
  h.sender.discard();
  let idle = false;
  const waiting = h.sender.whenIdle().then(() => {
    idle = true;
  });
  await Promise.resolve();
  assert.equal(idle, false);
  await h.settle();
  await waiting;
  assert.equal(idle, true);
  // 破棄した値は送られない
  h.advance(5000);
  await h.settle();
  assert.deepEqual(h.log.sent.map((s) => s.cpiX), [300]);
});
