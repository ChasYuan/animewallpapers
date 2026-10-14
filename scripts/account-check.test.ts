import { test } from 'node:test';
import assert from 'node:assert/strict';
import { identityError, nextIdentityCheck } from '../src/lib/account-check.ts';
import { text } from '../src/lib/text.ts';
import { SyncHistoryRequests, canInspectSync, syncHistoryError, syncStateLabel, syncInspectionLabel } from '../src/lib/sync-history.ts';
import type { SyncHistoryPage, SyncState } from '../src/lib/contracts.ts';

test('身份检查代次跨弹窗递增并包含页面重启后的时间基准', () => {
  const first = nextIdentityCheck(), second = nextIdentityCheck();
  assert.ok(Number.isSafeInteger(first) && second > first);
  assert.ok(first >= (Date.now() - 1000) * 1024);
});

function history(confirmed = true): SyncHistoryPage {
  return { sessionGeneration: 1, page: { items: [{ operationId: 1, postId: 1000, baseVote: null, targetVote: 3, revision: 0, state: confirmed ? 'confirmed' : 'unknown' }], nextAfter: null }, reviewId: confirmed ? 1 : null };
}
test('仅未决记录开放只读核验，未知和需明确重试不显示已同步', () => {
  for (const state of ['pending','paused','unknown'] as SyncState[]) assert.equal(canInspectSync(state), true);
  for (const state of ['confirmed','submitting','failed','conflict'] as SyncState[]) assert.equal(canInspectSync(state), false);
  assert.equal(syncInspectionLabel('confirmed'), text.syncInspectConfirmed);
  assert.match(syncInspectionLabel('unknown'), /仍未知/);
  assert.match(syncInspectionLabel('retryRequired'), /未重试/);
  assert.match(syncInspectionLabel('conflict'), /未重试/);
});
test('同步记录旧请求、旧会话和关闭后的响应均不可显示', () => {
  const requests = new SyncHistoryRequests(), old = requests.begin(), fresh = requests.begin();
  assert.equal(requests.accept(old, 1, true, history()), false);
  assert.equal(requests.accept(fresh, 2, true, history()), false);
  assert.equal(requests.accept(fresh, 1, true, history()), true);
  requests.dispose(); assert.equal(requests.accept(fresh, 1, true, history()), false);
});
test('同步历史仅接受有界、顺序、已确认且具有清理审阅号的批次', () => {
  const requests = new SyncHistoryRequests(), id = requests.begin();
  for (const mutation of [
    (page: SyncHistoryPage) => { page.page.items = Array.from({ length: 25 }, (_, i) => ({ ...page.page.items[0], operationId: i + 1 })); },
    (page: SyncHistoryPage) => { page.page.items[0].state = 'unknown'; },
    (page: SyncHistoryPage) => { page.reviewId = null; },
    (page: SyncHistoryPage) => { page.reviewId = -1; },
    (page: SyncHistoryPage) => { page.page.nextAfter = 1; },
    (page: SyncHistoryPage) => { page.page.items[0].revision = -1; },
    (page: SyncHistoryPage) => { page.page.items[0].postId = Number.MAX_SAFE_INTEGER + 1; },
    (page: SyncHistoryPage) => { page.page.items.push({ ...page.page.items[0] }); },
    (page: SyncHistoryPage) => { page.page.items[0].state = 'constructor' as SyncState; },
  ]) { const page = history(); mutation(page); assert.throws(() => requests.accept(id, 1, true, page), /sync_history_contract/); }
  const plain = history(false); assert.equal(requests.accept(id, 1, false, plain), true);
  plain.reviewId = 1; assert.throws(() => requests.accept(id, 1, false, plain), /sync_history_contract/);
});
test('同步记录各状态和脱敏错误说明不将未知结果说成成功', () => {
  for (const state of ['pending','submitting','unknown','confirmed','failed','conflict','paused'] as SyncState[]) assert.ok(syncStateLabel(state));
  assert.match(syncStateLabel('unknown'), /未知/); assert.match(syncStateLabel('submitting'), /尚未核验/);
  for (const error of [null, 'private_response', { code: 'storage', message: 'private_response' }, { code: 'remote_unknown', message: 'private_response' }]) assert.equal(syncHistoryError(error), text.syncHistoryUnavailable);
  assert.equal(syncHistoryError({ code: 'cancelled' }), text.syncReviewExpired);
  assert.equal(syncHistoryError({ code: 'login_required' }), text.accountReadLoginRequired);
});
test('错误展示只根据白名单代码，远端原文与凭据不得回显', () => {
  for (const cause of [null, undefined, 'synthetic_private_value', new Error('synthetic_private_value'), { message: 'synthetic_private_value' }, { code: 'unknown', message: 'synthetic_private_value' }]) assert.equal(identityError(cause), text.accountCheckFailed);
  assert.equal(identityError({ code: 'credentials_rejected', message: 'synthetic_private_value' }), text.accountRejected);
  for (const code of ['identity_unverified', 'identity_mismatch', 'contract']) assert.equal(identityError({ code }), text.accountUnverified);
});
test('网络、挑战、限流、取消与不支持站点分别展示', () => {
  for (const [code, expected] of [
    ['network', text.accountNetworkFailed], ['access_restricted', text.accountAccessRestricted],
    ['unexpected_response', text.accountAccessRestricted], ['rate_limited', text.accountRateLimited],
    ['cancelled', text.accountCancelled], ['busy', text.accountBusy], ['collection_busy', text.accountBusy],
    ['auth_unverified', text.accountSiteUnavailable], ['invalid_credentials_input', text.accountInputInvalid],
    ['collection_contract', text.accountCollectionUnverified],
    ['collection_session_unverified', text.accountCollectionUnverified], ['collection_username_unverified', text.accountCollectionUsernameUnverified],
  ]) assert.equal(identityError({ code }), expected);
});
