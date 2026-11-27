import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compile } from 'svelte/compiler';
import * as runtime from 'svelte/internal/client';
import * as viewer from '../src/lib/viewer.ts';
import { text } from '../src/lib/text.ts';

// 编译实际组件脚本，保留Svelte信号与effect时序；此处不模拟原生图片协议或GUI。
const compiled=compile(readFileSync(new URL('../src/lib/ImageViewer.svelte',import.meta.url),'utf8'),{
  filename:'ImageViewer.svelte',generate:'client',
}).js.code;
const start=compiled.indexOf('\n\t$.push($$props, true);');
const end=compiled.indexOf('\n\tvar fragment =',start);
assert.ok(start>=0 && end>start);
const initialize=new Function('$','$$props','scope',`with(scope) {${compiled.slice(start,end)}
  $.pop();
  return {showIndex,requestImage,previewReady,requestClose,finishPrefetch,move,recordView,zoom,preserveZoom,
    bindElements(panel,stage){dialog=panel;surface=stage},
    setViewport(size){$.set(viewport,size)},
    get historyWrites(){return historyWrites},get viewError(){return $.get(viewError)},
    get previousViewError(){return $.get(previousViewError)},
    get prefetch(){return $.get(nextPrefetch)},
    get variant(){return $.get(requestedVariant)},get ready(){return $.get(highReady)},
    get token(){return $.get(post).previewToken},get size(){return $.get(imageSize)},
    get view(){return $.get(view)},
    get positionLabel(){return $.get(positionLabel)},
    complete(size){ if(size) $.set(imageSize,size); $.set(highReady,true); },
    fail(){ $.set(requestedVariant,null); $.set(highReady,false); $.set(highError,'failed'); },
  };
}`);
const image={kind:'sample',format:'jpeg',width:1600,height:900,sizeBytes:1000,downloadAvailable:true};
const post=id=>({site:'yandere',postId:id,previewToken:`token-${id}`,imageVariants:[image],tags:[],tagTypes:{}});
function fixture(connection='api', initial={}, invokeOverride) {
  const source=runtime.state({posts:[post(1),post(2)],initialIndex:0,connection,...initial});
  const props={get posts(){return runtime.get(source).posts},get pageWindow(){return runtime.get(source).pageWindow},get positionText(){return runtime.get(source).positionText},get initialIndex(){return runtime.get(source).initialIndex},get connection(){return runtime.get(source).connection},get onprefetchpage(){return runtime.get(source).onprefetchpage}};
  const calls=[];
  let mounted;
  const scope={...viewer,untrack:runtime.untrack,onMount:callback=>{mounted=callback},supportsDesktopAction:()=>true,text,
    invoke:async(command,args)=>{calls.push({command,args});return invokeOverride ? invokeOverride(command,args) : command==='is_local_favorite'?false:null;}};
  let api;
  const destroy=runtime.effect_root(()=>{api=initialize(runtime,props,scope);});
  runtime.flush();
  return {api,calls,destroy,update(change){runtime.set(source,{...runtime.get(source),...change});runtime.flush();},
    mount(panel, stage = new EventTarget()){
      scope.ResizeObserver=class {observe(){} disconnect(){}};
      api.bindElements(panel, stage);
      return mounted();
    }};
}

test('图库详情保留标题栏；从模态收藏或历史重开详情时使用浏览器顶层',()=>{
  for (const nested of [false,true]) {
    const h=fixture(), calls=[];
    const panel={
      parentElement:{closest:selector=>selector==='dialog:modal' && nested ? {} : null},
      show:()=>calls.push('show'),showModal:()=>calls.push('showModal'),
      querySelector:selector=>selector==='[data-action="close-viewer"]' ? {focus:()=>calls.push('focus')} : null,
    };
    try {
      const unmount=h.mount(panel);
      try { assert.deepEqual(calls,[nested ? 'showModal':'show','focus']); }
      finally { unmount(); }
    } finally { h.destroy(); }
  }
});

