/**
 * 全 <input type="range"> に対して、マウスオーバー＋ホイールでの上下調整を有効化する。
 * React の合成 onWheel は passive 扱いになりやすいため、document へ passive: false で
 * 1 つだけ登録し、対象スライダー上でのページスクロール抑止と React onChange 発火を確実に行う。
 */

function findTargetRange(target: EventTarget | null): HTMLInputElement | null {
  if (!(target instanceof Element)) return null;
  if (target instanceof HTMLInputElement && target.type === "range") {
    return target;
  }
  const wrapper = target.closest(".slider-control, .hud-opacity-ctrl");
  if (wrapper) {
    return wrapper.querySelector<HTMLInputElement>('input[type="range"]');
  }
  return null;
}

function stepDecimals(stepAttr: string): number {
  const idx = stepAttr.indexOf(".");
  return idx >= 0 ? stepAttr.length - idx - 1 : 0;
}

export function installRangeWheelSupport(): void {
  const valueSetter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value"
  )?.set;
  if (!valueSetter) return;

  document.addEventListener(
    "wheel",
    (e: WheelEvent) => {
      const input = findTargetRange(e.target);
      if (!input || input.disabled) return;

      // 上スクロール (deltaY < 0) で増加、下スクロール (deltaY > 0) で減少
      let dir = 0;
      if (e.deltaY !== 0) {
        dir = e.deltaY < 0 ? 1 : -1;
      } else if (e.deltaX !== 0) {
        dir = e.deltaX > 0 ? 1 : -1;
      }
      if (dir === 0) return;

      // 端に達していてもスライダー上でのホイールではページをスクロールさせない
      e.preventDefault();

      const stepAttr = input.step && input.step !== "any" ? input.step : "1";
      const step = Number(stepAttr);
      if (!Number.isFinite(step) || step <= 0) return;

      const min = input.min !== "" ? Number(input.min) : 0;
      const max = input.max !== "" ? Number(input.max) : 100;
      const current = Number(input.value);
      if (!Number.isFinite(current)) return;

      const decimals = stepDecimals(stepAttr);
      const rawNext = current + dir * step;
      const clamped = Math.min(max, Math.max(min, rawNext));
      const next = Number(clamped.toFixed(decimals));
      if (next === current) return;

      valueSetter.call(input, String(next));
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
    { passive: false }
  );
}
