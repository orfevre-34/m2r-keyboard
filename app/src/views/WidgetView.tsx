import type { AppSettings, KeyboardStatus, WidgetStyle, WidgetTheme } from "../types";

interface WidgetViewProps {
  settings: AppSettings;
  status: KeyboardStatus;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
}

/** Windows 11 タスクバーに調和する落ち着いたセマンティックカラー (widget.rs と同一) */
function batteryTone(pct: number | null, dark: boolean): string {
  if (pct === null) return dark ? "rgba(148, 163, 184, 0.45)" : "rgba(71, 85, 105, 0.45)";
  if (pct >= 80) return dark ? "#34d399" : "#0d9488";
  if (pct >= 20) return dark ? "rgba(203, 213, 225, 0.9)" : "rgba(51, 65, 85, 0.88)";
  return dark ? "#fb7185" : "#dc2626";
}

function BatteryGlyph({
  pct,
  dark,
  scale,
}: {
  pct: number | null;
  dark: boolean;
  scale: number;
}) {
  const frame = dark ? "rgba(203, 213, 225, 0.72)" : "rgba(51, 65, 85, 0.68)";
  const fill = batteryTone(pct, dark);
  const ratio = pct === null ? 0 : Math.max(0.12, Math.min(1, pct / 100));
  return (
    <svg
      width={Math.round(19 * scale)}
      height={Math.round(10 * scale)}
      viewBox="0 0 19 10"
      aria-hidden="true"
      style={{ display: "block", flexShrink: 0 }}
    >
      <rect
        x="0.7"
        y="0.7"
        width="14.6"
        height="8.6"
        rx="2.1"
        fill="none"
        stroke={frame}
        strokeWidth="1.2"
      />
      <rect x="16.3" y="3.1" width="1.7" height="3.8" rx="0.8" fill={frame} />
      {pct !== null && (
        <rect
          x="2.4"
          y="2.4"
          width={11.2 * ratio}
          height="5.2"
          rx="1"
          fill={fill}
        />
      )}
    </svg>
  );
}

const IS_MAC = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

