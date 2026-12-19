import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'vite';

const server = await createServer({ server: { middlewareMode: true, hmr: false }, configFile: false, optimizeDeps: { noDiscovery: true } });
after(() => server.close());
const { encodeLibrary, decodeLibrary } = await server.ssrLoadModule('/src/data/keyboardLibrary.ts');
const { textToMacroBindings, tryDecodeMacroText, resolveStudioBinding } = await server.ssrLoadModule('/src/data/m2rLayout.ts');
const macro = { id: 'm2r_live7', displayName: '文字列', tapMs: 10, waitMs: 500, bindings: ['&kp LC(C)', '&kp LA(TAB)'] };
const sample = { revision: 3, labels: {0: '仕事', 4: 'Mac'}, macros: [macro] };
test('persistent slots, UTF-8 labels, timing and shortcuts', () => {
  assert.deepEqual(decodeLibrary(encodeLibrary(sample)), { ...sample, revision: 4 });
  assert.deepEqual(decodeLibrary([1,0,0,0,0,0,0,0,0,0]), { revision: 0, labels: {}, macros: [] });
  const behaviors = [{ id: 42, displayName: macro.id }, { id: 1, displayName: macro.displayName }];
  assert.equal(resolveStudioBinding('&m2r_live7', behaviors, [], [macro]).binding.behaviorId, 42);
});
test('text input roundtrip', () => {
  const text = Array.from({length:95}, (_, i) => String.fromCharCode(32+i)).join('');
  const { bindings } = textToMacroBindings(text, { prependEisu: true, appendEnter: true });
  const result = decodeLibrary(encodeLibrary({ ...sample, macros: [{ ...macro, bindings }] }));
  assert.equal(tryDecodeMacroText(result.macros[0].bindings)?.text, text);
});
test('invalid data is never silently truncated', () => {
  assert.throws(() => decodeLibrary(encodeLibrary(sample).slice(0,-1)));
  assert.throws(() => encodeLibrary({ ...sample, macros: [macro, macro] }));
  assert.throws(() => encodeLibrary({ ...sample, labels: {0:'a'.repeat(255),1:'a'.repeat(255)} }));
  assert.throws(() => encodeLibrary({ ...sample, macros: [{ ...macro, bindings: ['&bootloader'] }] }));
});
