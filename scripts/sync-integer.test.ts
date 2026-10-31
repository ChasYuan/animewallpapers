import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SyncHistoryRequests, syncHistoryAnchor, syncInspectionOutcome } from '../src/lib/sync-history.ts';
import { accountVoteReceipt } from '../src/lib/account-vote.ts';
import type { SyncHistoryPage } from '../src/lib/contracts.ts';

test('恢复同步记录的大ID经分页、定位、核验和提交回执保持原值', () => {
  const first = 9007199254740993n;
  const page: SyncHistoryPage = { sessionGeneration: 7, reviewId: null, page: {
    items: Array.from({ length: 24 }, (_, i) => ({ operationId: String(first + BigInt(i)), postId: i + 1,
      baseVote: 0, targetVote: 3, revision: '9007199254740993', state: 'unknown' })),
    nextAfter: String(first + 23n),
  } };
  const requests = new SyncHistoryRequests(), request = requests.begin();
  assert.equal(requests.accept(request, 7, false, page, String(first - 1n)), true);
  assert.deepEqual(syncHistoryAnchor(String(first)), { operationId: String(first), after: String(first - 1n) });
  assert.deepEqual(syncHistoryAnchor('9007199254740992'), { operationId: '9007199254740992', after: Number.MAX_SAFE_INTEGER });
  const maximum = '9223372036854775807';
  assert.deepEqual(syncHistoryAnchor(maximum), { operationId: maximum, after: '9223372036854775806' });
  for (const operationId of [String(first), maximum]) {
    const receipt = { sessionGeneration: 7, operationId, postId: 42, outcome: 'confirmed' };
    assert.equal(syncInspectionOutcome(receipt, 7, operationId), 'confirmed');
    assert.deepEqual(accountVoteReceipt(receipt, 7, 42), receipt);
    assert.equal(syncInspectionOutcome(receipt, 7, String(BigInt(operationId) - 1n)), null);
  }
});

test('同步记录混合安全数字与字符串时仍按整数顺序、身份和页尾核对', () => {
  const requests = new SyncHistoryRequests(), request = requests.begin();
  const page: SyncHistoryPage = { sessionGeneration: 7, reviewId: null, page: {
    items: [{ operationId: '42', postId: 7, targetVote: 3, baseVote: 0, revision: 0, state: 'unknown' }], nextAfter: null,
  } };
  assert.equal(requests.accept(request, 7, false, page, 41, { operationId: 42, postId: 7 }), true);
  assert.throws(() => requests.accept(request, 7, false, page, '42'), /sync_history_contract/);
  assert.throws(() => requests.accept(request, 7, false, page, null, { operationId: 42, postId: 8 }), /sync_history_contract/);
  assert.equal(syncInspectionOutcome({ sessionGeneration: 7, operationId: '42', outcome: 'unknown' }, 7, 42), 'unknown');
  page.page.items.push({ ...page.page.items[0], operationId: 42 });
  assert.throws(() => requests.accept(request, 7, false, page), /sync_history_contract/);
});

test('同步标识拒绝已舍入数字、非规范字符串及越界，修订拒绝负值', () => {
  for (const operationId of [9007199254740992, '01', '+1', '-1', '0', ' 42', '9223372036854775808', {}, null]) {
    assert.equal(syncHistoryAnchor(operationId), null);
    assert.equal(accountVoteReceipt({ sessionGeneration: 7, operationId, postId: 42, outcome: 'unknown' }, 7, 42), null);
  }
  const requests = new SyncHistoryRequests(), request = requests.begin();
  for (const revision of [-1, '-1', '01', 9007199254740992]) {
    const page: SyncHistoryPage = { sessionGeneration: 7, reviewId: null, page: {
      items: [{ operationId: 1, postId: 42, targetVote: 3, baseVote: 0, revision, state: 'unknown' }], nextAfter: null,
    } };
    assert.throws(() => requests.accept(request, 7, false, page), /sync_history_contract/);
  }
});
