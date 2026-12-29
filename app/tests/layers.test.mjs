import assert from "node:assert/strict";
import test from "node:test";
import { remapLayerBinding, studioSnapshotToKeymapLayers } from "../src/data/m2rLayout.ts";

test("移動後もレイヤー参照とエンコーダーを固定 ID で保持します", () => {
  const before = [0, 1, 5].map(studioId => ({ studioId, bindings: [], id: String(studioId), sensorBindings: "sensor" + studioId }));
  const layers = [0, 5, 1].map(id => ({ id, name: String(id), bindings: [] }));
  const after = studioSnapshotToKeymapLayers({ layers }, before);
  assert.equal(after[1].sensorBindings, "sensor5");
  assert.equal(after[2].studioId, 1);
  for (const head of ["mo", "to", "tog", "sl"]) {
    assert.equal(remapLayerBinding("&" + head + " 1", before, after), "&" + head + " 2");
  }
  assert.equal(remapLayerBinding("&lt 2 I", before, after), "&lt 1 I");
  assert.equal(remapLayerBinding("&bt BT_SEL 1", before, after), "&bt BT_SEL 1");
  assert.throws(() => remapLayerBinding("&mo 2", before, before.slice(0, 2)));
});

// ---- A: 存在しない DT ラベルの書き込みを防ぐ変換 ----
import * as layout from "../src/data/m2rLayout.ts";

test("キーのみの保存で空名・補完名・前後の空白を RPC 12 に送らない", () => {
  const layers = ["", "", "  Base "].map((name, id) => ({ id, name, bindings: [] }));
  const draft = studioSnapshotToKeymapLayers({ layers }, [{ displayName: "ローカル表示用の長い名前", bindings: [] }]);
  draft[0].bindings[0] = "&kp A";
  assert.deepEqual(layout.studioLayerRenames(draft, layers), []);
  draft[1].nameBeforeEdit = draft[1].displayName;
  assert.deepEqual(layout.studioLayerRenames(draft, layers), []);
  draft[1].displayName = "記号";
  assert.deepEqual(layout.studioLayerRenames(draft, layers), [{ rename: { id: 1, name: "記号" } }]);
  assert.equal(studioSnapshotToKeymapLayers({ layers }, draft)[1].displayName, "Layer 1");
  draft[1].displayName = "長".repeat(7);
  assert.throws(() => layout.studioLayerRenames(draft, layers));
});

const NODE_NAMES = [
  "Key Press", "Layer-Tap", "Momentary Layer", "Transparent",
  "behavior_m2r_os_kp", "behavior_m2r_os_app_switch", "behavior_lt_desk_gesture",
  "behavior_sensor_rotate_mouse_wheel_up_down", "behavior_win_switcher", "behavior_m2r_enc_kp",
  "Caps Word", "Grave/Escape", "Key Repeat", "behavior_unknown_x",
];
const behaviors = NODE_NAMES.map((displayName, i) => ({ id: i + 1, displayName }));
const idOf = name => behaviors.find(b => b.displayName === name).id;
// 表示順 8 番目のレイヤーだけ固定 ID 4 を持つ並びにして、番号と ID の変換を確かめる
const studioLayers = [0, 1, 2, 3, 5, 6, 7, 8, 4].map(id => ({ id, name: "L" + id, bindings: [] }));
const fmt = (name, param1 = 0, param2 = 0, prev) =>
  layout.formatStudioBinding({ behaviorId: idOf(name), param1, param2 }, behaviors, studioLayers, [], prev);

test("display-name のない m2r 独自 behavior をノード名ではなくラベルと引数で書きます", () => {
  assert.equal(fmt("behavior_m2r_os_app_switch"), "&os_app_switch");
  const win = layout.findKeycodeHidUsage("LC(T)");
  const mac = layout.findKeycodeHidUsage("LG(T)");
  assert.equal(fmt("behavior_m2r_os_kp", win, mac), "&os_kp LC(T) LG(T)");
  assert.equal(fmt("behavior_lt_desk_gesture", 4, 0), "&lt_desk_gesture 8 0");
});

