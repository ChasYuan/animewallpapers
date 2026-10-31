import { readFileSync } from 'node:fs';
import { installCapabilities } from '../src/lib/capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
installCapabilities(JSON.parse(readFileSync(new URL('../src/lib/fixtures/backend-contract.json', import.meta.url),'utf8')).capabilities);
import { validDownloadPage, validDownloadSubmission, downloadTaskBefore, retryVerification, activityFor, validDownloadHistoryReview } from '../src/lib/download-state.ts';
import type { DownloadTask } from '../src/lib/contracts.ts';

const task: DownloadTask = { taskId: '9007199254740993', site: 'yandere', postId: 42,
  destination: '/isolated/yandere-42-preview.jpg', variant: 'preview', format: 'jpeg', state: 'completed',
  revision: '9007199254740993', expectedBytes: 100, committedBytes: 100, sha256: 'a'.repeat(64),
  width: 2, height: 2, needsVerification: false, errorCode: null };

test('大下载记录可分页、定位、验证回执与审阅清理，保留64位身份', () => {
  const page = { items: [task], nextBefore: task.taskId };
  assert.equal(validDownloadPage(page, '9007199254740994'), true);
  assert.equal(validDownloadSubmission(task, task), true);
  assert.equal(downloadTaskBefore(task.taskId), '9007199254740994');
  assert.equal(downloadTaskBefore(Number.MAX_SAFE_INTEGER), '9007199254740992');
  assert.equal(downloadTaskBefore('9223372036854775807'), null);
  assert.equal(validDownloadHistoryReview({ reviewId: 'review', items: [task] }), true);
  const paused = { ...task, state: 'paused' as const, needsVerification: true };
  assert.equal(retryVerification(paused, { ...paused, revision: '9007199254740994', needsVerification: false, errorCode: 'file_missing' }), 'missing');
  assert.equal(retryVerification(paused, { ...paused, taskId: '9007199254740992', needsVerification: false, errorCode: 'file_missing' }), 'invalid');
});

test('混合数字与字符串的任务身份去重和进度绑定不依赖表示形式', () => {
  const small = { ...task, taskId: 42, revision: 0 };
  assert.equal(validDownloadHistoryReview({ reviewId: 'review', items: [small, { ...small, taskId: '42' }] }), false);
  assert.equal(validDownloadPage({ items: [{ ...task, taskId: '42' }, { ...task, taskId: 41 }], nextBefore: '41' }, 43), true);
  const active = { ...task, state: 'transferring' as const };
  const progress = { taskId: task.taskId, phase: 'reading' as const, receivedBytes: 10, writtenBytes: 0, totalBytes: 100, cancelRequested: false };
  assert.deepEqual(activityFor(active, [progress]), progress);
  assert.equal(activityFor(active, [progress, { ...progress }]), null);
  assert.equal(activityFor({ ...active, taskId: 42 }, [{ ...progress, taskId: '42' }])?.taskId, '42');
});

test('下载记录拒绝舍入数字、非规范和溢出字符串，不把旧修订当核验成功', () => {
  for (const taskId of [9007199254740992, '01', '0', '-1', '+1', '9223372036854775808']) {
    assert.equal(validDownloadPage({ items: [{ ...task, taskId }], nextBefore: null }, null), false);
    assert.equal(validDownloadSubmission({ ...task, taskId }, task), false);
  }
  assert.equal(retryVerification(task, { ...task, revision: '9007199254740992' }), 'invalid');
});
