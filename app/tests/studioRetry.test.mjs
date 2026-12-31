import assert from "node:assert/strict";
import test from "node:test";
import { NO_FAILURE, recordFailure, retryWaitMs } from "../src/studioRetry.ts";

test("自動接続が続けて失敗したら間隔を延ばし、通知は 1 分に 1 回までにします", () => {
  let now = 1_000_000;
  let last = NO_FAILURE;
  assert.equal(retryWaitMs(last, now), 0);
  const waits = [];
  const notifiedAt = [];
  for (let i = 0; i < 8; i++) {
    const { retry, notify } = recordFailure(last, now);
    last = retry;
    if (notify) notifiedAt.push(now);
    const wait = retryWaitMs(last, now);
    waits.push(wait);
    now += wait;
    assert.equal(retryWaitMs(last, now), 0);
  }
  assert.deepEqual(waits, [5_000, 15_000, 60_000, 60_000, 60_000, 60_000, 60_000, 60_000]);
  assert.equal(notifiedAt[0], 1_000_000);
  for (let i = 1; i < notifiedAt.length; i++) assert.ok(notifiedAt[i] - notifiedAt[i - 1] >= 60_000);
});
