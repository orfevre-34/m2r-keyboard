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
