// トラックボール感度を本体へ送る処理。スライダー操作の間引き・保存の遅延をまとめます。
// UI や Tauri には依存せず、送信・保存・タイマーは呼び出し側から渡します (テストで差し替えるため)。

export interface TrackballValues {
  cpiX: number;
  cpiY: number;
  scrollMul: number;
  scrollDiv: number;
}

/** 精密モード (対象レイヤーのビットマスクと倍率) */
export interface PrecisionValues {
  precisionPercent: number;
  precisionMask: number;
}

/** 動き出しの速さ (待機中の確認間隔の上限の符号 0〜3) */
export interface IdleValues {
  idleCode: number;
}

/**
 * 1 回の送信にまとめる変更。感度 (4 項目すべて)・精密モード (2 項目)・動き出しの速さ (1 項目) のうち、
 * 変更のあったものだけを含む。送信待ちの間に複数回 push すると、項目ごとに最後の値へまとめる。
 */
export type TrackballChange = Partial<TrackballValues> & Partial<PrecisionValues> & Partial<IdleValues>;

export function hasSensitivity(c: TrackballChange): c is TrackballValues {
  return (
    c.cpiX !== undefined && c.cpiY !== undefined &&
    c.scrollMul !== undefined && c.scrollDiv !== undefined
  );
}

export function hasPrecision(c: TrackballChange): c is PrecisionValues {
  return c.precisionPercent !== undefined && c.precisionMask !== undefined;
}

export function hasIdle(c: TrackballChange): c is IdleValues {
  return c.idleCode !== undefined;
}

export interface TrackballSenderOptions<R> {
  /** 本体へ書き込み、読み返した結果を返す。同時に実行するのは 1 件まで */
  send: (values: TrackballChange) => Promise<R>;
  /** 本体の NVS へ保存する。操作が止まって saveDelayMs 後に 1 回だけ呼ぶ */
  save: () => Promise<R>;
  /** 送信が成功したとき。hasNewer が true なら、さらに新しい値が送信待ちなので画面の値を戻さない */
  onSent: (result: R, values: TrackballChange, hasNewer: boolean) => void;
  onSaved: (result: R) => void;
  /** 送信・保存の失敗 (未送信の値と保存は破棄済み) */
  onError: (error: unknown) => void;
  throttleMs?: number;
  saveDelayMs?: number;
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
}

export class TrackballLiveSender<R> {
  private latest: TrackballChange | null = null;
  private inFlight = false;
  private saving = false;
  private lastStart = -Infinity;
  private sendTimer: unknown = null;
  private saveTimer: unknown = null;
  private saveWanted = false;
  private disposed = false;
  private idleWaiters: (() => void)[] = [];
  private readonly options: TrackballSenderOptions<R>;
  private readonly throttleMs: number;
  private readonly saveDelayMs: number;
  private readonly now: () => number;
  private readonly setTimer: (fn: () => void, ms: number) => unknown;
  private readonly clearTimer: (handle: unknown) => void;

  constructor(options: TrackballSenderOptions<R>) {
    this.options = options;
    this.throttleMs = options.throttleMs ?? 150;
    this.saveDelayMs = options.saveDelayMs ?? 800;
    this.now = options.now ?? (() => Date.now());
    this.setTimer = options.setTimer ?? ((fn, ms) => setTimeout(fn, ms));
    this.clearTimer = options.clearTimer ?? ((handle) => clearTimeout(handle as never));
  }

  /** 送信待ち・送信中・保存待ち・保存中のどれかがある */
  get busy(): boolean {
    return (
      this.latest !== null || this.inFlight || this.saving ||
      this.sendTimer !== null || this.saveTimer !== null || this.saveWanted
    );
  }

  /** 最新の値を予約する。送信間隔は throttleMs 以上あけ、最後の値は必ず送る */
  push(values: TrackballChange): void {
    if (this.disposed) return;
    this.latest = this.latest === null ? values : { ...this.latest, ...values };
    if (this.saveTimer !== null) this.clearTimer(this.saveTimer);
    this.saveTimer = this.setTimer(() => {
      this.saveTimer = null;
      this.saveWanted = true;
      this.maybeSave();
    }, this.saveDelayMs);
    this.kick(false);
  }

  /** 画面を離れるとき: 待たずに最後の値を送り、続けて保存する */
  flush(): void {
    if (this.disposed || !this.busy) return;
    if (this.saveTimer !== null) {
      this.clearTimer(this.saveTimer);
      this.saveTimer = null;
      this.saveWanted = true;
    }
    this.kick(true);
    this.maybeSave();
  }

  /** 送信中・保存中の処理がすべて終わるまで待つ (未送信の値は discard 済みであること) */
  whenIdle(): Promise<void> {
    if (!this.inFlight && !this.saving) return Promise.resolve();
    return new Promise((resolve) => this.idleWaiters.push(resolve));
  }

  private notifyIdle(): void {
    if (this.inFlight || this.saving) return;
    const waiters = this.idleWaiters;
    this.idleWaiters = [];
    for (const resolve of waiters) resolve();
  }

  /** 切断・機器の切り替え時: 未送信の値と保存を破棄し、以後は何も送らない */
  dispose(): void {
    this.disposed = true;
    this.discard();
  }

  /** 未送信の値と保存の予約だけを破棄する (送信中の 1 件は完了を待つ) */
  discard(): void {
    this.latest = null;
    this.saveWanted = false;
    if (this.sendTimer !== null) this.clearTimer(this.sendTimer);
    if (this.saveTimer !== null) this.clearTimer(this.saveTimer);
    this.sendTimer = null;
    this.saveTimer = null;
  }

  private kick(immediate: boolean): void {
    if (this.disposed || this.inFlight || this.latest === null) return;
    if (this.sendTimer !== null) {
      if (!immediate) return;
      this.clearTimer(this.sendTimer);
      this.sendTimer = null;
    }
    const wait = immediate ? 0 : Math.max(0, this.lastStart + this.throttleMs - this.now());
    if (wait === 0) {
      this.sendNow();
    } else {
      this.sendTimer = this.setTimer(() => {
        this.sendTimer = null;
        this.sendNow();
      }, wait);
    }
  }

  private sendNow(): void {
    const values = this.latest;
    if (this.disposed || values === null || this.inFlight) return;
    this.latest = null;
    this.inFlight = true;
    this.lastStart = this.now();
    this.options.send(values).then(
      (result) => {
        this.inFlight = false;
        if (this.disposed) return this.notifyIdle();
        this.options.onSent(result, values, this.latest !== null);
        this.kick(false);
        this.maybeSave();
        this.notifyIdle();
      },
      (error) => {
        this.inFlight = false;
        if (this.disposed) return this.notifyIdle();
        this.discard();
        this.options.onError(error);
        this.notifyIdle();
      }
    );
  }

  private maybeSave(): void {
    if (
      this.disposed || !this.saveWanted || this.saving || this.inFlight ||
      this.latest !== null || this.sendTimer !== null
    ) {
      return;
    }
    this.saveWanted = false;
    this.saving = true;
    this.options.save().then(
      (result) => {
        this.saving = false;
        if (this.disposed) return this.notifyIdle();
        this.options.onSaved(result);
        this.maybeSave();
        this.notifyIdle();
      },
      (error) => {
        this.saving = false;
        if (this.disposed) return this.notifyIdle();
        this.discard();
        this.options.onError(error);
        this.notifyIdle();
      }
    );
  }
}