test("m2r 独自 behavior が Studio との往復で同じ binding に戻ります", () => {
  for (const code of ["&os_app_switch", "&os_kp LC(T) LG(T)", "&lt_desk_gesture 8 0"]) {
    const resolved = layout.resolveStudioBinding(code, behaviors, studioLayers, []);
    assert.equal(resolved.ok, true, code);
    assert.equal(layout.formatStudioBinding(resolved.binding, behaviors, studioLayers, []), code);
  }
  const desk = layout.resolveStudioBinding("&lt_desk_gesture 8 0", behaviors, studioLayers, []);
  assert.equal(desk.binding.param1, 4);
});

test("キーに置けないエンコーダー behavior は &trans にします", () => {
  for (const name of ["behavior_sensor_rotate_mouse_wheel_up_down", "behavior_win_switcher", "behavior_m2r_enc_kp"]) {
    assert.equal(fmt(name), "&trans");
    assert.equal(fmt(name, 0, 0, "&kp A"), "&trans");
  }
});

test("未知の behavior は既存の binding を保持し、なければ &trans にします", () => {
  assert.equal(fmt("behavior_unknown_x", 1, 2, "&kp A"), "&kp A");
  assert.equal(fmt("behavior_unknown_x", 1, 2), "&trans");
  // 既存値が壊れた名前でも書き戻さない
  assert.equal(fmt("behavior_unknown_x", 1, 2, "&behavior_unknown_x"), "&trans");
  // キーコードへ戻せない引数は既存値を保持する
  assert.equal(fmt("behavior_m2r_os_kp", 0xffffffff, 0, "&os_kp A B"), "&os_kp A B");
  assert.equal(fmt("behavior_m2r_os_kp", 0xffffffff, 0), "&trans");
});

test("標準 behavior は display-name ではなく正しいラベルで書きます", () => {
  assert.equal(fmt("Caps Word"), "&caps_word");
  assert.equal(fmt("Grave/Escape"), "&gresc");
  assert.equal(fmt("Key Repeat"), "&key_repeat");
});

test("変換できない behavior を持つキーは完全一致として扱いません", () => {
  const exact = (name, p1 = 0, p2 = 0) =>
    layout.isStudioBindingExact({ behaviorId: idOf(name), param1: p1, param2: p2 }, behaviors, studioLayers, []);
  assert.equal(exact("behavior_m2r_os_app_switch"), true);
  assert.equal(exact("Key Press", layout.findKeycodeHidUsage("A")), true);
  assert.equal(exact("behavior_unknown_x"), false);
  assert.equal(exact("behavior_win_switcher"), false);
  assert.equal(exact("behavior_m2r_os_kp", 0xffffffff, 0), false);
});

test("lt_desk_gesture のレイヤー参照も固定 ID で追従します", () => {
  const before = [0, 1, 5].map(studioId => ({ studioId, bindings: [], id: String(studioId), sensorBindings: "" }));
  const after = [0, 5, 1].map(studioId => ({ studioId, bindings: [], id: String(studioId), sensorBindings: "" }));
  assert.equal(layout.remapLayerBinding("&lt_desk_gesture 2 0", before, after), "&lt_desk_gesture 1 0");
  assert.throws(() => layout.remapLayerBinding("&lt_desk_gesture 2 0", before, before.slice(0, 2)));
});

test("2.4GHz の切り替えキーを本体の割り当てと相互に変換する", () => {
  const behaviors = [{ id: 7, displayName: "m2r_rf" }];
  for (const param1 of [0, 1, 2, 6]) {
    const code = "&m2r_rf " + param1;
    const binding = { behaviorId: 7, param1, param2: 0 };
    assert.deepEqual(layout.resolveStudioBinding(code, behaviors, []), { ok: true, binding });
    assert.deepEqual(layout.describeStudioBinding(binding, behaviors, []), { code, exact: true });
  }
  assert.equal(layout.resolveStudioBinding("&m2r_rf 0", [], []).ok, false);
  assert.equal(layout.resolveStudioBinding("&m2r_rf 7", behaviors, []).ok, false);
});
