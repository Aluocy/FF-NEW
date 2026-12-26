import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import ts from 'typescript';
import { ref, computed, watch, nextTick } from 'vue';

async function setup() {
  const source = await readFile(new URL('../web/src/App.vue', import.meta.url), 'utf8');
  const script = source.match(/<script setup lang="ts">([\s\S]*?)<\/script>/)[1].replace(/^import .*;\r?\n/gm, '');
  let now = 0;
  const requests = [];
  let release;
  const context = vm.createContext({
    ref, computed, watch, nextTick, onMounted() {}, onUnmounted() {},
    localStorage: { getItem() { return '' }, setItem() {} },
    setTimeout() { return 1 }, clearTimeout() {}, clearInterval() {},
    performance: { now: () => now }, console,
    fetch: async (url, options = {}) => {
      const request = { url, method: options.method, body: options.body && JSON.parse(options.body) };
      requests.push(request);
      if (options.method === 'PUT') await new Promise(resolve => release = resolve);
      return { ok: true, json: async () => ({ revision: 2 }) };
    },
  });
  const compiled = ts.transpileModule(script + '\nglobalThis.harness={canvas,canvasDirty,canvasRevision,canvasSaving,selected,inspectedKey,editor,stage,mode,state,sid,eid,nodes,bounds,loadEditor,pointerDown,pointerMove,pointerUp,cancelGesture,fit,selectNode,persistCanvas,changedCanvas,keydown,keyup,blur,setCanvasId(id){canvasEpisodeId=id}};', {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None },
  }).outputText;
  vm.runInContext(compiled, context);
  const h = context.harness;
  h.sid.value = 'series'; h.eid.value = 'old-episode'; h.setCanvasId('old-episode');
  h.loadEditor({ id: 'old-episode', seriesId: 'series', shots: [
    { id: 'one', title: 'first', duration: 6 }, { id: 'two', title: 'second', duration: 6 },
  ] });
  const capture = new Set();
  h.stage.value = { setPointerCapture: id => capture.add(id), hasPointerCapture: id => capture.has(id), releasePointerCapture: id => capture.delete(id), getBoundingClientRect: () => ({ width: 1200, height: 800 }) };
  const event = (x, y, more = {}) => ({ clientX: x, clientY: y, button: 0, pointerId: 1, shiftKey: false, target: { closest: () => false }, preventDefault() {}, ...more });
  return { h, event, requests, time: value => now = value, release: () => release() };
}

test('details open only on a short release, without saving a click as a layout change', async () => {
  const { h, event, time } = await setup();
  const n = h.nodes.value[0];
  h.pointerDown(event(200, 200), n);
  assert.equal(h.inspectedKey.value, '');
  assert.equal(h.selected.value.length, 0);
  time(100); h.pointerUp(event(202, 201));
  assert.equal(h.inspectedKey.value, n.key);
  assert.equal(h.canvasDirty.value, false);
  h.inspectedKey.value = ''; time(200); h.pointerDown(event(200, 200), n);
  time(800); h.pointerUp(event(200, 200));
  assert.equal(h.inspectedKey.value, '', 'holding without moving must not open details');
});

test('drag crosses the origin at different zoom levels and never opens details', async () => {
  for (const z of [.25, .75, 1.5]) {
    const { h, event } = await setup();
    h.canvas.value.viewport.z = z;
    const n = h.nodes.value[0];
    h.pointerDown(event(200, 200), n);
    h.pointerMove(event(200 - 1000*z, 200 - 400*z));
    h.pointerUp(event(200 - 1000*z, 200 - 400*z));
    assert.equal(h.canvas.value.positions[n.key].x, n.x - 1000);
    assert.equal(h.canvas.value.positions[n.key].y, -400);
    assert.equal(h.inspectedKey.value, '');
    assert.equal(h.canvasDirty.value, true);
    h.fit();
    const viewport = h.canvas.value.viewport;
    for (const node of h.nodes.value) {
      assert.ok(node.x * viewport.z + viewport.x >= 59);
      assert.ok(node.y * viewport.z + viewport.y >= 59);
      assert.ok((node.x + node.w) * viewport.z + viewport.x <= 1141);
      assert.ok((node.y + node.h) * viewport.z + viewport.y <= 741);
    }
  }
});

test('group drag keeps node spacing and cancellation restores the original layout', async () => {
  const { h, event } = await setup();
  const [a, b] = h.nodes.value;
  h.selected.value = [a.key, b.key];
  h.pointerDown(event(0, 0), a); h.pointerMove(event(-300, -150));
  assert.equal(h.canvas.value.positions[b.key].x - h.canvas.value.positions[a.key].x, b.x - a.x);
  h.cancelGesture();
  assert.equal(Object.keys(h.canvas.value.positions).length, 0);
  assert.equal(h.canvasDirty.value, false);
  h.pointerDown(event(0, 0), a); h.pointerUp(event(50, 50, { pointerId: 2 }));
  h.pointerUp(event(0, 0));
  assert.equal(h.inspectedKey.value, a.key);
});

test('canvas save stays bound to its owning episode and flushes edits made during a request', async () => {
  const { h, requests, release } = await setup();
  h.canvas.value.positions['shot:one'] = { x: -100, y: -300 };
  h.changedCanvas(); const pending = h.persistCanvas();
  assert.equal(requests[0].url, '/api/episodes/old-episode/canvas');
  h.eid.value = 'new-episode';
  h.canvas.value.positions['shot:one'].y = -700;
  release(); await new Promise(resolve => setImmediate(resolve));
  assert.equal(requests[1].url, '/api/episodes/old-episode/canvas');
  assert.equal(requests[1].body.revision, 2);
  assert.equal(requests[1].body.data.positions['shot:one'].y, -700);
  release(); await pending;
  assert.equal(h.canvasDirty.value, false);
  assert.equal(h.canvasSaving.value, false);
});

test('temporary Space pan restores the selected tool and blur clears a stuck gesture', async () => {
  const { h, event } = await setup();
  h.mode.value = 'hand';
  const key = { target: { closest: () => false }, code: 'Space', key: ' ', repeat: false, preventDefault() {} };
  h.keydown(key); h.keyup(key); assert.equal(h.mode.value, 'hand');
  h.mode.value = 'select'; h.keydown(key);
  h.pointerDown(event(0, 0), h.nodes.value[0]); h.pointerMove(event(100, 50));
  h.blur(); assert.equal(h.mode.value, 'select');
  assert.equal(h.canvas.value.viewport.x, 70);
});