export function WidgetView({ settings, status, onUpdateSettings }: WidgetViewProps) {
  const systemDark =
    typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
  const previewDark =
    settings.widgetTheme === "dark" || (settings.widgetTheme === "auto" && systemDark);
  const lVal = status.leftBattery ?? 84;
  const rVal = status.rightBattery ?? 52;
  const sc = settings.widgetScale;
  const trackBg = previewDark ? "rgba(255, 255, 255, 0.14)" : "rgba(15, 23, 42, 0.13)";
  const macPreviewText =
    settings.widgetStyle === "compact"
      ? `L${lVal} R${rVal}`
      : settings.widgetStyle === "bars"
      ? `L ${lVal}% · R ${rVal}%`
      : `L ${lVal}% R ${rVal}%`;

  return (
    <>
      {/* タスクバー / macOS メニューバー ライブプレビュー */}
      <div className="stage stage-col">
        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">
              {IS_MAC ? "メニューバー ライブプレビュー" : "タスクバー ウィジェット ライブプレビュー"}
            </span>
            <span className="row-desc">
              {IS_MAC
                ? "macOS メニューバーに M2R アイコンと左右バッテリー残量を常時表示します"
                : "通常時はタスクバーに透過して溶け込み、ホバー時のみ極薄の面が浮かびます"}
            </span>
          </div>
          <span className="status-chip">
            <span
              className={`status-dot${settings.widgetEnabled ? " online" : ""}`}
              aria-hidden="true"
            />
            {settings.widgetEnabled ? (IS_MAC ? "メニューバー表示中" : "タスクバー表示中") : "非表示"}
          </span>
        </div>

        <div className="taskbar-preview-shell">
          <div className={`taskbar-strip ${previewDark ? "tb-dark" : "tb-light"}`}>
            {IS_MAC ? (
              <div
                className={`tb-widget-preview ${previewDark ? "dark" : "light"}`}
                style={{ height: 28, padding: "0 10px", gap: 6, fontSize: 12.5, fontWeight: 500 }}
              >
                <span className="tabular">{settings.widgetEnabled ? macPreviewText : "M2R (アイコンのみ)"}</span>
              </div>
            ) : (
              settings.widgetEnabled && (
                <div
                  className={`tb-widget-preview ${previewDark ? "dark" : "light"}`}
                  style={{
                    height: Math.round(34 * sc),
                    marginRight: Math.max(0, Math.min(56, settings.widgetOffsetX)),
                    padding: `0 ${Math.round(9 * sc)}px`,
                    gap: Math.round((settings.widgetStyle === "bars" ? 8 : 10) * sc),
                  }}
                >
                  {settings.widgetStyle === "bars" ? (
                    <>
                      {[
                        { k: "L", v: lVal },
                        { k: "R", v: rVal },
                      ].map((it) => (
                        <span
                          key={it.k}
                          style={{
                            display: "inline-flex",
                            alignItems: "center",
                            gap: Math.round(5 * sc),
                          }}
                        >
                          <BatteryGlyph pct={it.v} dark={previewDark} scale={sc} />
                          <span
                            className="tabular"
                            style={{
                              display: "inline-flex",
                              alignItems: "baseline",
                              gap: Math.round(3 * sc),
                              lineHeight: 1,
                            }}
                          >
                            <span style={{ fontSize: 9.2 * sc, opacity: 0.62, fontWeight: 500 }}>
                              {it.k}
                            </span>
                            <span style={{ fontSize: 11.2 * sc, fontWeight: 600 }}>{it.v}%</span>
                          </span>
                        </span>
                      ))}
                    </>
                  ) : (
                    <>
                      {[
                        { k: "L", v: lVal },
                        { k: "R", v: rVal },
                      ].map((it) => {
                        const compact = settings.widgetStyle === "compact";
                        const colW = Math.round((compact ? 31 : 43) * sc);
                        return (
                          <span
                            key={it.k}
                            style={{
                              display: "inline-flex",
                              flexDirection: "column",
                              justifyContent: "center",
                              gap: Math.round(3 * sc),
                              width: colW,
                            }}
                          >
                            <span
                              className="tabular"
                              style={{
                                display: "flex",
                                justifyContent: "space-between",
                                alignItems: "baseline",
                                lineHeight: 1,
                              }}
                            >
                              <span style={{ fontSize: 9.2 * sc, opacity: 0.62, fontWeight: 500 }}>
                                {it.k}
                              </span>
                              <span style={{ fontSize: 11.2 * sc, fontWeight: 600 }}>
                                {compact ? it.v : `${it.v}%`}
                              </span>
                            </span>
                            <span
                              style={{
                                display: "block",
                                width: "100%",
                                height: Math.max(2, Math.round((compact ? 2.2 : 2.6) * sc)),
                                borderRadius: 999,
                                background: trackBg,
                                overflow: "hidden",
                              }}
                            >
                              <span
                                style={{
                                  display: "block",
                                  width: `${Math.max(8, Math.min(100, it.v))}%`,
                                  height: "100%",
                                  borderRadius: 999,
                                  background: batteryTone(it.v, previewDark),
                                }}
                              />
                            </span>
                          </span>
                        );
                      })}
                    </>
                  )}
                </div>
              )
            )}
            <div
              className="tabular"
              style={{ fontSize: 11.5, opacity: 0.78, textAlign: "right", lineHeight: 1.25 }}
            >
              <div>16:20</div>
              <div>2026/12/13</div>
            </div>
          </div>
        </div>
      </div>

      {/* カスタマイズ項目 */}
      <div className="stage">
        <div className="section-row">
          <div className="row-label">
            <span className="row-title">
              {IS_MAC ? "メニューバーにバッテリー残量を表示" : "タスクバーウィジェットを表示"}
            </span>
            <span className="row-desc">
              {IS_MAC
                ? "オフにするとメニューバーはアイコンのみ表示になります"
                : "有効時は常駐中も WebView を使わず Rust + Win32 のみでタスクバーを描画します"}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.widgetEnabled}
            aria-label={IS_MAC ? "メニューバーにバッテリー残量を表示" : "タスクバーウィジェットを表示"}
            className="toggle"
            onClick={() => onUpdateSettings({ widgetEnabled: !settings.widgetEnabled })}
          />
        </div>

        <div className="section-row wrap-row">
          <div className="row-label">
            <span className="row-title">表示スタイル</span>
            <span className="row-desc">
              {IS_MAC
                ? "メニューバーでの左右バッテリー表記を選びます"
                : "タスクバーでの左右バッテリーの見せ方を選びます"}
            </span>
          </div>
          <div className="segment segment-fixed">
            {(
              [
                ["pill", IS_MAC ? "標準" : "ゲージ"],
                ["bars", IS_MAC ? "区切り付き" : "バッテリー"],
                ["compact", "コンパクト"],
              ] as [WidgetStyle, string][]
            ).map(([val, lbl]) => (
              <button
                key={val}
                type="button"
                className={`segment-btn${settings.widgetStyle === val ? " active" : ""}`}
                onClick={() => onUpdateSettings({ widgetStyle: val })}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        {!IS_MAC && (
          <>
            <div className="section-row wrap-row">
              <div className="row-label">
                <span className="row-title">ウィジェット配色</span>
                <span className="row-desc">「自動」は Windows タスクバーのライト/ダークに追従します</span>
              </div>
              <div className="segment segment-fixed">
                {(
                  [
                    ["auto", "自動"],
                    ["light", "ライト"],
                    ["dark", "ダーク"],
                  ] as [WidgetTheme, string][]
                ).map(([val, lbl]) => (
                  <button
                    key={val}
                    type="button"
                    className={`segment-btn${settings.widgetTheme === val ? " active" : ""}`}
                    onClick={() => onUpdateSettings({ widgetTheme: val })}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="w-offset" className="row-title">
                  システムトレイからの横オフセット
                </label>
                <span className="row-desc">
                  BatteryHub 等と併用する場合は値を増やして重ならない位置へ調整できます
                </span>
              </div>
              <div className="slider-control">
                <input
                  id="w-offset"
                  type="range"
                  min={0}
                  max={260}
                  step={4}
                  value={settings.widgetOffsetX}
                  onChange={(e) => onUpdateSettings({ widgetOffsetX: Number(e.target.value) })}
                />
                <span className="slider-val">{settings.widgetOffsetX} px</span>
              </div>
            </div>

            <div className="section-row wrap-row">
              <div className="row-label">
                <label htmlFor="w-scale" className="row-title">
                  表示サイズ倍率
                </label>
                <span className="row-desc">高 DPI 環境での微調整用</span>
              </div>
              <div className="slider-control">
                <input
                  id="w-scale"
                  type="range"
                  min={0.85}
                  max={1.15}
                  step={0.05}
                  value={settings.widgetScale}
                  onChange={(e) => onUpdateSettings({ widgetScale: Number(e.target.value) })}
                />
                <span className="slider-val">{Math.round(settings.widgetScale * 100)}%</span>
              </div>
            </div>
          </>
        )}

        <div className="section-row">
          <div className="row-label">
            <span className="row-title">ウィンドウを閉じたときに常駐を続ける</span>
            <span className="row-desc">
              {IS_MAC
                ? "ウィンドウを閉じてもメニューバーに常駐し、バッテリー監視を継続します"
                : "× ボタンで非表示にし、タスクバーウィジェットとトレイを維持します"}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.closeToTray}
            aria-label="ウィンドウを閉じたときに常駐"
            className="toggle"
            onClick={() => onUpdateSettings({ closeToTray: !settings.closeToTray })}
          />
        </div>

        <div className="section-row">
          <div className="row-label">
            <span className="row-title">
              {IS_MAC ? "macOS ログイン時に自動起動する" : "Windows サインイン時に自動起動する"}
            </span>
            <span className="row-desc">
              {IS_MAC
                ? "ログイン時にメイン画面を開かず、メニューバーへ常駐起動します (LaunchAgents)"
                : "ログイン時にメイン画面を開かず、タスクバーウィジェットとトレイに常駐起動します"}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.autoStart}
            aria-label={IS_MAC ? "macOS ログイン時に自動起動する" : "Windows サインイン時に自動起動する"}
            className="toggle"
            onClick={() => onUpdateSettings({ autoStart: !settings.autoStart })}
          />
        </div>
      </div>
    </>
  );
}
