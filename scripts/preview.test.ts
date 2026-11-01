import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate } from 'node:timers/promises';
import { getEventListeners } from 'node:events';
import { ImageLoadingDiagnostic } from '../src/lib/image-loading-diagnostics.ts';
import { createPreviewLoader, loadPreviewImage, previewFailure, previewReadFailure, PreviewLoadError, PreviewPriorityDispatch } from '../src/lib/preview.ts';
import { PreviewQueue } from '../src/lib/preview-queue.ts';
import { ipcCallbackCount, installPreviewDiagnostics, DecodedGridObservation, DetachedGridObservation, measurementResourceUri } from '../src/lib/performance-diagnostics.ts';

test('测量桥卸载不删除后挂载拥有的入口，清理后不保留App闭包', () => {
  const prior = Object.getOwnPropertyDescriptor(globalThis, 'window');
  const surface = {};
  Object.defineProperty(globalThis, 'window', {value:surface, configurable:true});
  const old = async () => ({posts:300,pagesRead:13,connection:'api' as const,postIds:[]});
  const current = async () => ({posts:300,pagesRead:13,connection:'api' as const,postIds:[]});
  try {
    const first=installPreviewDiagnostics(old,()=>[]), second=installPreviewDiagnostics(current,()=>[]);
    assert.deepEqual(Object.keys(surface),[]);
    first();
    assert.equal(Reflect.get(surface,'__ANIMEWALLPAPER_PREPARE_LIVE_GRID__'),current);
    assert.equal(typeof Reflect.get(surface,'__ANIMEWALLPAPER_PREVIEW_QUEUE__'),'function');
    assert.equal(typeof Reflect.get(surface,'__ANIMEWALLPAPER_LOAD_IMAGE__'),'function');
    assert.equal(typeof Reflect.get(surface,'__ANIMEWALLPAPER_IMAGE_COHORT__'),'function');
    second();
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_PREPARE_LIVE_GRID__'),false);
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_PREVIEW_QUEUE__'),false);
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_DECODED_GRID__'),false);
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_SET_PREVIEW_MODE__'),false);
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_DOM_COHORT__'),false);
    assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_IMAGE_COHORT__'),false);
    for (const key of ['__ANIMEWALLPAPER_LOAD_IMAGE__','__ANIMEWALLPAPER_IMAGE_READY_STATS__','__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__']) assert.equal(Reflect.has(surface,key),false);
  } finally {
    if (prior) Object.defineProperty(globalThis,'window',prior);
    else Reflect.deleteProperty(globalThis,'window');
  }
});

class DiagnosticImage extends EventTarget {
  src = '';
  complete = false;
  naturalWidth = 0;
  naturalHeight = 0;
  dataset: Record<string, string | undefined> = {};
  decodeCalls = 0;
  resolveDecode: () => void = () => {};
  decode(): Promise<void> { ++this.decodeCalls; return new Promise(resolve => { this.resolveDecode = resolve; }); }
}

class PreviewImage extends DiagnosticImage {
  removeAttribute(name: string) { assert.equal(name, 'src'); this.src = ''; }
}

test('预览在加载、失败、取消和超时后均清理监听，热缓存直接完成', async () => {
  for (const mode of ['load', 'error', 'abort', 'timeout', 'cached', 'invalid', 'already-aborted']) {
    const image = new PreviewImage(), controller = new AbortController();
    if (mode === 'cached') { image.complete = true; image.naturalWidth = 32; image.naturalHeight = 24; }
    if (mode === 'already-aborted') controller.abort();
    const task = loadPreviewImage(image, 'fixture', controller.signal, 5);
    if (mode === 'load') { image.complete = true; image.naturalWidth = 32; image.naturalHeight = 24; image.dispatchEvent(new Event('load')); }
    if (mode === 'invalid') image.dispatchEvent(new Event('load'));
    if (mode === 'error') image.dispatchEvent(new Event('error'));
    if (mode === 'abort') controller.abort();
    if (mode === 'load' || mode === 'cached') await task;
    else await assert.rejects(task, PreviewLoadError);
    for (const event of ['load', 'error']) assert.equal(getEventListeners(image, event).length, 0);
    assert.equal(getEventListeners(controller.signal, 'abort').length, 0);
    assert.equal(image.decodeCalls, 0);
    if (['abort', 'timeout', 'already-aborted'].includes(mode)) assert.equal(image.src, '');
  }
});

