import { test } from 'node:test';
import assert from 'node:assert/strict';
import { viewerAccountStatus, sameViewerAccount, viewerAccountVoteState } from '../src/lib/viewer-account.ts';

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
