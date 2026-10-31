import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';

const source = readFileSync(new URL('./image-visibility-probe.js', import.meta.url), 'utf8');
for (const mode of ['visible', 'hidden']) {
  let attached, actual = mode;
  const probe = vm.runInNewContext(source.replace('__IMAGE_VISIBILITY_MODE__', mode), {
    document: { createElement: () => ({isConnected:false}), head: {append(style) { attached = style; style.isConnected = true; }} },
    getComputedStyle: () => ({visibility:actual}),
  });
  probe.configure();
  assert.ok(attached.textContent.includes(`visibility: ${mode} !important`));
  const image = { complete:true, naturalWidth:300, naturalHeight:200, dataset:{decoded:'true'}, getBoundingClientRect:()=>({width:200,height:150}) };
  assert.equal(probe.observe([image]).mismatches, 0);
  assert.throws(()=>probe.configure());
  actual = mode === 'visible' ? 'hidden' : 'visible';
  assert.equal(probe.observe([image]).mismatches, 1);
  actual = mode;
  image.getBoundingClientRect = () => ({width:0,height:0});
  assert.equal(probe.observe([image]).mismatches, 2);
  image.getBoundingClientRect = () => ({width:200,height:150});
  image.complete = false;
  assert.equal(probe.observe([image]).mismatches, 3);
  attached.isConnected = false;
  assert.throws(()=>probe.observe([image]));
  attached.isConnected = true;
  assert.throws(()=>probe.observe([]));
  assert.throws(()=>probe.observe(Array(257).fill(image)));
}
console.log('image visibility probe: CSS, decode, layout and removed style boundaries passed');
