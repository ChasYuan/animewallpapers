import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { DownloadTask, DownloadActivity } from '../src/lib/contracts.ts';
import { activityFor, activityDescription, canOpenDownload, downloadStatus, downloadError, recoverySummary } from '../src/lib/download-state.ts';
import { text } from '../src/lib/text.ts';

const task: DownloadTask = { taskId: 1, site: 'yandere', postId: 1000, variant:'preview', destination: '/synthetic/preview.jpg', state: 'completed', revision: 0, expectedBytes: 100, committedBytes: 100, sha256: 'a'.repeat(64), width: 32, height: 24, needsVerification: false, errorCode: null };
test('读取与写入字节不等于提交完成，取消中与历史结果分别展示', () => {
  const activeTask = {...task, state:'transferring' as const};
  const active: DownloadActivity = {taskId:1,phase:'reading',receivedBytes:50,totalBytes:100,writtenBytes:0,cancelRequested:false};
  assert.equal(activityDescription(active), `${text.downloadReading} · 50 / 100 B`);
  assert.equal(activityDescription({...active,totalBytes:null}), `${text.downloadReading} · 50 B`);
  assert.equal(activityDescription({...active,phase:'writing',receivedBytes:100,writtenBytes:100}), `${text.downloadWriting} · 100 / 100 B`);
  assert.equal(activityDescription({...active,cancelRequested:true}), text.downloadCancelling);
  for (const phase of ['waiting','reading','validating','writing','committing'] as const) {
    const progress = {...active,phase};
    assert.ok(activityFor(activeTask,[progress]));
    assert.notEqual(activityDescription(progress),text.downloadCompleted);
  }
  assert.equal(activityFor(task,[active]),null);
  assert.equal(activityFor({...activeTask,taskId:2},[active]),null);
  for (const invalid of [
    {...active,receivedBytes:101},{...active,writtenBytes:51},
    {...active,receivedBytes:-1},{...active,totalBytes:0},{...active,totalBytes:8*1024*1024+1},
    {...active,receivedBytes:NaN}, {...active,writtenBytes:1.2},
  ]) assert.equal(activityFor(activeTask,[invalid]),null);
  assert.equal(activityFor(activeTask,[active,active]),null);
  assert.equal(activityFor(activeTask,[active,{...active,taskId:2},{...active,taskId:3}]),null);
});
test('启动核验有界统计区分进行中、结束及未完成，未知或不一致不冒称完成', () => {
  const status = {running:true,checked:3,verified:1,missing:1,failed:1,skipped:2,incomplete:false};
  assert.ok(recoverySummary(status).startsWith(text.downloadRecoveryRunning));
  assert.ok(recoverySummary({...status,running:false}).startsWith(text.downloadRecoveryFinished));
  assert.ok(recoverySummary({...status,running:false,incomplete:true}).startsWith(text.downloadRecoveryIncomplete));
  for (const bad of [null, {...status,checked:2}, {...status,skipped:1001}, {...status,failed:-1}, {...status,verified:NaN}]) assert.equal(recoverySummary(bad),text.downloadRecoveryUnavailable);
});
test('未知提交及中断记录不能显示完成或启用打开图片', () => {
  assert.equal(canOpenDownload(task), true);
  for (const state of ['completed','paused','transferring'] as const) {
    const uncertain = { ...task, state, needsVerification: true };
    assert.equal(canOpenDownload(uncertain), false);
    assert.notEqual(downloadStatus(uncertain), text.downloadCompleted);
  }
  assert.equal(downloadStatus({ ...task, needsVerification: true }), text.downloadUnknown);
});
test('明确缺文件、取消和失败不冒称成功，也不会启用打开', () => {
  for (const [errorCode, expected] of [['file_missing', text.downloadAbsent], ['cancelled', text.downloadCancelled], ['download_integrity', text.downloadFailed], ['interrupted', text.downloadPaused]]) {
    const record = { ...task, state: 'paused' as const, errorCode };
    assert.equal(downloadStatus(record), expected); assert.equal(canOpenDownload(record), false);
  }
});
test('核验和系统打开错误只展示受控文案，远端及私有原文不回显', () => {
  for (const cause of [null, 'private_response', { message:'private_response' }, { code:'unexpected', message:'private_response' }]) assert.equal(downloadError(cause), text.downloadFailed);
  for (const [code, expected] of [['download_busy',text.downloadBusy], ['download_open_failed',text.downloadOpenFailed], ['download_open_denied',text.downloadOpenDenied], ['download_legacy',text.downloadOpenDenied], ['download_integrity',text.downloadIntegrityFailed], ['download_file',text.downloadFileFailed], ['cancelled',text.downloadOperationStale]]) assert.equal(downloadError({ code, message:'private_response' }),expected);
});
test('目录未重新授权或平台不支持时给出恢复入口，不误报为已保存', () => {
  for (const [code, expected] of [
    ['download_directory_denied', text.downloadDirectoryDenied],
    ['download_directory_failed', text.downloadDirectoryFailed],
    ['download_directory_capacity', text.downloadDirectoryCapacity],
    ['platform_unavailable', text.downloadPlatformUnavailable],
  ]) assert.equal(downloadError({code, message:'/private/raw/path'}), expected);
});
