import { test } from 'node:test';
import assert from 'node:assert/strict';
import { identityError, nextIdentityCheck } from '../src/lib/account-check.ts';
import { text } from '../src/lib/text.ts';
import { SyncHistoryRequests, syncHistoryAnchor, canInspectSync, isUnresolvedSync, syncHistoryError, syncStateLabel, syncInspectionLabel, syncInspectionOutcome } from '../src/lib/sync-history.ts';
import { mutationCount } from '../src/lib/mutation-receipt.ts';
import type { SyncHistoryPage, SyncState } from '../src/lib/contracts.ts';
import { accountSampleId, accountSampleObservation, accountUnvotedObservation } from '../src/lib/account-samples.ts';
import { accountPaginationObservation } from '../src/lib/account-pagination.ts';

test('未评分核对须绑定会话／目标和全部正反对照，不保留额外字段或推断0', () => {
  const report={queryKind:'unvotedPost',targetMatched:true,scoredControlExcluded:true,targetRechecked:true,sessionReconfirmed:true};
  const good={sessionGeneration:7,postId:42,report};
  assert.deepEqual(accountUnvotedObservation({...good,privateRaw:'discard'},7,42),good);
  assert.equal(accountUnvotedObservation(good,8,42),null);
  assert.equal(accountUnvotedObservation(good,7,43),null);
  for(const key of ['targetMatched','scoredControlExcluded','targetRechecked','sessionReconfirmed']) {
    for(const value of [false,undefined,1,'true']) assert.equal(accountUnvotedObservation({...good,report:{...report,[key]:value}},7,42),null);
  }
  for(const value of [null,{},[],{...good,report:null},{...good,report:{...report,queryKind:'legacyFav'}},{...good,sessionGeneration:'7'}]) assert.equal(accountUnvotedObservation(value,7,42),null);
  for(const id of [0,-1,1.5,Number.MAX_SAFE_INTEGER+1,NaN]) {
    assert.equal(accountUnvotedObservation({...good,postId:id},7,id),null);
    assert.equal(accountUnvotedObservation({...good,sessionGeneration:id},id,42),null);
  }
  assert.equal(identityError({code:'collection_unvoted_unverified',message:'privateRaw'}),text.accountUnvotedUnverified);
});

test('同步核验仅接受当前安全会话／操作号及有限结论，不保留额外字段', () => {
  for (const outcome of ['confirmed', 'conflict', 'unknown', 'retryRequired']) {
    const result = {sessionGeneration: 7, operationId: 27, outcome, privateRaw: 'discard'};
    assert.equal(syncInspectionOutcome(result, 7, 27), outcome);
    assert.equal(syncInspectionOutcome(result, 8, 27), null);
    assert.equal(syncInspectionOutcome(result, 7, 28), null);
  }
  for (const value of [null, [], {}, 'privateRaw', {sessionGeneration:7, operationId:27},
    {sessionGeneration:7, operationId:27, outcome:'constructor'},
    {sessionGeneration:7, operationId:27, outcome:'privateRaw'},
    {sessionGeneration:'7', operationId:27, outcome:'confirmed'}]) assert.equal(syncInspectionOutcome(value, 7, 27), null);
  for (const id of [0, -1, 1.5, Number.MAX_SAFE_INTEGER + 1, NaN, Infinity]) {
    assert.equal(syncInspectionOutcome({sessionGeneration:id, operationId:27, outcome:'confirmed'}, id, 27), null);
    assert.equal(syncInspectionOutcome({sessionGeneration:7, operationId:id, outcome:'confirmed'}, 7, id), null);
  }
});

