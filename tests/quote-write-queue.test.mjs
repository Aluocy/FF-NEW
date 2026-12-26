import assert from 'node:assert/strict';
import {test} from 'node:test';
import {closeWithLegacyHost,collectFloatWrites,createDesktopClose,createWriteQueue,singleFlight} from '../src/quote/writeQueue.ts';

test('closing waits for the in-flight save and still writes after a transient error', async()=>{
  const enqueue=createWriteQueue();
  const steps=[];
  const gate=Promise.withResolvers();
  const saving=enqueue(async()=>{ steps.push('started'); await gate.promise; throw Error('busy'); });
  const leaving=enqueue(async()=>{ steps.push('exit save'); });
  await Promise.resolve();
  assert.deepEqual(steps,['started']);
  gate.resolve();
  await assert.rejects(saving,/busy/);
  await leaving;
  assert.deepEqual(steps,['started','exit save']);
});

test('a float that never acknowledges is not counted as saved', async()=>{
  const writes=collectFloatWrites();
  writes.receive('goods','saved');
  const outcome=writes.wait(['goods','business','truck'],5);
  writes.receive('truck','failed');
  assert.deepEqual(await outcome,['saved','unconfirmed','failed']);
});

test('desktop close waits for acknowledgements, preserves windows on failure and can retry', async()=>{
  const gate=Promise.withResolvers();
  const reports=[],busy=[];
  let prepare=0,destroy=0;
  const close=createDesktopClose(()=>++prepare===1?gate.promise:Promise.resolve(true),async()=>{++destroy},s=>reports.push(s),v=>busy.push(v));
  const first=close();
  await close();
  assert.equal(prepare,1);
  assert.equal(destroy,0);
  gate.resolve(false);
  await first;
  assert.match(reports.at(-1),/未保存/);
  assert.equal(destroy,0);
  assert.deepEqual(busy,[true,false]);
  await close();
  await close();
  assert.equal(prepare,2);
  assert.equal(destroy,1);
});

test('repeated save presses share one write; a later deliberate save can add another version', async()=>{
  const gate=Promise.withResolvers();
  let versions=0;
  const save=singleFlight(async()=>{++versions;await gate.promise});
  const first=save();
  assert.equal(save(),first);
  await Promise.resolve();
  assert.equal(versions,1);
  gate.resolve();
  await first;
  await save();
  assert.equal(versions,2);
});

test('a stale desktop host closes only after saving, while a real close error remains visible', async()=>{
  const steps=[];
  const destroy=closeWithLegacyHost(async()=>{throw 'Command finish_desktop_close not found'},async()=>{steps.push('native close')});
  const close=createDesktopClose(async()=>{steps.push('saved');return true},destroy,()=>{});
  await close();
  assert.deepEqual(steps,['saved','native close']);
  const closeBusy=closeWithLegacyHost(async()=>{throw Error('archive is busy')},async()=>{steps.push('must not close')});
  await assert.rejects(closeBusy,/archive is busy/);
  assert.deepEqual(steps,['saved','native close']);
});

test('a stalled close releases the controls and a late save cannot close the window', async()=>{
  const gate=Promise.withResolvers();
  const messages=[],busy=[];
  let attempts=0,closed=0;
  const close=createDesktopClose(()=>++attempts===1?gate.promise:Promise.resolve(true),async()=>{closed++},s=>messages.push(s),v=>busy.push(v),5);
  await close();
  assert.match(messages.at(-1),/超时/);
  assert.deepEqual(busy,[true,false]);
  gate.resolve(true);
  await Promise.resolve();
  assert.equal(closed,0);
  await close();
  assert.equal(closed,1);
});