test('页内计数在相邻页加载与移出窗口时保持稳定，跨页后按实际图片数显示',()=>{
  const previous={page:11,posts:[post(1)]};
  const current={page:12,posts:[post(2),post(3)]};
  const empty={page:13,posts:[]};
  const following={page:14,posts:[post(4)]};
  const pages=[previous,current];
  const h=fixture('api',{posts:pages.flatMap(page=>page.posts),pageWindow:pages,initialIndex:2});
  function updatePages(pageWindow) {
    h.update({posts:pageWindow.flatMap(page=>page.posts),pageWindow});
  }
  try {
    assert.equal(h.api.positionLabel,'第 12 页 · 2 / 2');
    updatePages([previous,current,empty,following]);
    assert.equal(h.api.positionLabel,'第 12 页 · 2 / 2');
    updatePages([current,empty,following]);
    assert.equal(h.api.token,'token-3');
    assert.equal(h.api.positionLabel,'第 12 页 · 2 / 2');
    h.api.showIndex(2);runtime.flush();
    assert.equal(h.api.positionLabel,'第 14 页 · 1 / 1');
    updatePages([previous,current,empty,following]);
    assert.equal(h.api.positionLabel,'第 14 页 · 1 / 1');
  } finally {h.destroy();}
});

test('慢历史保存期间持续切图且最多四个在途，迟到失败不污染当前图，可明确重试',async()=>{
  const held=[];
  const h=fixture('api',{posts:[1,2,3,4,5].map(post)},command=>{
    if(command!=='record_view')return false;
    const pending=Promise.withResolvers();held.push(pending);return pending.promise;
  });
  try {
    const writes=[];
    for(let i=0;i<4;i++) {
      writes.push(h.api.recordView(`token-${i+1}`));
      h.api.move(1);runtime.flush();
      assert.equal(h.api.token,`token-${i+2}`);
    }
    await h.api.recordView('token-5');
    assert.equal(held.length,4);assert.equal(h.api.historyWrites,4);
    assert.equal(h.api.viewError,text.viewRecordFailed);
    held[0].reject({message:'old failure'});
    for(const item of held.slice(1))item.resolve();
    await Promise.all(writes);runtime.flush();
    assert.equal(h.api.token,'token-5');assert.equal(h.api.viewError,text.viewRecordFailed);
    assert.equal(h.api.previousViewError,`yandere #1 · ${text.viewRecordFailed}`);
    assert.equal(h.api.historyWrites,0);
    const retry=h.api.recordView('token-5');held[4].resolve();await retry;
    assert.equal(h.api.viewError,'');assert.equal(h.api.historyWrites,0);
  } finally {h.destroy();}
});

test('首次打开即选择高清，左右切图沿用同一默认画质和状态重置',()=>{
  const h=fixture();
  try {
    assert.equal(h.api.variant,'sample');assert.equal(h.api.token,'token-1');
    assert.equal(h.api.positionLabel,'1 / 2');
    h.api.complete();h.api.showIndex(1);runtime.flush();
    assert.equal(h.api.variant,'sample');assert.equal(h.api.token,'token-2');assert.equal(h.api.ready,false);
    h.api.showIndex(0);runtime.flush();assert.equal(h.api.variant,'sample');
  } finally {h.destroy();}
});

test('同图补页和元数据刷新保留手选原图与完成状态，不重置成自动高清',()=>{
  const h=fixture();
  try {
    h.api.requestImage('original');h.api.complete();
    h.api.requestImage('original');
    assert.equal(h.api.ready,true);
    h.update({posts:[post(1),post(2),post(3)]});
    assert.equal(h.api.variant,'original');assert.equal(h.api.ready,true);
    h.update({posts:[post(0),post(1),post(2),post(3)]});
    assert.equal(h.api.token,'token-1');assert.equal(h.api.variant,'original');assert.equal(h.api.ready,true);
  } finally {h.destroy();}
});

test('高清失败后同图更新不自动重试，手动重试与离线限制保留',()=>{
  const h=fixture();
  try {
    h.api.fail();h.update({posts:[post(1),post(2),post(3)]});
    assert.equal(h.api.variant,null);
    h.api.requestImage('sample');assert.equal(h.api.variant,'sample');
    h.update({connection:'offline'});assert.equal(h.api.variant,null);
  } finally {h.destroy();}
  const offline=fixture('offline');
  try {assert.equal(offline.api.variant,null);} finally {offline.destroy();}
});