test('只读分页统计绑定会话、窗口和短页，缺映射不当作0，额外字段不进入UI', () => {
  for (const sizes of [[24,24,24], [24,2], [2], [0]]) {
    const count=sizes.reduce((sum,n)=>sum+n,0);
    const value={sessionGeneration:7,report:{queryKind:'score3',pageSizes:sizes,sampledPosts:count,scoresObserved:count?[3]:[],unmappedPosts:0,reachedShortPage:sizes.at(-1)!<24,firstPageRechecked:true},privateRaw:'discard'};
    assert.deepEqual(accountPaginationObservation(value,7),{sessionGeneration:7,report:value.report});
    assert.equal(accountPaginationObservation(value,8),null);
  }
  const emptyVote={sessionGeneration:7,report:{queryKind:'score3',pageSizes:[2],sampledPosts:2,scoresObserved:[],unmappedPosts:2,reachedShortPage:true,firstPageRechecked:true}};
  assert.equal(accountPaginationObservation(emptyVote,7),null);
});
test('矛盾或不完整分页统计不能冒充成功与全量，后续页不能出现在短页之后', () => {
  const good={queryKind:'score3',pageSizes:[24,24,24],sampledPosts:72,scoresObserved:[3],unmappedPosts:0,reachedShortPage:false,firstPageRechecked:true};
  for (const changes of [{queryKind:undefined},{queryKind:'legacyFav'},{scoresObserved:[2]},{pageSizes:[]},{pageSizes:[25,24,23]},{pageSizes:[24,23,24]},
    {pageSizes:[24,24],sampledPosts:48},{sampledPosts:71},{sampledPosts:'72'},
    {unmappedPosts:73},{unmappedPosts:-1},{unmappedPosts:72},{scoresObserved:[]},
    {scoresObserved:[0]},{scoresObserved:[3,2]},{scoresObserved:[3,3]},{scoresObserved:['3']},
    {reachedShortPage:true},{firstPageRechecked:false}]) {
    assert.equal(accountPaginationObservation({sessionGeneration:7,report:{...good,...changes}},7),null);
  }
  for (const value of [null,{},[],{sessionGeneration:7,report:null}]) assert.equal(accountPaginationObservation(value,7),null);
  assert.equal(accountPaginationObservation({sessionGeneration:7,report:{queryKind:'score3',pageSizes:[1],sampledPosts:1,scoresObserved:[2,3],unmappedPosts:0,reachedShortPage:true,firstPageRechecked:true}},7),null);
});

test('只读样本ID只接受安全正整数，查询语法／科学计数／舍入均拒绝', () => {
  for (const [value,id] of [['665115',665115],[' 1270384 ',1270384],['9007199254740991',Number.MAX_SAFE_INTEGER]] as const) assert.equal(accountSampleId(value),id);
  for (const value of ['', '0', '-1','01','1.2','1e3','id:42','42 rating:s','9007199254740992','9007199254740993','9'.repeat(1000)]) assert.equal(accountSampleId(value),null);
  assert.equal(accountSampleId(('665115'+' '.repeat(30)+'invalid').slice(0,33)),null);
});
test('样本观测绑定会话与图片，无评分与缺图保持未知，额外内容不进入状态', () => {
  for (const [outcome,score] of [['unvotedConfirmed',0],['highestScoreConfirmed',3],['lowerScoreObserved',2],['lowerScoreObserved',1],['noVoteEvidence',null],['postUnavailable',null]]) {
    const value={sessionGeneration:1,postId:665115,observation:{outcome,score},privateRaw:'must not enter UI'};
    const normalized=accountSampleObservation(value,1,665115);
    assert.deepEqual(normalized,{sessionGeneration:1,postId:665115,observation:{outcome,score}});
    assert.equal(accountSampleObservation(value,2,665115),null);assert.equal(accountSampleObservation(value,1,1270384),null);
  }
});
test('矛盾或不完整评分回执不冒充成功，零分不由空映射推断', () => {
  for (const observation of [{outcome:'unvotedConfirmed',score:null},{outcome:'unvotedConfirmed',score:3},{outcome:'noVoteEvidence',score:0},{outcome:'postUnavailable',score:3},{outcome:'highestScoreConfirmed',score:2},{outcome:'lowerScoreObserved',score:0},{outcome:'lowerScoreObserved',score:3},{outcome:'lowerScoreObserved',score:'2'},null,{},[]]) {
    assert.equal(accountSampleObservation({sessionGeneration:1,postId:42,observation},1,42),null);
  }
  for (const value of [null,{},[],{sessionGeneration:1,postId:42}]) assert.equal(accountSampleObservation(value,1,42),null);
});

test('身份检查代次跨弹窗递增并包含页面重启后的时间基准', () => {
  const first = nextIdentityCheck(), second = nextIdentityCheck();
  assert.ok(Number.isSafeInteger(first) && second > first);
  assert.ok(first >= (Date.now() - 1000) * 1024);
});

