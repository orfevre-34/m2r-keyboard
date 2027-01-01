import { useEffect, useRef, useState } from "react";
import {
  Bluetooth,
  Download,
  Lock,
  Plus,
  Radio,
  RotateCcw,
  Save,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { KeyboardMap } from "../components/KeyboardMap";
import {
  ENCODER_PRESETS,
  KEY_CATEGORIES,
  M2R_KEYS,
  MOD_PRESETS,
  findHidUsage,
  formatBindingSummary,
  labelForKeycode,
} from "../data/m2rLayout";
import type { LayerEdit, KeymapLayer, KeymapMacro, StudioSnapshot } from "../types";

type InspectorTab = "key" | "holdtap" | "custom";
type HoldTapSlot = "hold" | "tap";

type HoldValue =
  | { kind: "none" }
  | { kind: "layer"; layer: number }
  | { kind: "mod"; mod: string };

interface KeymapViewProps {
  layers: KeymapLayer[];
  macros: KeymapMacro[];
  studio: StudioSnapshot | null;
  studioBusy: boolean;
  outputTransport: string | null;
  btBusy: boolean;
  onChangeLayers: (layers: KeymapLayer[]) => void;
  onOpenMacros: () => void;
  onOpenLayouts: () => void;
  onOpenEncoder: () => void;
  onSaveConfig: () => void;
  onSwitchToBle: () => void;
  onStudioConnect: () => void;
  onStudioRefresh: () => void;
  onStudioPull: () => void;
  onStudioSetKey: (layerIdx: number, keyPos: number, bindingCode: string, hidUsage?: number) => void;
  onLayerEdit: (edit: LayerEdit, stripTap?: boolean) => Promise<boolean>;
  mouseTarget: number | null;
  onStudioSave: () => void;
  onStudioDiscard: () => void;
  focusRequest?: { layer: number; key: number; seq: number } | null;
  dirty: boolean;
}

function parseHoldTap(raw: string): {
  hold: HoldValue;
  tapKey: string | null;
} {
  const parts = raw.trim().split(/\s+/);
  if (parts[0] === "&lt" && parts.length >= 3) {
    return {
      hold: { kind: "layer", layer: Number(parts[1]) || 0 },
      tapKey: parts[2],
    };
  }
  if (parts[0] === "&mt" && parts.length >= 3) {
    return {
      hold: { kind: "mod", mod: parts[1] },
      tapKey: parts[2],
    };
  }
  if (parts[0] === "&kp" && parts[1]) {
    return { hold: { kind: "none" }, tapKey: parts[1] };
  }
  return { hold: { kind: "none" }, tapKey: null };
}

function buildHoldTapCode(hold: HoldValue, tapKey: string | null): string {
  const tap = tapKey || "SPACE";
  if (hold.kind === "layer") return `&lt ${hold.layer} ${tap}`;
  if (hold.kind === "mod") return `&mt ${hold.mod} ${tap}`;
  return tapKey ? `&kp ${tapKey}` : "&trans";
}

export function KeymapView({
  layers,
  macros,
  studio,
  studioBusy,
  outputTransport,
  btBusy,
  onChangeLayers,
  onOpenMacros,
  onOpenLayouts,
  onOpenEncoder,
  onSaveConfig,
  onSwitchToBle,
  onStudioConnect,
  onStudioRefresh,
  onStudioPull,
  onStudioSetKey,
  onStudioSave,
  onLayerEdit,
  mouseTarget,
  onStudioDiscard,
  focusRequest,
  dirty,
}: KeymapViewProps) {
  const [activeLayer, setActiveLayer] = useState(0);
  const [selectedKey, setSelectedKey] = useState(0);
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("key");
  const [activeSlot, setActiveSlot] = useState<HoldTapSlot>("hold");
  const [holdVal, setHoldVal] = useState<HoldValue>({ kind: "none" });
  const [tapKey, setTapKey] = useState<string | null>(null);

  const [activeCat, setActiveCat] = useState("alpha");
  const [searchQuery, setSearchQuery] = useState("");
  const [customCode, setCustomCode] = useState("");

  useEffect(() => {
    if (!focusRequest) return;
    if (focusRequest.layer >= 0 && focusRequest.layer < layers.length) {
      setActiveLayer(focusRequest.layer);
    }
    if (focusRequest.key >= 0 && focusRequest.key < M2R_KEYS.length) {
      setSelectedKey(focusRequest.key);
    }
  }, [focusRequest, layers.length]);

  const safeIdx = Math.min(activeLayer, Math.max(0, layers.length - 1));
  const layer = layers[safeIdx];
  const strip = useRef<HTMLDivElement>(null);
  // 追加・移動したレイヤーのタブがスクロールで隠れたままにならないようにする
  useEffect(() => {
    strip.current?.children[safeIdx]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [safeIdx, layers.length]);
  const keyMeta = M2R_KEYS[selectedKey] ?? M2R_KEYS[0];
  const currentBinding = layer?.bindings[selectedKey] ?? "&trans";

  // キー切替・外部更新時は値だけを同期し、インスペクタタブは維持してレイアウトシフトを防止する
  useEffect(() => {
    const parsed = parseHoldTap(currentBinding);
    setHoldVal(parsed.hold);
    setTapKey(parsed.tapKey);
    setCustomCode(currentBinding);
  }, [currentBinding, selectedKey, safeIdx]);

  const applyBinding = (code: string) => {
    if (!layer) return;
    const next = layers.map((l, idx) => {
      if (idx !== safeIdx) return l;
      const nb = [...l.bindings];
      nb[selectedKey] = code;
      return { ...l, bindings: nb };
    });
    onChangeLayers(next);
    setCustomCode(code);

    if (studio?.connected && studio.unlocked) {
      onStudioSetKey(safeIdx, selectedKey, code, findHidUsage(code));
    }
  };

  const setHold = (nextHold: HoldValue) => {
    setHoldVal(nextHold);
    applyBinding(buildHoldTapCode(nextHold, tapKey));
  };

  const setTap = (nextTap: string | null) => {
    setTapKey(nextTap);
    applyBinding(buildHoldTapCode(holdVal, nextTap));
  };

  const live = !!studio?.unlocked && layers[0]?.studioId === 0;
  const [drag, setDrag] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const menu = useRef<HTMLDialogElement>(null);
  const removal = useRef<HTMLDialogElement>(null);
  const movable = live && !studioBusy;
  const id = layer?.studioId;
  const removable = live && id !== undefined && (id === 5 || id >= 9);
  const taps = layers.flatMap((l, i) => i === safeIdx ? [] : l.bindings.flatMap(code => {
    const match = code.trim().match(/^&lt\s+(\d+)\s+(.+)$/);
    return match && Number(match[1]) === safeIdx ? [match[2]] : [];
  }));

  const move = async (from: number, to: number) => {
    menu.current?.close();
    if (!movable || from < 1 || to < 1 || to >= layers.length || from === to) return;
    if (await onLayerEdit({ move: { from, to } })) setActiveLayer(to);
  };

  const addLayer = async () => {
    if (studio?.connected) {
      if (await onLayerEdit("add")) setActiveLayer(layers.length);
      return;
    }
    const idx = layers.length;
    const next: KeymapLayer = {
      id: `layer_${idx}`,
      displayName: `Layer ${idx}`,
      bindings: Array(43).fill("&trans"),
      sensorBindings: "&scroll_up_down",
    };
    onChangeLayers([...layers, next]);
    setActiveLayer(idx);
  };

  const removeLayer = () => {
    if (layers.length <= 1 || !safeIdx) return;
    if (studio?.connected) {
      removal.current?.showModal();
      return;
    }
    const next = layers.filter((_, i) => i !== safeIdx);
    onChangeLayers(next);
    setActiveLayer(Math.max(0, safeIdx - 1));
  };

  const updateSensor = (val: string) => {
    onChangeLayers(
      layers.map((l, i) => (i === safeIdx ? { ...l, sensorBindings: val } : l))
    );
  };

  const updateLayerName = (name: string) => {
    onChangeLayers(
      layers.map((l, i) => (i === safeIdx ? {
        ...l, displayName: name,
        nameBeforeEdit: l.studioId === undefined ? undefined : l.nameBeforeEdit ?? l.displayName,
      } : l))
    );
  };

  // パレット絞り込み（登録済みマクロを専用カテゴリとして統合）
  const q = searchQuery.trim().toLowerCase();
  const macroCategory = {
    id: "macro",
    name: `マクロ (${macros.length})`,
    items: macros.map((m) => ({
      code: `&${m.id}`,
      label: m.displayName || m.id,
    })),
  };
  const allCats = [...KEY_CATEGORIES, macroCategory];
  const tapOnlyCats = KEY_CATEGORIES.filter((c) =>
    ["alpha", "num", "mod", "func"].includes(c.id)
  );
  const visibleCats = inspectorTab === "holdtap" ? tapOnlyCats : allCats;
  const currentCat = visibleCats.find((c) => c.id === activeCat) ?? visibleCats[0];
  const paletteItems = q
    ? visibleCats
        .flatMap((c) => c.items)
        .filter(
          (it) =>
            it.label.toLowerCase().includes(q) || it.code.toLowerCase().includes(q)
        )
    : currentCat.items;

  const holdDisplay =
    holdVal.kind === "layer"
      ? `Layer(${holdVal.layer})`
      : holdVal.kind === "mod"
      ? labelForKeycode(holdVal.mod)
      : null;

  return (
    <>
      <dialog ref={menu} className="layer-dialog" onClick={e => {
        if (e.target === e.currentTarget) menu.current?.close();
      }}>
        <strong>{layer?.displayName} を移動</strong>
        <p>右側のレイヤーほど優先されます。</p>
        <button className="btn btn-sm" disabled={safeIdx <= 1} onClick={() => move(safeIdx, safeIdx - 1)}>左へ</button>
        <button className="btn btn-sm" disabled={safeIdx >= layers.length - 1} onClick={() => move(safeIdx, safeIdx + 1)}>右へ</button>
        <button className="btn btn-sm" onClick={() => menu.current?.close()}>閉じる</button>
      </dialog>
      <dialog ref={removal} className="layer-dialog">
        <strong>「{layer?.displayName}」を削除しますか？</strong>
        {mouseTarget === id ? <p>先にトラックボール画面でオートマウスをオフにしてください。</p> :
          <p>{taps.length ? taps.join("、") + " のタップ入力を残し、長押しによる切り替えを解除します。" : ""}
            本体へ保存する前なら「破棄」で戻せます。再追加時には以前の設定が復元される場合があります。</p>}
        <button className="btn btn-sm" autoFocus onClick={() => removal.current?.close()}>キャンセル</button>
        <button className="btn btn-sm btn-primary" disabled={mouseTarget === id || studioBusy} onClick={async () => {
          removal.current?.close();
          if (await onLayerEdit({ remove: safeIdx }, true)) setActiveLayer(safeIdx - 1);
        }}>{taps.length ? "長押しを解除して削除" : "削除"}</button>
      </dialog>
      {/* 1 行固定ツールバー: 左に横スクロール可能なレイヤー切替、右に Studio / 保存アクション */}
      <div className="km-toolbar">
        <div className="km-layers">
          <div ref={strip} className="km-layer-strip" role="tablist" aria-label="レイヤー一覧">
            {layers.map((l, idx) => (
              <button
                key={l.studioId ?? l.id}
                draggable={movable && idx > 0}
                title={idx === 0 ? "先頭固定" : live ? "ドラッグまたは右クリックで移動（右側を優先）" : "本体に接続すると移動できます"}
                onContextMenu={e => {
                  if (!movable || !idx) return;
                  e.preventDefault();
                  setActiveLayer(idx);
                  menu.current?.showModal();
                }}
                onKeyDown={e => {
                  if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
                    e.preventDefault();
                    void move(idx, idx + (e.key === "ArrowRight" ? 1 : -1));
                  }
                }}
                onDragStart={e => {
                  setDrag(idx);
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", String(idx));
                }}
                onDragOver={e => {
                  if (!idx || drag === null) return;
                  e.preventDefault();
                  setOver(idx);
                  e.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest" });
                }}
                onDrop={e => {
                  e.preventDefault();
                  if (drag !== null) void move(drag, idx);
                  setDrag(null);
                  setOver(null);
                }}
                onDragEnd={() => { setDrag(null); setOver(null); }}
                data-drop={over === idx && drag !== null && drag !== idx ? (drag < idx ? "right" : "left") : undefined}
                type="button"
                role="tab"
                aria-selected={idx === safeIdx}
                className={`tab-btn${idx === safeIdx ? " active" : ""}`}
                onClick={() => setActiveLayer(idx)}
              >
                <span className="tab-idx">{idx}</span>
                <span>{l.displayName}</span>
              </button>
            ))}
          </div>
          <button
            type="button"
            className="btn btn-sm btn-ghost btn-icon"
            onClick={addLayer}
            disabled={studioBusy || ((!!studio?.connected || id !== undefined) && (!movable || !studio?.availableLayers))}
            title={live ? "追加可能なレイヤー数 " + studio.availableLayers : "レイヤー追加"}
            aria-label="レイヤー追加"
          >
            <Plus size={14} strokeWidth={1.5} />
          </button>
          {live && <span className="km-layer-room">あと {studio.availableLayers} 枚追加可</span>}
          {layers.length > 1 && (
            <button
              type="button"
              className="btn btn-sm btn-ghost btn-icon"
              onClick={removeLayer}
              disabled={!safeIdx || studioBusy || ((!!studio?.connected || id !== undefined) && (!removable || !movable))}
              title="選択中のレイヤーを削除"
              aria-label="選択中のレイヤーを削除"
            >
              <Trash2 size={14} strokeWidth={1.5} />
            </button>
          )}
        </div>

        <div className="km-actions">
          <button className="btn btn-sm" onClick={onOpenLayouts}>英字配列</button>
          {studio?.connected ? (
            <>
              {!studio.unlocked && (
                <span className="status-chip">
                  <Lock size={14} strokeWidth={1.5} /> ロック中 (Q+P で解除)
                </span>
              )}
              {!studio.unlocked && (
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={onStudioRefresh}
                  disabled={studioBusy}
                >
                  <RotateCcw size={14} strokeWidth={1.5} /> 再確認
                </button>
              )}
              {studio.unlocked && (
                <>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={onStudioPull}
                    disabled={studioBusy}
                    title="キーボード本体に保存されているキーマップを読み込みます"
                  >
                    <Download size={14} strokeWidth={1.5} /> 本体から読込
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={onStudioDiscard}
                    disabled={studioBusy}
                  >
                    <RotateCcw size={14} strokeWidth={1.5} /> 破棄
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm btn-primary"
                    onClick={onStudioSave}
                    disabled={studioBusy}
                  >
                    <Save size={14} strokeWidth={1.5} /> 本体へ保存
                  </button>
                </>
              )}
            </>
          ) : (
            <>
              {outputTransport === "usb" && (
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={onSwitchToBle}
                  disabled={btBusy}
                  title="キーボードの出力先を Bluetooth に切り替えます"
                >
                  <Bluetooth size={14} strokeWidth={1.5} />
                  Bluetooth へ切替
                </button>
              )}
              <button
                type="button"
                className="btn btn-sm"
                onClick={onStudioConnect}
                disabled={studioBusy}
              >
                <Radio size={14} strokeWidth={1.5} />
                本体に接続
              </button>
            </>
          )}

          {id === undefined && <button
            type="button"
            className={`btn btn-sm${dirty ? " btn-primary" : ""}`}
            onClick={onSaveConfig}
          >
            <Save size={14} strokeWidth={1.5} /> ファイルに保存
          </button>}
        </div>
      </div>

      {/* 主役: M2R 実寸物理レイアウトキャンバス（container-type: size で 1120x740〜900x620 に自動収容） */}
      <div className="stage kb-stage-card">
        <div className="kb-stage-box">
          {layer && (
            <KeyboardMap
              bindings={layer.bindings}
              macros={macros}
              selectedIndex={selectedKey}
              onSelect={(idx) => setSelectedKey(idx)}
            />
          )}
        </div>
      </div>

      {/* 高さ固定インスペクタドック: キー選択やタブ切替で全体の高さが一切ズレない */}
      {layer && (
        <div className="picker-dock">
          <div className="picker-head">
            <div className="picker-head-meta">
              <span className="keycap keycap-accent">
                {keyMeta.side} R{keyMeta.row}C{keyMeta.col}
                {keyMeta.isEncoder ? " ENC" : ""}
              </span>
              <span className="picker-binding-readout" title={currentBinding}>
                {formatBindingSummary(currentBinding, macros)}
              </span>
              <span className="picker-binding-raw" title={currentBinding}>
                {currentBinding}
              </span>
            </div>

            <div className="segment" role="tablist" aria-label="キー設定モード">
              {(
                [
                  ["key", "キー"],
                  ["holdtap", "ホールド/タップ"],
                  ["custom", "カスタム"],
                ] as [InspectorTab, string][]
              ).map(([t, lbl]) => (
                <button
                  key={t}
                  type="button"
                  role="tab"
                  aria-selected={inspectorTab === t}
                  className={`segment-btn${inspectorTab === t ? " active" : ""}`}
                  onClick={() => {
                    setInspectorTab(t);
                    if (t === "holdtap") setActiveSlot("hold");
                  }}
                >
                  {lbl}
                </button>
              ))}
            </div>

            <div
              className={`picker-search-wrap${inspectorTab === "custom" ? " hidden-slot" : ""}`}
            >
              <Search size={14} strokeWidth={1.5} className="picker-search-icon" />
              <input
                className="input input-sm picker-search-input"
                aria-label="キー検索"
                placeholder="検索"
                tabIndex={inspectorTab === "custom" ? -1 : 0}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
            </div>
          </div>

          {/* 内部スクロール専用ボディ */}
          <div className="picker-body">
            {inspectorTab === "holdtap" && (
              <div className="holdtap-slots">
                <div
                  role="button"
                  tabIndex={0}
                  className={`slot-box${activeSlot === "hold" ? " active" : ""}`}
                  onClick={() => setActiveSlot("hold")}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") setActiveSlot("hold");
                  }}
                >
                  <span className="slot-label">ホールド（長押し）</span>
                  <div className="slot-value-row">
                    {holdDisplay ? (
                      <span className="slot-pill">{holdDisplay}</span>
                    ) : (
                      <span className="row-desc">下から Layer / 修飾を選択</span>
                    )}
                    {holdDisplay && (
                      <button
                        type="button"
                        className="slot-clear"
                        aria-label="ホールドをクリア"
                        onClick={(e) => {
                          e.stopPropagation();
                          setHold({ kind: "none" });
                        }}
                      >
                        <X size={14} strokeWidth={1.5} />
                      </button>
                    )}
                  </div>
                </div>

                <div
                  role="button"
                  tabIndex={0}
                  className={`slot-box${activeSlot === "tap" ? " active" : ""}`}
                  onClick={() => setActiveSlot("tap")}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") setActiveSlot("tap");
                  }}
                >
                  <span className="slot-label">タップ（短押し）</span>
                  <div className="slot-value-row">
                    {tapKey ? (
                      <span className="slot-pill neutral">{labelForKeycode(tapKey)}</span>
                    ) : (
                      <span className="row-desc">下からキーを選択</span>
                    )}
                    {tapKey && (
                      <button
                        type="button"
                        className="slot-clear"
                        aria-label="タップをクリア"
                        onClick={(e) => {
                          e.stopPropagation();
                          setTap(null);
                        }}
                      >
                        <X size={14} strokeWidth={1.5} />
                      </button>
                    )}
                  </div>
                </div>
              </div>
            )}

            {inspectorTab === "custom" ? (
              <form
                className="inline-field"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (customCode.trim()) applyBinding(customCode.trim());
                }}
              >
                <label htmlFor="custom-binding" className="row-desc">
                  ZMK バインディング式
                </label>
                <input
                  id="custom-binding"
                  className="input input-sm mono"
                  value={customCode}
                  onChange={(e) => setCustomCode(e.target.value)}
                  placeholder="&lt 1 LANG2"
                />
                <button type="submit" className="btn btn-primary btn-sm">
                  適用
                </button>
              </form>
            ) : inspectorTab === "holdtap" && activeSlot === "hold" ? (
              <>
                <div className="picker-grid">
                  {Array.from({ length: live ? layers.length : Math.max(layers.length, 4) }, (_, idx) => {
                    const existing = layers[idx];
                    return (
                      <button
                        key={idx}
                        type="button"
                        className="picker-chip"
                        disabled={idx === safeIdx}
                        onClick={() => {
                          if (idx >= layers.length) {
                            const extra: KeymapLayer[] = [];
                            for (let k = layers.length; k <= idx; k++) {
                              extra.push({
                                id: `layer_${k}`,
                                displayName: `Layer ${k}`,
                                bindings: Array(43).fill("&trans"),
                                sensorBindings: "&scroll_up_down",
                              });
                            }
                            const nextHold: HoldValue = { kind: "layer", layer: idx };
                            setHoldVal(nextHold);
                            const code = buildHoldTapCode(nextHold, tapKey);
                            onChangeLayers(
                              [...layers, ...extra].map((l, li) => {
                                if (li !== safeIdx) return l;
                                const nb = [...l.bindings];
                                nb[selectedKey] = code;
                                return { ...l, bindings: nb };
                              })
                            );
                          } else {
                            setHold({ kind: "layer", layer: idx });
                          }
                        }}
                      >
                        Layer({idx}){existing ? ` ${existing.displayName}` : " (新規)"}
                      </button>
                    );
                  })}
                  {MOD_PRESETS.map((m) => (
                    <button
                      key={m.code}
                      type="button"
                      className="picker-chip"
                      onClick={() => setHold({ kind: "mod", mod: m.code })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              </>
            ) : (
              <>
                {!q && (
                  <div className="picker-cats">
                    {visibleCats.map((c) => (
                      <button
                        key={c.id}
                        type="button"
                        className={`tab-btn${currentCat.id === c.id ? " active" : ""}`}
                        onClick={() => setActiveCat(c.id)}
                      >
                        {c.name}
                      </button>
                    ))}
                  </div>
                )}

                <div className="picker-grid">
                  {paletteItems.length === 0 && currentCat.id === "macro" && !q ? (
                    <div className="inline-field">
                      <span className="row-desc">登録済みマクロがありません</span>
                      <button type="button" className="btn btn-sm" onClick={onOpenMacros}>
                        マクロを作成
                      </button>
                    </div>
                  ) : (
                    paletteItems.map((item) => (
                      <button
                        key={item.code}
                        type="button"
                        className="picker-chip"
                        onClick={() => {
                          if (inspectorTab === "holdtap") {
                            if (item.code.startsWith("&kp ")) {
                              setTap(item.code.slice(4).trim());
                            }
                          } else {
                            applyBinding(item.code);
                          }
                        }}
                      >
                        {item.label}
                      </button>
                    ))
                  )}
                </div>
              </>
            )}
          </div>

          {/* レイヤー名と左エンコーダ回転設定 */}
          <div className="picker-foot">
            <div className="inline-field">
              <label htmlFor="layer-name" className="row-desc">
                レイヤー名
              </label>
              <input
                id="layer-name"
                disabled={studioBusy || (id !== undefined && !live)}
                title={live ? "UTF-8 で19バイトまで" : undefined}
                className="input input-sm"
                value={layer.displayName}
                onChange={(e) => updateLayerName(e.target.value)}
              />
            </div>
            <div className="inline-field">
              <label htmlFor="enc-rot-preset" className="row-desc">
                左エンコーダ回転
              </label>
              <select
                id="enc-rot-preset"
                className="select input-sm"
                value={
                  ENCODER_PRESETS.some((p) => p.code === layer.sensorBindings.trim())
                    ? layer.sensorBindings.trim()
                    : "__custom__"
                }
                onChange={(e) => {
                  if (e.target.value !== "__custom__") {
                    updateSensor(e.target.value);
                  }
                }}
              >
                {ENCODER_PRESETS.map((p) => (
                  <option key={p.code} value={p.code}>
                    {p.label}
                  </option>
                ))}
                <option value="__custom__">カスタム</option>
              </select>
              <input
                id="enc-rot"
                aria-label="左エンコーダ回転 ZMK 式"
                className="input input-sm mono"
                value={layer.sensorBindings}
                onChange={(e) => updateSensor(e.target.value)}
              />
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                onClick={onOpenEncoder}
                title="エンコーダー専用画面で詳細・ライブ制御を開く"
              >
                詳細
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