test('缩放取消四个未完成预览后新窗口及刷新任务继续执行', async () => {
  const h = queueHarness();
  const images: PreviewImage[] = [];
  const jobs = Array.from({ length: 4 }, () => h.queue.enqueue('visible', signal => {
    const image = new PreviewImage(); images.push(image);
    return loadPreviewImage(image, 'pending-fixture', signal);
  }, () => assert.fail('取消结果不能发布'), () => assert.fail('取消不能显示失败')));
  await setImmediate();
  assert.equal(images.length, 4);
  jobs.forEach(job => job.cancel());
  const next = h.add('resized');
  await setImmediate();
  assert.deepEqual(h.started, ['resized']);
  assert.equal(h.queue.snapshot().cancelledRunning, 0);
  next.result.resolve(); await setImmediate(); h.frame();
  assert.deepEqual(h.published, ['resized']);
  const refreshed = h.add('refreshed'); await setImmediate();
  refreshed.result.resolve(); await setImmediate(); h.frame();
  assert.deepEqual(h.published, ['resized', 'refreshed']);
  assert.equal(h.queue.snapshot().tasks, 0);
});
test('图片就绪对照的decode取消仍等实际完成，活动中不能切换模式', async () => {
  const diagnostic = new ImageLoadingDiagnostic(), image = new DiagnosticImage(), cancel = new AbortController();
  const running = diagnostic.run(image,'controlled-resource',cancel.signal);
  cancel.abort();
  assert.equal(diagnostic.snapshot().active,1);
  assert.throws(()=>diagnostic.configure('load'),/活动加载/);
  image.resolveDecode(); await running;
  assert.equal(image.decodeCalls,1);
  assert.deepEqual(diagnostic.snapshot(),{mode:'decode',decodeCalls:1,loadCalls:0,completed:0,failed:0,cancelled:1,active:0});
});
test('load对照只以有效尺寸的load事件就绪，不调用decode并清除监听', async () => {
  const diagnostic = new ImageLoadingDiagnostic(), image = new DiagnosticImage(), cancel = new AbortController();
  diagnostic.configure('load');
  const running = diagnostic.run(image,'controlled-resource',cancel.signal);
  assert.equal(image.src,'controlled-resource');assert.equal(diagnostic.snapshot().active,1);
  image.complete = true; image.naturalWidth = 32; image.naturalHeight = 24;
  image.dispatchEvent(new Event('load')); await running;
  assert.equal(image.decodeCalls,0);assert.equal(diagnostic.snapshot().completed,1);
  for (const event of ['load','error']) assert.equal(getEventListeners(image,event).length,0);
  assert.equal(getEventListeners(cancel.signal,'abort').length,0);
});
test('load失败／取消／无效尺寸均结束并移除监听，迟到事件不能记为成功', async () => {
  for (const failure of ['error','cancel','invalid']) {
    const diagnostic = new ImageLoadingDiagnostic(), image = new DiagnosticImage(), cancel = new AbortController();
    diagnostic.configure('load');
    const running = diagnostic.run(image,'controlled-resource',cancel.signal);
    if (failure === 'cancel') cancel.abort(); else image.dispatchEvent(new Event(failure === 'error' ? 'error' : 'load'));
    await assert.rejects(running);
    image.complete = true;image.naturalWidth = 32;image.naturalHeight = 24;
    image.dispatchEvent(new Event('load'));
    assert.equal(diagnostic.snapshot().active,0);assert.equal(diagnostic.snapshot().completed,0);
    assert.equal(diagnostic.snapshot().cancelled,failure === 'cancel' ? 1 : 0);
    for (const event of ['load','error']) assert.equal(getEventListeners(image,event).length,0);
    assert.equal(getEventListeners(cancel.signal,'abort').length,0);
  }
});

