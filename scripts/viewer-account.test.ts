import { test } from 'node:test';
import assert from 'node:assert/strict';
import { viewerAccountStatus, sameViewerAccount, viewerAccountVoteState, viewerVoteRecovery, viewerVoteInspection } from '../src/lib/viewer-account.ts';
import type { SyncHistoryPage, SyncOperation } from '../src/lib/contracts.ts';

const valid = { pending: false, sessionGeneration: 17, identity: { site: 'yandere', remoteUserId: 7, username: 'synthetic', privateRaw: 'discard' } };
test('详情区分源站收藏和首版不支持的1/2；无映射、隐藏和矛盾观测不推断0', () => {
  assert.equal(viewerAccountVoteState(null), 'unknown');
  for (const score of [1, 2, 3]) {
    assert.equal(viewerAccountVoteState({sessionGeneration: 17, postId: 42,
      observation: {outcome: score === 3 ? 'highestScoreConfirmed' : 'lowerScoreObserved', score}}), score === 3 ? 'favorite' : 'unsupported');
  }
  for (const outcome of ['noVoteEvidence', 'postUnavailable', 'lowerScoreObserved', 'highestScoreConfirmed'] as const) {
    for (const score of [null, 0]) assert.equal(viewerAccountVoteState({sessionGeneration: 17, postId: 42, observation: {outcome, score}}), 'unknown');
  }
});
test('详情只读评分只接受当前站点的有效会话，未连接与忙碌分别显示', () => {
  assert.deepEqual(viewerAccountStatus(valid,'yandere'), {kind:'connected',session:{generation:17,userId:7,username:'synthetic'}});
  assert.deepEqual(viewerAccountStatus({pending:false,identity:null,sessionGeneration:null},'yandere'),{kind:'disconnected'});
  assert.deepEqual(viewerAccountStatus({...valid,pending:true},'yandere'),{kind:'busy'});
  for (const value of [null,{}, {...valid,pending:'false'}, {...valid,sessionGeneration:0}, {...valid,sessionGeneration:18.5},
    {...valid,identity:{...valid.identity,site:'konachan'}}, {...valid,identity:{...valid.identity,remoteUserId:9007199254740992}},
    {...valid,identity:{...valid.identity,username:'private\nraw'}}, {...valid,identity:null}]) {
    assert.equal(viewerAccountStatus(value,'yandere'),null);
  }
});
test('读取前后账号、代次或显示身份变化时丢弃旧评分', () => {
  const session={generation:17,userId:7,username:'synthetic'};
  assert.equal(sameViewerAccount(session,{...session}),true);
  for (const changed of [{generation:18},{userId:8},{username:'another'}]) {
    assert.equal(sameViewerAccount(session,{...session,...changed}),false);
  }
});

const pending: SyncOperation = { operationId: '9007199254740993', postId: 42, baseVote: 3, targetVote: 0, revision: 2, state: 'unknown' };
function unresolvedPage(...items: SyncOperation[]): SyncHistoryPage {
  return { sessionGeneration: 17, page: { items, nextAfter: null }, reviewId: null };
}

test('同步只选当前会话和图片的唯一活动记录，冲突旧记录不重放', () => {
  const conflict = { ...pending, operationId: '9007199254740992', state: 'conflict' } as const;
  assert.equal(viewerVoteRecovery(unresolvedPage(conflict), 17, 42), null);
  assert.equal(viewerVoteRecovery(unresolvedPage(conflict, pending), 17, 42), pending);
  assert.throws(() => viewerVoteRecovery(unresolvedPage(pending), 18, 42));
  assert.throws(() => viewerVoteRecovery(unresolvedPage(pending), 17, 43));
  assert.throws(() => viewerVoteRecovery(unresolvedPage({ ...pending, state: 'submitting' }), 17, 42));
  assert.throws(() => viewerVoteRecovery(unresolvedPage({ ...conflict, state: 'paused' }, pending), 17, 42));
});

test('同步只在只读核验确认仍为原评分时重提，含取消评分目标', () => {
  const receipt = { sessionGeneration: 17, operationId: pending.operationId, outcome: 'retryRequired',
    observation: { score: 3, outcome: 'highestScoreConfirmed' } };
  assert.deepEqual(viewerVoteInspection(receipt, 17, pending).retry, { base: 3, target: 0 });
  for (const other of [
    { outcome: 'confirmed', observation: { score: 0, outcome: 'unvotedConfirmed' } },
    { outcome: 'conflict' }, { outcome: 'unknown' }, { sessionGeneration: 18 }, { operationId: 3 },
    { observation: { score: 2, outcome: 'lowerScoreObserved' } },
    { observation: { score: null, outcome: 'noVoteEvidence' } },
  ]) {
    assert.equal(viewerVoteInspection({ ...receipt, ...other }, 17, pending).retry, null);
  }
});
