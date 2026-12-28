/**
 * 横に並んだレイヤー一覧で、縦のホイール操作を左右のスクロールに変える。
 * 横方向の入力 (チルトホイール・タッチパッド) と、Shift や Ctrl を伴う操作はブラウザに任せる。
 */
export function installStripWheelSupport(): void {
  document.addEventListener(
    "wheel",
    (e: WheelEvent) => {
      if (e.ctrlKey || e.shiftKey || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      if (!(e.target instanceof Element)) return;
      const strip = e.target.closest(".km-layer-strip, .hud-layer-strip");
      if (!strip || strip.scrollWidth <= strip.clientWidth) return;
      e.preventDefault();
      const unit = e.deltaMode === WheelEvent.DOM_DELTA_LINE ? 32
        : e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? strip.clientWidth : 1;
      strip.scrollLeft += e.deltaY * unit;
    },
    { passive: false }
  );
}
