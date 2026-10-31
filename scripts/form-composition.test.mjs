import { test } from 'node:test';
import assert from 'node:assert/strict';
import { guardFormComposition } from '../src/lib/form-composition.ts';

const event = (name, fields = {}) => Object.assign(new Event(name, {cancelable:true}), fields);

test('组合中不能触发表单业务；结束后明确提交可以继续', () => {
  const form = new EventTarget();
  const guard = guardFormComposition(form);
  let submissions = 0;
  form.addEventListener('submit', () => { ++submissions; });
  form.dispatchEvent(event('compositionstart'));
  assert.equal(form.dispatchEvent(event('submit')), false);
  assert.equal(submissions, 0);
  // 组合期间不吞输入法按键，让IME完成候选确认。
  assert.equal(form.dispatchEvent(event('keydown', {key:'Enter',keyCode:229,isComposing:true})), true);
  form.dispatchEvent(event('compositionend'));
  form.dispatchEvent(event('keydown', {key:'Enter',keyCode:13,isComposing:false}));
  assert.equal(form.dispatchEvent(event('submit')), true);
  assert.equal(submissions, 1);
  // 关闭面板／切换控件时可能没有新的compositionend，不得永久阻塞表单。
  form.dispatchEvent(event('compositionstart')); form.dispatchEvent(event('focusout'));
  assert.equal(form.dispatchEvent(event('submit')), true);
  assert.equal(submissions, 2);
  guard.destroy();
});

test('组合结束后的229确认键不提交，普通Enter和其他IME按键保留默认行为', () => {
  const form = new EventTarget();
  const guard = guardFormComposition(form);
  form.dispatchEvent(event('compositionstart')); form.dispatchEvent(event('compositionend'));
  assert.equal(form.dispatchEvent(event('keydown', {key:'Enter',keyCode:229,isComposing:false})), false);
  assert.equal(form.dispatchEvent(event('keydown', {key:'Enter',keyCode:13,isComposing:false})), true);
  assert.equal(form.dispatchEvent(event('keydown', {key:'ArrowDown',keyCode:229,isComposing:false})), true);
  assert.equal(form.dispatchEvent(event('keydown', {key:'Enter',keyCode:229,isComposing:true})), true);
  guard.destroy();
});

test('各表单独立，销毁后不残留提交或键盘监听', () => {
  const first = new EventTarget(), second = new EventTarget();
  const a = guardFormComposition(first), b = guardFormComposition(second);
  first.dispatchEvent(event('compositionstart'));
  assert.equal(first.dispatchEvent(event('submit')), false);
  assert.equal(second.dispatchEvent(event('submit')), true);
  a.destroy(); b.destroy();
  assert.equal(first.dispatchEvent(event('submit')), true);
  assert.equal(first.dispatchEvent(event('keydown', {key:'Enter',keyCode:229,isComposing:false})), true);
  second.dispatchEvent(event('compositionstart'));
  assert.equal(second.dispatchEvent(event('submit')), true);
});

test('compositionend先到但Enter仍标记组合时，隐式提交不能触发业务', () => {
  const form = new EventTarget();
  const guard = guardFormComposition(form);
  form.dispatchEvent(event('compositionstart'));form.dispatchEvent(event('compositionend'));
  assert.equal(form.dispatchEvent(event('keydown',{key:'Enter',keyCode:229,isComposing:true})),true);
  assert.equal(form.dispatchEvent(event('submit')),false);
  form.dispatchEvent(event('keydown',{key:'Enter',keyCode:13,isComposing:false}));
  assert.equal(form.dispatchEvent(event('submit')),true);
  form.dispatchEvent(event('keydown',{key:'Enter',keyCode:229,isComposing:true}));
  form.dispatchEvent(event('pointerdown'));
  assert.equal(form.dispatchEvent(event('submit')),true);
  guard.destroy();
});