test('高清完成后的迟到缩略图不覆盖尺寸，旧图回调不污染新图',()=>{
  const h=fixture();
  try {
    h.api.complete({width:1600,height:900});
    h.api.previewReady({width:320,height:180},'token-1',0);
    assert.deepEqual(h.api.size,{width:1600,height:900});
    h.api.showIndex(1);runtime.flush();
    h.api.previewReady({width:320,height:180},'token-1',0);
    assert.deepEqual(h.api.size,{width:0,height:0});assert.equal(h.api.token,'token-2');
  } finally {h.destroy();}
});

test('当前高清完成后才预取，最多前三张且重用已预取项，忙时暂停到切图', () => {
  const pages = [];
  const h = fixture('api', {posts: [1, 2, 3, 4, 5].map(post), onprefetchpage: item => pages.push(item.postId)});
  try {
    assert.equal(h.api.prefetch, null);
    assert.deepEqual(pages, []);
    h.api.complete();
    runtime.flush();
    assert.deepEqual(pages, [1]);
    assert.equal(h.api.prefetch.token, 'token-2');
    h.api.finishPrefetch('token-2');
    assert.equal(h.api.prefetch.token, 'token-3');
    h.api.finishPrefetch('token-3', true);
    assert.equal(h.api.prefetch, null);
    h.api.showIndex(1);
    runtime.flush();
    assert.equal(h.api.prefetch, null);
    h.api.complete();
    h.api.finishPrefetch('token-3');
    h.api.finishPrefetch('token-4');
    h.api.finishPrefetch('token-5');
    assert.equal(h.api.prefetch, null);
  } finally { h.destroy(); }
});

test('positionText 优先覆盖详情计数；切换清晰度保留缩放，切图重置缩放，双击切换 100%/200%', () => {
  const h = fixture('api', { positionText: '3 / 24' });
  const stage = Object.assign(new EventTarget(), {
    clientWidth: 1000,
    clientHeight: 800,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 800 }),
    hasPointerCapture: () => false,
    releasePointerCapture: () => {},
  });
  const panel = {
    parentElement: { closest: () => null },
    show: () => {},
    showModal: () => {},
    querySelector: () => ({ focus: () => {} }),
  };
  try {
    assert.equal(h.api.positionLabel, '3 / 24');
    h.update({ positionText: undefined });
    assert.equal(h.api.positionLabel, '1 / 2');

    const unmount = h.mount(panel, stage);
    try {
      h.api.setViewport({ width: 1000, height: 800 });
      h.api.complete({ width: 1600, height: 900 });
      runtime.flush();
      assert.equal(h.api.view.zoom, 1);

      // 非左键双击不触发缩放；左键双击放大至 200%，切换原图后应保持缩放比例不回弹。
      stage.dispatchEvent(Object.assign(new Event('dblclick'), { button: 2, clientX: 500, clientY: 400 }));
      runtime.flush();
      assert.equal(h.api.view.zoom, 1);

      stage.dispatchEvent(Object.assign(new Event('dblclick'), { button: 0, clientX: 500, clientY: 400 }));
      runtime.flush();
      assert.equal(h.api.view.zoom, 2);

      h.api.requestImage('original');
      h.api.preserveZoom({ width: 3200, height: 1800 });
      runtime.flush();
      assert.equal(h.api.view.zoom, 2);

      // 再次左键双击还原适应窗口。
      stage.dispatchEvent(Object.assign(new Event('dblclick'), { button: 0, clientX: 500, clientY: 400 }));
      runtime.flush();
      assert.equal(h.api.view.zoom, 1);

      // 放大状态下切换到另一张图，应重置为 100%。
      h.api.zoom(2);
      runtime.flush();
      assert.equal(h.api.view.zoom, 2);
      h.api.showIndex(1);
      runtime.flush();
      assert.equal(h.api.view.zoom, 1);
    } finally {
      unmount();
    }
  } finally { h.destroy(); }
});
