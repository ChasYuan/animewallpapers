import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readAccountContinuously, waitAccountBatch } from '../src/lib/account-continuation.ts';
import type { AccountReadStatus } from '../src/lib/contracts.ts';

const status = (seen = 48, nextPage = 3, complete = false): AccountReadStatus => ({
  limits: { mirrorItems: 24000, scanPages: 1000 },
  identity: { site: 'yandere', remoteUserId: 7, username: 'synthetic', applicationLogin: true },
  sessionGeneration: 1, pending: false, canContinue: !complete,
  progress: { scanId: 77, coverage: 'filtered', state: complete ? 'complete' : 'limited', nextPage, seen },
});
const setup = () => ({ initial: status(), continuing: true, signal: new AbortController().signal, current: () => true, wait: async () => {} });

test('连续读取串行推进并在短页停止，只发布本会话已核验的进度', async () => {
  const calls: boolean[] = [], published: number[] = [];
  let active = 0, overlap = false;
  await readAccountContinuously({ ...setup(), read: async continuing => {
    overlap ||= ++active > 1; calls.push(continuing);
    await Promise.resolve(); --active;
    return calls.length === 1 ? status(96, 5) : status(98, 6, true);
  }, publish: result => published.push(result.progress!.seen) });
  assert.deepEqual(calls, [true, true]);
  assert.deepEqual(published, [96, 98]);
  assert.equal(overlap, false);
});

test('从首页开始仅首批刷新，其后续读；空末页也能结束', async () => {
  const initial = status(); initial.canContinue = false; initial.progress = null;
  const calls: boolean[] = [];
  await readAccountContinuously({ ...setup(), initial, continuing: false, read: async continuing => {
    calls.push(continuing);
    return calls.length === 1 ? status() : status(48, 4, true);
  }, publish: () => {} });
  assert.deepEqual(calls, [false, true]);
});

test('请求失败或回执未知立即停止，不自动继续或重试', async () => {
  let reads = 0, published = 0;
  const error = { code: 'storage', message: 'synthetic_private' };
  await assert.rejects(readAccountContinuously({ ...setup(), read: async () => { ++reads; throw error; }, publish: () => { ++published; } }), value => value === error);
  assert.equal(reads, 1); assert.equal(published, 0);
});

test('账号／扫描／游标改变、无进展和越界结果不能触发下一批', async () => {
  const cases: AccountReadStatus[] = [];
  for (const change of [
    (s: AccountReadStatus) => { s.sessionGeneration = 2; },
    (s: AccountReadStatus) => { s.identity!.remoteUserId = 8; },
    (s: AccountReadStatus) => { s.identity!.site = 'konachan'; },
    (s: AccountReadStatus) => { s.identity = null; },
    (s: AccountReadStatus) => { s.pending = true; },
    (s: AccountReadStatus) => { s.progress!.scanId = 78; },
    (s: AccountReadStatus) => { s.progress!.nextPage = 3; },
    (s: AccountReadStatus) => { s.progress!.nextPage = 6; },
    (s: AccountReadStatus) => { s.progress!.seen = 48; },
    (s: AccountReadStatus) => { s.progress!.seen = 97; },
    (s: AccountReadStatus) => { s.progress!.seen = NaN; },
    (s: AccountReadStatus) => { s.progress!.state = 'scanning'; },
    (s: AccountReadStatus) => { s.canContinue = false; },
    (s: AccountReadStatus) => { s.progress!.coverage = 'unfiltered'; },
  ]) { const result = status(96, 5); change(result); cases.push(result); }
  for (const result of cases) {
    let reads = 0, published = 0;
    await assert.rejects(readAccountContinuously({ ...setup(), read: async () => { ++reads; return result; }, publish: () => { ++published; } }), { code: 'collection_contract' });
    assert.equal(reads, 1); assert.equal(published, 0);
  }
});

test('等待下一批时停止，或关闭面板后收到迟到结果，均不继续请求', async () => {
  const controller = new AbortController(); let reads = 0, published = 0;
  await assert.rejects(readAccountContinuously({ ...setup(), signal: controller.signal, read: async () => { ++reads; return status(96, 5); }, publish: () => { ++published; }, wait: async () => { controller.abort(); } }), { code: 'cancelled' });
  assert.equal(reads, 1); assert.equal(published, 1);
  let current = true;
  await assert.rejects(readAccountContinuously({ ...setup(), current: () => current, read: async () => { current = false; return status(96, 5); }, publish: () => { assert.fail('迟到结果不可发布'); } }), { code: 'cancelled' });
});

test('批间等待的取消立即释放定时器，已停止时不创建等待', async () => {
  const controller = new AbortController();
  const waiting = waitAccountBatch(controller.signal); controller.abort();
  await assert.rejects(waiting, { code: 'cancelled' });
  await assert.rejects(waitAccountBatch(controller.signal), { code: 'cancelled' });
});

test('超过旧10000条仍能完成；新容量／页数上限停止但不冒充短页', async () => {
  const initial = status(9984, 417);
  let published = 0;
  await readAccountContinuously({ ...setup(), initial, read: async () => status(10008, 419, true), publish: () => { ++published; } });
  assert.equal(published, 1);
  const end = status(24000, 1001); end.canContinue = false;
  await readAccountContinuously({ ...setup(), initial: status(23952, 999), read: async () => end, publish: result => { assert.equal(result.progress!.state,'limited'); ++published; } });
  assert.equal(published,2);
  await assert.rejects(readAccountContinuously({ ...setup(), initial: status(23952,999), read: async () => status(24001, 1001, true), publish: () => { assert.fail('超限不可发布'); } }), { code: 'collection_contract' });
});
