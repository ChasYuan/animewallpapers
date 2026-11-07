import { test } from 'node:test';
import assert from 'node:assert/strict';
import { revealPanelPage } from '../src/lib/panel-page.ts';

async function fixture(run) {
  const previous = ['document', 'requestAnimationFrame'].map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  const origin = {}, body = {}, other = {};
  const document = { activeElement: origin, body };
  let frame, target, focusOptions;
  const control = { getBoundingClientRect: () => ({top:260,bottom:280}), focus(options) { focusOptions = options; document.activeElement = control; } };
  const row = { getBoundingClientRect: () => ({top:230}), querySelector: () => control };
  const panel = {
    open: true, isConnected: true, scrollTop: 120, clientTop: 1, clientHeight:200,
    getBoundingClientRect: () => ({top:100}), querySelector: () => target,
  };
  target = row;
  Object.defineProperty(globalThis, 'document', {value:document, configurable:true});
  Object.defineProperty(globalThis, 'requestAnimationFrame', {value:callback => { frame = callback; }, configurable:true});
  const start = async (current = () => true, scrollArea) => {
    const result = revealPanelPage(panel, '.row', 'button', origin, current, scrollArea);
    // Svelte提交后仍须等待布局帧，不能提前按旧行测量。
    for (let i = 0; i < 10 && !frame; ++i) await Promise.resolve();
    assert.equal(typeof frame, 'function');
    return {result, finish() { frame(0); }};
  };
  try {
    await run({origin, body, other, document, control, row, panel, start,
      setTarget: value => { target = value; }, options: () => focusOptions});
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else delete globalThis[name];
    }
  }
}

test('翻页在DOM与布局完成后聚焦首条，只调整当前面板', async () => fixture(async state => {
  const pending = await state.start();
  assert.equal(state.panel.scrollTop, 120);
  assert.equal(state.document.activeElement, state.origin);
  pending.finish(); await pending.result;
  assert.equal(state.document.activeElement, state.control);
  assert.deepEqual(state.options(), {preventScroll:true});
  assert.equal(state.panel.scrollTop, 241);
}));

test('详情下载回执只滚动内侧详情区，外层图片弹窗保持原位置', async () => fixture(async state => {
  const details = { scrollTop: 15, clientTop: 0, clientHeight: 90, getBoundingClientRect: () => ({top:180}) };
  const pending = await state.start(() => true, details);
  pending.finish(); await pending.result;
  assert.equal(state.document.activeElement, state.control);
  assert.equal(details.scrollTop, 57);
  assert.equal(state.panel.scrollTop, 120);
}));

test('布局等待期间主动移焦、关闭、销毁或请求过期均不抢焦点／滚动', async () => {
  for (const change of ['focus','close','disconnect','revision']) await fixture(async state => {
    let current = true;
    const pending = await state.start(() => current);
    if (change === 'focus') state.document.activeElement = state.other;
    if (change === 'close') state.panel.open = false;
    if (change === 'disconnect') state.panel.isConnected = false;
    if (change === 'revision') current = false;
    pending.finish(); await pending.result;
    assert.equal(state.panel.scrollTop, 120);
    assert.equal(state.options(), undefined);
  });
});

test('禁用翻页按钮失焦到body或面板时仍定位，错误／空页可直接聚焦', async () => {
  for (const fallback of ['body','panel','status','missing']) await fixture(async state => {
    const pending = await state.start();
    if (fallback === 'body') state.document.activeElement = state.body;
    if (fallback === 'panel') state.document.activeElement = state.panel;
    if (fallback === 'status') state.setTarget({
      querySelector: () => null, getBoundingClientRect: () => ({top:230,bottom:250}),
      focus() { state.document.activeElement = this; },
    });
    if (fallback === 'missing') state.setTarget(null);
    pending.finish(); await pending.result;
    assert.equal(state.panel.scrollTop, fallback === 'missing' ? 120 : 241);
    if (fallback !== 'missing') assert.notEqual(state.document.activeElement, state.origin);
  });
});

test('条目高于面板时优先显示操作，超长状态正文则对齐正文起点', async () => {
  await fixture(async state => {
    state.control.getBoundingClientRect = () => ({top:580,bottom:600});
    const pending = await state.start(); pending.finish(); await pending.result;
    assert.equal(state.panel.scrollTop, 427);
    assert.equal(state.document.activeElement, state.control);
    assert.equal(600 - (state.panel.scrollTop - 120), 293);
  });
  await fixture(async state => {
    const status = {querySelector: () => null, getBoundingClientRect: () => ({top:230,bottom:1000}), focus() {state.document.activeElement = this;}};
    state.setTarget(status);
    const pending = await state.start(); pending.finish(); await pending.result;
    assert.equal(state.panel.scrollTop, 241);
    assert.equal(state.document.activeElement, status);
  });
});
