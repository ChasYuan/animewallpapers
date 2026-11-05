import { test } from 'node:test';
import assert from 'node:assert/strict';
import { accountVoteScope, accountVoteReview, accountVoteReceipt, accountVoteError, accountVoteConfirmationError, accountVoteAvailability, accountVoteAvailabilityLabel } from '../src/lib/account-vote.ts';
import { text } from '../src/lib/text.ts';

test('确认阶段的网络、取消、鉴权或未知错误先核验，不沿用只读失败的重试提示', () => {
  for (const cause of [null, 'synthetic-private', new Error('synthetic-private'),
    ...['network','cancelled','login_required','busy','contract','rate_limited','future_code'].map(code=>({code,message:'synthetic-private'}))]) {
    assert.equal(accountVoteConfirmationError(cause),text.accountVoteConfirmationUnknown);
    assert.ok(!accountVoteConfirmationError(cause).includes('稍后重试'));
  }
  assert.equal(accountVoteConfirmationError({code:'vote_review_expired'}),text.accountVoteExpired);
  assert.equal(accountVoteConfirmationError({code:'vote_base_scope_denied'}),text.accountVoteBaseScope);
  assert.equal(accountVoteConfirmationError({code:'sync_unresolved'}),text.accountVoteUnresolved);
  assert.equal(accountVoteConfirmationError({code:'sync_base_changed'}),text.syncBaseChanged);
  assert.equal(accountVoteError({code:'sync_base_changed'}),text.syncBaseChanged);
  assert.notEqual(accountVoteError({code:'network'}),accountVoteConfirmationError({code:'network'}));
});

test('当前图片能力回执绑定会话和图片；受控能力不是普通发送许可', () => {
  for (const availability of ['ready','readbackRequired','contractPending','controlledOnly','outsideControlledScope','anchorProtected','scopeUnavailable'] as const) {
    const value={sessionGeneration:7,postId:42,availability};
    assert.deepEqual(accountVoteAvailability({...value,reviewId:9,privateRaw:'discard'},7,42),value);
    assert.equal(accountVoteAvailability(value,8,42),null);
    assert.equal(accountVoteAvailability(value,7,43),null);
    assert.equal(typeof accountVoteAvailabilityLabel(value),'string');
  }
  for(const value of [null,{}, {sessionGeneration:7,postId:42,availability:'enabled'},
    {sessionGeneration:7,postId:42,availability:true}, {sessionGeneration:7,postId:'42',availability:'controlledOnly'}]) {
    assert.equal(accountVoteAvailability(value,7,42),null);
  }
  assert.equal(accountVoteAvailabilityLabel(null),text.viewerWriteUnavailable);
  assert.equal(accountVoteAvailabilityLabel({sessionGeneration:7,postId:42,availability:'readbackRequired'}),text.accountVoteUnresolved);
  assert.equal(accountVoteAvailabilityLabel({sessionGeneration:7,postId:42,availability:'contractPending'}),text.viewerWritePending);
  assert.equal(accountVoteAvailability({sessionGeneration:7,postId:9007199254740992,availability:'controlledOnly'},7,9007199254740992),null);
});

test('启动范围缺失或越界时不开放写回，忽略回执中的无关字段', () => {
  assert.deepEqual(accountVoteScope({postId:1270384,targets:[0,3],privateRaw:'discard'}),{postId:1270384,targets:[0,3]});
  assert.deepEqual(accountVoteScope({postId:42,targets:[0,1,2,3]},42),{postId:42,targets:[0,1,2,3]});
  assert.deepEqual(accountVoteScope({postId:42,targets:[0,1,2]},42),{postId:42,targets:[0,1,2]});
  assert.deepEqual(accountVoteScope({postId:42,targets:[0,3]},42),{postId:42,targets:[0,3]});
  for(const selected of [43,0,9007199254740992,NaN]) assert.equal(accountVoteScope({postId:42,targets:[0,3]},selected),null);
  for (const value of [null, {}, {postId:0,targets:[0,3]}, {postId:9007199254740992,targets:[0,3]},
    {postId:42,targets:[0,2,3]}, {postId:42,targets:[3,0]}, {postId:42,targets:[false,3]}, {postId:'42',targets:[0,3]}]) {
    assert.equal(accountVoteScope(value),null);
  }
});

test('评分审阅绑定会话、代次、图片、目标和有限权威基准，不保留额外字段', () => {
  for (const base of [0,1,2,3]) for (const target of [0,1,2,3].filter(n=>n!==base)) {
    const valid={sessionGeneration:7,reviewId:9,postId:42,baseVote:base,targetVote:target,username:'synthetic'};
    assert.deepEqual(accountVoteReview({...valid,privateRaw:'discard'},7,9,42,target),valid);
    assert.equal(accountVoteReview(valid,8,9,42,target),null);
    assert.equal(accountVoteReview(valid,7,10,42,target),null);
    assert.equal(accountVoteReview(valid,7,9,43,target),null);
    assert.equal(accountVoteReview({...valid,baseVote:-1},7,9,42,target),null);
    assert.equal(accountVoteReview({...valid,baseVote:4},7,9,42,target),null);
    assert.equal(accountVoteReview({...valid,baseVote:target},7,9,42,target),null);
  }
  assert.equal(accountVoteReview({sessionGeneration:7,reviewId:9,postId:42,baseVote:3,targetVote:4,username:'synthetic'},7,9,42,4),null);
  for(const value of [null,{},[],{sessionGeneration:7,reviewId:9,postId:42,baseVote:0,targetVote:3,username:'private\nraw'}])assert.equal(accountVoteReview(value,7,9,42,3),null);
});
test('发送回执不符或未知状态不发布已同步，不回显远端正文', () => {
  for(const outcome of ['confirmed','conflict','unknown','retryRequired']){
    const valid={sessionGeneration:7,operationId:8,postId:42,outcome};
    assert.deepEqual(accountVoteReceipt({...valid,privateRaw:'discard'},7,42),valid);
    assert.equal(accountVoteReceipt(valid,8,42),null);
    assert.equal(accountVoteReceipt(valid,7,43),null);
    assert.equal(accountVoteReceipt({...valid,operationId:0},7,42),null);
  }
  assert.equal(accountVoteReceipt({sessionGeneration:7,operationId:8,postId:42,outcome:'sent'},7,42),null);
  assert.equal(accountVoteError({code:'vote_review_expired',message:'private'}),text.accountVoteExpired);
  assert.equal(accountVoteError({code:'sync_unresolved',message:'private'}),text.accountVoteUnresolved);
  assert.equal(accountVoteError({code:'vote_base_scope_denied',message:'private'}),text.accountVoteBaseScope);
});
