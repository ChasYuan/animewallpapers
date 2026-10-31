import { test } from 'node:test';
import assert from 'node:assert/strict';
import { revealListResult, revealListPending } from '../src/lib/list-focus.ts';

async function fixture(run) {
  const previous = ['document', 'requestAnimationFrame'].map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  const origin = {}, body = {}, other = {};
  let frame, modal = false, card = null, status = null, options, scroll;
  const document = { activeElement: origin, body, querySelector(selector) {
    if (selector === 'dialog[open]') return modal ? {} : null;
    return selector.startsWith('[data-grid-index') ? card : status;
  } };
  const target = { isConnected:true, focus(value) {options=value; document.activeElement=this;}, scrollIntoView(value) {scroll=value;} };
  Object.defineProperty(globalThis,'document',{value:document,configurable:true});
  Object.defineProperty(globalThis,'requestAnimationFrame',{value:callback=>{frame=callback;},configurable:true});
  const start = async (current=()=>true, pending=false) => {
    const result=(pending?revealListPending:revealListResult)(origin,current);
    for(let i=0;i<10&&!frame;i++) await Promise.resolve();
    assert.equal(typeof frame,'function');
    return {result,finish(){frame(0);}};
  };
  try { await run({origin,body,other,document,target,start,setCard:value=>{card=value;},setStatus:value=>{status=value;},setModal:value=>{modal=value;},options:()=>options,scroll:()=>scroll}); }
  finally { for(const [name,descriptor] of previous) {if(descriptor)Object.defineProperty(globalThis,name,descriptor);else delete globalThis[name];} }
}

test('明确翻页／刷新在布局完成后定位首图，图片优先于重复条目提示',async()=>fixture(async state=>{
  state.setCard(state.target);state.setStatus({focus(){assert.fail('有图片时不跳到提示');}});
  const pending=await state.start();assert.equal(state.options(),undefined);pending.finish();await pending.result;
  assert.equal(state.document.activeElement,state.target);assert.deepEqual(state.options(),{preventScroll:true});assert.deepEqual(state.scroll(),{block:'nearest'});
}));

test('错误／停止／重复页／空页可聚焦对应提示，禁用按钮失焦到body仍可恢复',async()=>fixture(async state=>{
  state.setStatus(state.target);state.document.activeElement=state.body;
  const pending=await state.start();pending.finish();await pending.result;
  assert.equal(state.document.activeElement,state.target);assert.deepEqual(state.scroll(),{block:'nearest'});
}));

test('主动移焦、打开弹窗、查询换代、销毁或已移除目标不能抢焦点和滚动',async()=>{
  for(const change of ['focus','modal','generation','disconnect','missing'])await fixture(async state=>{
    let current=true;state.setCard(state.target);const pending=await state.start(()=>current);
    if(change==='focus')state.document.activeElement=state.other;
    if(change==='modal')state.setModal(true);
    if(change==='generation')current=false;
    if(change==='disconnect')state.target.isConnected=false;
    if(change==='missing')state.setCard(null);
    pending.finish();await pending.result;assert.equal(state.options(),undefined);assert.equal(state.scroll(),undefined);
  });
});

test('慢请求定位可取消按钮；快速完成／主动输入／弹窗仍不抢焦点',async()=>{
  await fixture(async state=>{
    state.setStatus(state.target);const pending=await state.start(()=>true,true);
    pending.finish();await pending.result;assert.equal(state.document.activeElement,state.target);
  });
  for(const change of ['finished','input','modal'])await fixture(async state=>{
    let current=true;state.setStatus(state.target);const pending=await state.start(()=>current,true);
    if(change==='finished')current=false;
    if(change==='input')state.document.activeElement=state.other;
    if(change==='modal')state.setModal(true);
    pending.finish();await pending.result;assert.equal(state.options(),undefined);
  });
});
