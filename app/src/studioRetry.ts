/** BLE の切断で、本体への自動接続が続けて失敗した記録 */
export interface StudioRetry {
  failures: number;
  failedAt: number;
  notifiedAt: number;
}

export const NO_FAILURE: StudioRetry = { failures: 0, failedAt: 0, notifiedAt: 0 };

const WAIT_MS = [0, 5_000, 15_000, 60_000];
const NOTIFY_INTERVAL_MS = 60_000;

/** 失敗を記録する。続けて失敗しているあいだ、エラーの通知は 1 分に 1 回までにする */
export function recordFailure(prev: StudioRetry, now: number): { retry: StudioRetry; notify: boolean } {
  const notify = prev.failures === 0 || now - prev.notifiedAt >= NOTIFY_INTERVAL_MS;
  return {
    retry: { failures: prev.failures + 1, failedAt: now, notifiedAt: notify ? now : prev.notifiedAt },
    notify,
  };
}

/** 次に自動接続するまでの待ち時間。続けて失敗するほど長くする */
export function retryWaitMs(retry: StudioRetry, now: number): number {
  return Math.max(0, retry.failedAt + WAIT_MS[Math.min(retry.failures, WAIT_MS.length - 1)] - now);
}
