import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate } from 'node:timers/promises';
import { createPreviewLoader } from '../src/lib/preview.ts';
import { PreviewQueue } from '../src/lib/preview-queue.ts';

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
});

test('取消已解码结果会撤销待处理 frame，失败任务不阻塞队列', async () => {
  const h = queueHarness();
  const done = h.add('done');
  const failed = h.add('failed');
  await setImmediate();
  done.result.resolve(); failed.result.reject(new Error('decode'));
  await setImmediate();
  assert.deepEqual(h.failed, ['failed']);
  assert.equal(h.frames.size, 1);
  done.job.cancel();
  assert.equal(h.frames.size, 0);
  assert.deepEqual(h.published, []);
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