test('卸载DOM观察去重、有界，区分回收和重新接入；缺WeakRef时保持未知', () => {
  const retained: {value: {isConnected:boolean} | undefined}[]=[];
  const observation=new DetachedGridObservation(node => {
    const ref: {value: typeof node | undefined}={value:node};retained.push(ref);
    return {deref:()=>ref.value};
  });
  const first={isConnected:false};observation.observe(first);observation.observe(first);
  observation.observe({isConnected:true});
  for(let index=0;index<300;index++) observation.observe({isConnected:false});
  assert.equal(retained.length,256);
  assert.deepEqual(observation.snapshot(),{supported:true,observed:256,alive:256,connected:0});
  first.isConnected=true;
  retained[1].value=undefined;
  assert.deepEqual(observation.snapshot(),{supported:true,observed:256,alive:255,connected:1});
  observation.clear();assert.equal(observation.snapshot().observed,0);
  const unsupported=new DetachedGridObservation(null);
  unsupported.observe(first);
  assert.deepEqual(unsupported.snapshot(),{supported:false,observed:0,alive:null,connected:null});
});

test('关闭预览的测量入口校验固定模式并在卸载时释放', async () => {
  const prior=Object.getOwnPropertyDescriptor(globalThis,'window'), surface={};
  Object.defineProperty(globalThis,'window',{value:surface,configurable:true});
  const requested: string[]=[];
  try {
    const cleanup=installPreviewDiagnostics(async()=>({posts:300,pagesRead:13,connection:'api',postIds:[]}),()=>[],
      async mode=>{requested.push(mode);return mode;});
    const configure=Reflect.get(surface,'__ANIMEWALLPAPER_SET_PREVIEW_MODE__');
    await assert.rejects(configure('unrecognized'),/模式无效/);
    assert.equal(await configure('placeholder'),'placeholder');
    assert.equal(await configure('normal'),'normal');
    assert.equal(await configure('lease-only'),'lease-only');
    assert.deepEqual(requested,['placeholder','normal','lease-only']);
    cleanup();assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_SET_PREVIEW_MODE__'),false);
  } finally {
    if(prior) Object.defineProperty(globalThis,'window',prior);else Reflect.deleteProperty(globalThis,'window');
  }
});

test('稳定资源地址只折叠同一离线资源的租约序号，保留代次并撤销桥', () => {
  assert.equal(measurementResourceUri('post-1-yandere-9~1','unique'),'post-1-yandere-9~1');
  assert.equal(measurementResourceUri('post-1-yandere-9~1','stable-offline'),
    measurementResourceUri('post-1-yandere-9~2','stable-offline'));
  assert.notEqual(measurementResourceUri('post-1-yandere-9~1','stable-offline'),
    measurementResourceUri('post-2-yandere-9~1','stable-offline'));
  for(const value of ['post/1~1','post-1~0','post-1~1?url=remote','post-1','x'.repeat(257)+'~1'])
    assert.throws(()=>measurementResourceUri(value,'stable-offline'),/租约无效/);
  const prior=Object.getOwnPropertyDescriptor(globalThis,'window'),surface={};
  Object.defineProperty(globalThis,'window',{value:surface,configurable:true});
  try {
    const cleanup=installPreviewDiagnostics();
    const configure=Reflect.get(surface,'__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__');
    const uri=Reflect.get(surface,'__ANIMEWALLPAPER_RESOURCE_URI__');
    assert.equal(uri('post-1~1'),'post-1~1');
    assert.equal(configure('stable-offline'),'stable-offline');
    assert.equal(uri('post-1~1'),'diagnostic-stable-post-1');
    assert.throws(()=>configure('remote'),/模式无效/);
    cleanup();assert.equal(Reflect.has(surface,'__ANIMEWALLPAPER_RESOURCE_URI__'),false);
  } finally {if(prior)Object.defineProperty(globalThis,'window',prior);else Reflect.deleteProperty(globalThis,'window');}
});

test('解码观察仅接受当前数据集和代次，取消/错误尺寸/迟到身份不填补覆盖', () => {
  const observer=new DecodedGridObservation();
  const posts=Array.from({length:300},(_,index)=>({site:'yandere' as const,postId:index+1,previewToken:`first-${index}`}));
  observer.begin(posts);
  observer.observe(posts[0],{width:320,height:180},posts[0].previewToken);
  observer.observe(posts[0],{width:320,height:180},'old');
  observer.observe({site:'yandere',postId:301},{width:320,height:180},'first-0');
  observer.observe(posts[1],{width:0,height:180},posts[1].previewToken);
  observer.observe(posts[1],{width:1.5,height:180},posts[1].previewToken);
  assert.deepEqual(observer.snapshot(),[1]);
  const copy=observer.snapshot();copy.push(2);assert.deepEqual(observer.snapshot(),[1]);
  observer.begin(posts.map(post=>({...post,previewToken:`new-${post.postId}`})));
  observer.observe(posts[0],{width:320,height:180},posts[0].previewToken);
  assert.deepEqual(observer.snapshot(),[]);
  observer.failed(posts[0],'network',posts[0].previewToken);
  assert.deepEqual(observer.snapshot(),[]); // 上个代次的失败不能影响当前数据集。
  observer.failed(posts[0],'response','new-1');
  assert.throws(()=>observer.snapshot(),/preview-response/);
  observer.clear();assert.deepEqual(observer.snapshot(),[]);
  assert.throws(()=>observer.begin(posts.slice(1)),/身份无效/);
});