function history(confirmed = true): SyncHistoryPage {
  return { sessionGeneration: 1, page: { items: [{ operationId: 1, postId: 1000, baseVote: null, targetVote: 3, revision: 0, state: confirmed ? 'confirmed' : 'unknown' }], nextAfter: null }, reviewId: confirmed ? 1 : null };
}
test('本图同步记录逐条绑定图片，不能携带全账号清理许可或混入另一图片', () => {
  const requests = new SyncHistoryRequests(), request = requests.begin();
  const result = history(false);
  assert.equal(requests.accept(request, 1, false, result, null, null, true, 1000), true);
  assert.throws(() => requests.accept(request, 1, false, result, null, null, true, 1001));
  assert.throws(() => requests.accept(request, 1, false, {...result, reviewId: 7}, null, null, true, 1000));
  assert.throws(() => requests.accept(request, 1, true, history(), null, null, false, 1000));
  for (const id of [0, -1, 1.5, Number.MAX_SAFE_INTEGER + 1, NaN]) {
    assert.throws(() => requests.accept(request, 1, false, result, null, null, false, id));
  }
  const empty = {...result, page: {items: [], nextAfter: null}};
  assert.equal(requests.accept(request, 1, false, empty, null, null, true, 1000), true);
  requests.begin();
  assert.equal(requests.accept(request, 1, false, result, null, null, true, 1000), false);
});
test('仅未决记录开放只读核验，未知和需明确重试不显示已同步', () => {
  for (const state of ['pending','paused','unknown','conflict'] as SyncState[]) assert.equal(canInspectSync(state), true);
  for (const state of ['confirmed','submitting','failed'] as SyncState[]) assert.equal(canInspectSync(state), false);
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
test('本次提交定位使用安全有界游标，拒绝不属于请求页的旧记录', () => {
  assert.deepEqual(syncHistoryAnchor(1), {operationId:1,after:null});
  assert.deepEqual(syncHistoryAnchor(77), {operationId:77,after:76});
  assert.deepEqual(syncHistoryAnchor(Number.MAX_SAFE_INTEGER), {operationId:Number.MAX_SAFE_INTEGER,after:Number.MAX_SAFE_INTEGER-1});
  for (const value of [null,0,-1,NaN,Infinity,'077',Number.MAX_SAFE_INTEGER+1]) assert.equal(syncHistoryAnchor(value),null);
  const requests = new SyncHistoryRequests(), id = requests.begin(), page = history(false);
  assert.equal(requests.accept(id,1,false,page,null),true);
  const first = page.page.items[0];
  assert.equal(requests.accept(id,1,false,page,null,{operationId:first.operationId,postId:first.postId}),true);
  assert.throws(() => requests.accept(id,1,false,page,null,{operationId:first.operationId,postId:first.postId+1}), /sync_history_contract/);
  for (const after of [page.page.items[0].operationId,Number.MAX_SAFE_INTEGER,0,-1,NaN]) {
    assert.throws(() => requests.accept(id,1,false,page,after), /sync_history_contract/);
  }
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
test('待核验筛选只接受未决状态，不给提交中记录或历史清理授权', () => {
  const requests = new SyncHistoryRequests(), id = requests.begin(), page = history(false);
  for (const state of ['pending','submitting','unknown','paused','conflict'] as SyncState[]) {
    assert.equal(isUnresolvedSync(state),true);
    const selected={...page,page:{items:[{...page.page.items[0],state}],nextAfter:null}};
    assert.equal(requests.accept(id,1,false,selected,null,null,true),true);
    selected.reviewId=1; assert.throws(()=>requests.accept(id,1,false,selected,null,null,true),/sync_history_contract/);
  }
  for (const state of ['confirmed','failed'] as SyncState[]) {
    assert.equal(isUnresolvedSync(state),false);
    const selected={...page,page:{items:[{...page.page.items[0],state}],nextAfter:null}};
    assert.throws(()=>requests.accept(id,1,false,selected,null,null,true),/sync_history_contract/);
  }
  assert.equal(canInspectSync('submitting'),false);
});
test('清理数量只接收有界整数，异常回执保持未知且不显示原始值', () => {
  for (const value of [0,1,24]) assert.equal(mutationCount(value,24),value);
  assert.equal(mutationCount(3,2),null);
  assert.equal(mutationCount(2,2),2);
  for (const value of [null,undefined,false,'private',{},[],NaN,Infinity,-1,1.5,25,Number.MAX_SAFE_INTEGER]) {
    assert.equal(mutationCount(value,24),null);
  }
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
    ['session_persistence_unavailable', text.webpageStorageCheckFailed], ['cancelled', text.accountCancelled], ['busy', text.accountBusy], ['collection_busy', text.accountBusy],
    ['auth_unverified', text.accountSiteUnavailable], ['invalid_credentials_input', text.accountInputInvalid],
    ['collection_contract', text.accountCollectionUnverified],
    ['collection_session_unverified', text.accountCollectionUnverified], ['collection_username_unverified', text.accountCollectionUsernameUnverified],
  ]) assert.equal(identityError({ code }), expected);
});
