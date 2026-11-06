import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { compile } from 'svelte/compiler';
import * as runtime from 'svelte/internal/client';
import * as viewer from '../src/lib/viewer.ts';

// 编译实际组件脚本，保留Svelte信号与effect时序；此处不模拟原生图片协议或GUI。
const compiled=compile(readFileSync(new URL('../src/lib/ImageViewer.svelte',import.meta.url),'utf8'),{
  filename:'ImageViewer.svelte',generate:'client',
}).js.code;
const start=compiled.indexOf('\n\t$.push($$props, true);');
const end=compiled.indexOf('\n\tvar fragment =',start);
assert.ok(start>=0 && end>start);
const initialize=new Function('$','$$props','scope',`with(scope) {${compiled.slice(start,end)}
  $.pop();
  return {showIndex,requestImage,previewReady,requestClose,
    get variant(){return $.get(requestedVariant)},get ready(){return $.get(highReady)},
    get token(){return $.get(post).previewToken},get size(){return $.get(imageSize)},
    complete(size){ if(size) $.set(imageSize,size); $.set(highReady,true); },
    fail(){ $.set(requestedVariant,null); $.set(highReady,false); $.set(highError,'failed'); },
  };
}`);
const image={kind:'sample',format:'jpeg',width:1600,height:900,sizeBytes:1000,downloadAvailable:true};
const post=id=>({site:'yandere',postId:id,previewToken:`token-${id}`,imageVariants:[image],tags:[],tagTypes:{}});
function fixture(connection='api') {
  const source=runtime.state({posts:[post(1),post(2)],initialIndex:0,connection});
  const props={get posts(){return runtime.get(source).posts},get initialIndex(){return runtime.get(source).initialIndex},get connection(){return runtime.get(source).connection}};
  const calls=[];
  const scope={...viewer,untrack:runtime.untrack,onMount:()=>{},supportsDesktopAction:()=>true,text:{},
    invoke:async(command,args)=>{calls.push({command,args});return command==='is_local_favorite'?false:null;}};
  let api;
  const destroy=runtime.effect_root(()=>{api=initialize(runtime,props,scope);});
  runtime.flush();
  return {api,calls,destroy,update(change){runtime.set(source,{...runtime.get(source),...change});runtime.flush();}};
}

test('首次打开即选择高清，左右切图沿用同一默认画质和状态重置',()=>{
  const h=fixture();
  try {
    assert.equal(h.api.variant,'sample');assert.equal(h.api.token,'token-1');
    h.api.complete();h.api.showIndex(1);runtime.flush();
    assert.equal(h.api.variant,'sample');assert.equal(h.api.token,'token-2');assert.equal(h.api.ready,false);
    h.api.showIndex(0);runtime.flush();assert.equal(h.api.variant,'sample');
  } finally {h.destroy();}
});

test('同图补页和元数据刷新保留手选原图与完成状态，不重置成自动高清',()=>{
  const h=fixture();
  try {
    h.api.requestImage('original');h.api.complete();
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