test('IPC诊断只取锁定框架调试Map数量，缺支持保持未知且不调用回调', () => {
  const callbacks = new Map([[123, () => assert.fail('不能读取或调用回调')]]);
  assert.equal(ipcCallbackCount({callbacks}),1);
  for (const value of [null,undefined,'private-body',{}, {callbacks:[]},{callbacks:{size:0}}])
    assert.equal(ipcCallbackCount(value),null);
  callbacks.clear();
  assert.equal(ipcCallbackCount({callbacks}),0);
});

test('优先级在申请返回前改变时按实际申请目标记账，再补一次当前目标', () => {
  const dispatch = new PreviewPriorityDispatch();
  assert.equal(dispatch.next('visible'),null);
  // 原申请是prefetch；当前已经变为visible，不能按当前值假定远端已更新。
  dispatch.acquired('prefetch');
  assert.equal(dispatch.next('visible'),1);
  assert.equal(dispatch.next('visible'),null);
  assert.equal(dispatch.next('prefetch'),2);
  assert.equal(dispatch.next('visible'),3);
  assert.equal(dispatch.next('visible'),null);
});

test('同目标不重复发送，不同挂载的优先级版本隔离且不能重绑', () => {
  const old = new PreviewPriorityDispatch(), current = new PreviewPriorityDispatch();
  old.acquired('visible'); current.acquired('prefetch');
  assert.equal(old.next('visible'),null);
  assert.equal(old.next('prefetch'),1);
  assert.equal(current.next('visible'),1);
  assert.throws(() => current.acquired('visible'),/已绑定/);
  assert.equal(current.next('prefetch'),2);
});

function harness() {
  const request = Promise.withResolvers<string>();
  const released: string[] = [];
  const shown: string[] = [];
  let errors = 0;
  const controller = new AbortController();
  const loader = createPreviewLoader(
    () => request.promise,
    (value) => released.push(value),
    async (value) => { shown.push(value); },
  );
  void loader.run(controller.signal).catch(() => { if (!controller.signal.aborted) errors++; });
  const dispose = () => { controller.abort(); loader.dispose(); };
  return { request, released, shown, dispose, errors: () => errors };
}

test('预览失败只暴露固定分类，未知错误与正文不进入文案或诊断', () => {
  for (const cause of [null,undefined,'https://example.com/secret',new Error('sensitive-body'),
    {code:'sensitive-code',message:'sensitive-body'},{message:'network'}]) assert.equal(previewFailure(cause),'unknown');
  assert.equal(previewFailure({code:'network',message:'sensitive-body'}),'network');
  assert.equal(previewFailure({code:'preview_failed'}),'response');
  assert.equal(previewFailure({code:'busy'}),'busy');
  assert.equal(previewFailure({code:'cancelled'}),'resource_denied');
  assert.equal(previewFailure(new PreviewLoadError('display')),'display');
  assert.equal(previewReadFailure(null),'display');
  assert.equal(previewReadFailure('network'),'network');
  assert.equal(previewReadFailure({code:'network'}),'unknown');
  assert.equal(previewReadFailure('https://example.com/secret'),'unknown');
});

test('队列失败保留原因给当前卡片，取消后的失败不发布', async () => {
  const queue=new PreviewQueue();
  const active=Promise.withResolvers<void>(),cancelled=Promise.withResolvers<void>();
  const failures:unknown[]=[];
  queue.enqueue('visible',() => active.promise,() => assert.fail('不应显示成功'),cause => failures.push(cause));
  const job=queue.enqueue('visible',() => cancelled.promise,() => assert.fail('不应显示取消结果'),cause => failures.push(cause));
  await setImmediate();
  job.cancel();
  const cause={code:'network'};
  active.reject(cause);cancelled.reject({code:'cancelled'});
  await setImmediate();
  assert.deepEqual(failures,[cause]);
});

test('挂载完成后卸载只释放一次自己的租约', async () => {
  const h = harness();
  h.request.resolve('resource~1');
  await setImmediate();
  assert.deepEqual(h.shown, ['resource~1']);
  h.dispose();
  h.dispose();
  assert.deepEqual(h.released, ['resource~1']);
});

function queueHarness() {
  let nextFrame = 1;
  const frames = new Map<number, () => void>();
  const queue = new PreviewQueue((callback) => {
    const id = nextFrame++;
    frames.set(id, callback);
    return id;
  }, (id) => { frames.delete(id); });
  const started: string[] = [];
  const published: string[] = [];
  const failed: string[] = [];
  function add(id: string, priority: 'visible' | 'prefetch' = 'visible') {
    const result = Promise.withResolvers<void>();
    const job = queue.enqueue(priority, async () => { started.push(id); await result.promise; },
      () => published.push(id), () => failed.push(id));
    return { result, job };
  }
  function frame() {
    const first = frames.entries().next().value;
    assert.ok(first);
    frames.delete(first[0]);
    first[1]();
  }
  return { queue, frames, started, published, failed, add, frame };
}

test('加载／解码最多四个活动任务，可见项优先于更早预取', async () => {
  const h = queueHarness();
  const active = Array.from({ length: 4 }, (_, i) => h.add(`active-${i}`));
  const background = h.add('background', 'prefetch');
  const visible = h.add('visible');
  await setImmediate();
  assert.equal(h.started.length, 4);
  active[0].result.resolve();
  await setImmediate();
  assert.equal(h.started[4], 'visible');
  assert.ok(!h.started.includes('background'));
  active.forEach((task) => task.job.cancel());
  background.job.cancel(); visible.job.cancel();
  active.forEach((task) => task.result.resolve()); visible.result.resolve();
  await setImmediate();
});

test('只有一个新预取任务能进入，升为可见后可继续预取', async () => {
  const h = queueHarness();
  const first = h.add('first', 'prefetch');
  const second = h.add('second', 'prefetch');
  await setImmediate();
  assert.deepEqual(h.started, ['first']);
  first.job.setPriority('visible');
  await setImmediate();
  assert.deepEqual(h.started, ['first', 'second']);
  first.job.cancel(); second.job.cancel();
  first.result.resolve(); second.result.resolve();
  await setImmediate();
});

test('排队取消不会申请资源，滚动提升的等待项按新优先级进入', async () => {
  const h = queueHarness();
  const active = Array.from({ length: 4 }, (_, i) => h.add(`active-${i}`));
  const cancelled = h.add('cancelled');
  const promoted = h.add('promoted', 'prefetch');
  const later = h.add('later');
  cancelled.job.cancel();
  promoted.job.setPriority('visible');
  await setImmediate();
  active[0].result.resolve();
  await setImmediate();
  assert.equal(h.started[4], 'promoted');
  assert.ok(!h.started.includes('cancelled'));
  assert.ok(!h.started.includes('later'));
  active.forEach((task) => task.job.cancel()); promoted.job.cancel(); later.job.cancel();
  active.forEach((task) => task.result.resolve()); promoted.result.resolve();
  await setImmediate();
  assert.deepEqual(h.failed, []);
});

test('解码完成后每帧最多显示两张，可见结果先显示', async () => {
  const h = queueHarness();
  const tasks = [h.add('background', 'prefetch'), h.add('a'), h.add('b'), h.add('c')];
  await setImmediate();
  tasks.forEach((task) => task.result.resolve());
  await setImmediate();
  assert.deepEqual(h.published, []);
  assert.equal(h.frames.size, 1);
  h.frame();
  assert.deepEqual(h.published, ['a', 'b']);
  h.frame();
  assert.deepEqual(h.published, ['a', 'b', 'c', 'background']);
  assert.equal(h.frames.size, 0);
});

test('取消活动解码不会提前归还额度或发布迟到结果', async () => {
  const h = queueHarness();
  const active = Array.from({ length: 4 }, (_, i) => h.add(`active-${i}`));
  const waiting = h.add('waiting');
  await setImmediate();
  active[0].job.cancel();
  assert.deepEqual(h.queue.snapshot(), {tasks:5,waiting:1,running:4,ready:0,cancelledRunning:1,frameScheduled:false});
  await setImmediate();
  assert.equal(h.started.length, 4);
  active[0].result.resolve();
  await setImmediate();
  assert.equal(h.started[4], 'waiting');
  assert.equal(h.frames.size, 0);
  active.forEach((task) => task.job.cancel()); waiting.job.cancel();
  active.forEach((task) => task.result.resolve()); waiting.result.resolve();
  await setImmediate();
  assert.deepEqual(h.published, []);
  assert.deepEqual(h.queue.snapshot(), {tasks:0,waiting:0,running:0,ready:0,cancelledRunning:0,frameScheduled:false});
});

test('取消已解码结果会撤销待处理 frame，失败任务不阻塞队列', async () => {
  const h = queueHarness();
  const done = h.add('done');
  const failed = h.add('failed');
  await setImmediate();
  done.result.resolve(); failed.result.reject(new Error('decode'));
  await setImmediate();
  assert.deepEqual(h.failed, ['failed']);
  assert.deepEqual(h.queue.snapshot(), {tasks:1,waiting:0,running:0,ready:1,cancelledRunning:0,frameScheduled:true});
  assert.equal(h.frames.size, 1);
  done.job.cancel();
  assert.equal(h.frames.size, 0);
  assert.deepEqual(h.published, []);
  assert.equal(h.queue.snapshot().tasks,0);
});

test('有界任务总数包含解码完成但尚未显示的结果，取消后可恢复', async () => {
  const h = queueHarness();
  const tasks = Array.from({ length: 256 }, (_, i) => h.add(`${i}`));
  assert.throws(() => h.add('overflow'), /队列已满/);
  tasks[0].job.cancel();
  assert.throws(() => h.add('still-running'), /队列已满/);
  await setImmediate();
  tasks[0].result.resolve();
  await setImmediate();
  const recovered = h.add('recovered');
  tasks.forEach((task) => task.job.cancel()); recovered.job.cancel();
  tasks.forEach((task) => task.result.resolve()); recovered.result.resolve();
  await setImmediate();
  assert.equal(h.frames.size, 0);
});

test('IPC 返回前卸载仍释放迟到租约且不显示图片', async () => {
  const h = harness();
  h.dispose();
  h.request.resolve('resource~1');
  await setImmediate();
  assert.deepEqual(h.released, ['resource~1']);
  assert.deepEqual(h.shown, []);
  assert.equal(h.errors(), 0);
});

test('快速重新挂载后旧 IPC 迟到不会释放新租约', async () => {
  const old = harness();
  old.dispose();
  const current = harness();
  current.request.resolve('resource~2');
  old.request.resolve('resource~1');
  await setImmediate();
  assert.deepEqual(old.released, ['resource~1']);
  assert.deepEqual(current.released, []);
  assert.deepEqual(current.shown, ['resource~2']);
  current.dispose();
  assert.deepEqual(current.released, ['resource~2']);
});

test('申请失败只更新仍挂载的卡片，不释放不存在的租约', async () => {
  const active = harness();
  const disposed = harness();
  disposed.dispose();
  active.request.reject(new Error('busy'));
  disposed.request.reject(new Error('cancelled'));
  await setImmediate();
  assert.equal(active.errors(), 1);
  assert.equal(disposed.errors(), 0);
  assert.deepEqual(active.released, []);
  assert.deepEqual(disposed.released, []);
});

test('活动解码取消立即释放租约，但任务仍等待解码结束；解码失败也会释放', async () => {
  const released: string[] = [];
  const decode = Promise.withResolvers<void>();
  const controller = new AbortController();
  const loader = createPreviewLoader(async () => 'active', (value) => released.push(value), () => decode.promise);
  let settled = false;
  const task = loader.run(controller.signal).then(() => { settled = true; });
  await setImmediate();
  controller.abort();
  assert.deepEqual(released, ['active']);
  assert.equal(settled, false);
  decode.resolve();
  await task;
  loader.dispose();
  assert.deepEqual(released, ['active']);
  const failed = createPreviewLoader(async () => 'failed', (value) => released.push(value), async () => { throw new Error('decode'); });
  await assert.rejects(failed.run(new AbortController().signal), /decode/);
  assert.deepEqual(released, ['active', 'failed']);
});
