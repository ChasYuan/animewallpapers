// 受控单图往返；只调用既有worker动作，不另做HTTP、数据库或自动重试。
async function runKonachanVoteTrial(call, {approved, postId, sessionGeneration, steps='3'}) {
  if(approved!==true||!['3','1-2'].includes(steps)||!Number.isSafeInteger(postId)||postId<1||!Number.isSafeInteger(sessionGeneration)||sessionGeneration<1||sessionGeneration>Number.MAX_SAFE_INTEGER-8)
    throw new Error('vote_trial_not_approved');
  const targets=steps==='1-2'?[1,2,0]:[3,0];
  const result={probe:'konachan_account_vote',site:'konachan',postId,expectedBase:0,target:targets[0],stage:'scope',kind:'probe_failed',
    firstOutcome:null,restoreOutcome:null,restoreRequired:false,operationIds:[]};
  if(steps==='1-2'){result.steps=steps;result.outcomes=[];}
  let generation=sessionGeneration+1;
  const query={site:'konachan',sessionGeneration,postId};
  const failure=code=>{throw {code};};
  async function submit(base,target,restoring) {
    result.stage=restoring?'review_restore':'review_target';
    const review=await call('review_account_vote',{query:{...query,targetVote:target},generation:generation++});
    if(review?.sessionGeneration!==sessionGeneration||review.postId!==postId||review.baseVote!==base
      ||review.targetVote!==target||review.reviewId!==generation-1)failure('trial_receipt');
    result.stage=restoring?'restore_original':'submit_target';
    result.restoreRequired=true;
    const receipt=await call('confirm_account_vote',{query:{site:'konachan',sessionGeneration,reviewId:review.reviewId,confirmedPostId:postId},generation:generation++});
    if(receipt?.sessionGeneration!==sessionGeneration||receipt.postId!==postId
      ||!(Number.isSafeInteger(receipt.operationId)&&receipt.operationId>0
        ||typeof receipt.operationId==='string'&&/^[1-9][0-9]{0,18}$/.test(receipt.operationId)))failure('trial_receipt');
    result.operationIds.push(receipt.operationId);
    if(restoring)result.restoreOutcome=receipt.outcome;else if(result.firstOutcome===null)result.firstOutcome=receipt.outcome;
    if(result.outcomes)result.outcomes.push({base,target,outcome:receipt.outcome});
    if(receipt.outcome!=='confirmed')failure('trial_unknown');
  }
  try {
    const scope=await call('get_account_vote_scope',{postId});
    if(scope?.postId!==postId||JSON.stringify(scope.targets)!==(steps==='1-2'?'[0,1,2]':'[0,3]'))failure('trial_scope');
    const caps=await call('get_capabilities');
    if(caps?.sites?.find(site=>site.site==='konachan')?.accountWrite!==true)failure('vote_unverified');
    const detail=await call('reopen_saved_post',{key:{site:'konachan',postId},mode:'live',connection:'api',generation:1});
    if(detail?.post?.site!=='konachan'||detail.post.postId!==postId||detail.post.contentRating!=='safe')failure('trial_scope');
    result.stage='read_base';
    const before=await call('probe_account_post',{query,generation:generation++});
    if(before?.sessionGeneration!==sessionGeneration||before.postId!==postId
      ||before.observation?.outcome!=='unvotedConfirmed'||before.observation.score!==0)failure('trial_base_scope');
    let base=0;
    for(const target of targets){await submit(base,target,target===0);base=target;}
    result.stage='done';result.kind='ready';result.restoreRequired=false;
  } catch(error) {
    const codes=new Set(['trial_scope','trial_base_scope','trial_receipt','trial_unknown','vote_unverified','vote_not_acknowledged','vote_scope_denied','vote_base_scope_denied',
      'challenge','access_restricted','rate_limited','network','load_timeout','cancelled','credentials_rejected',
      'identity_mismatch','login_required','sync_unresolved','contract','collection_changed','collection_session_unverified']);
    result.kind=codes.has(error?.code)?error.code:'probe_failed';
  }
  return result;
}
// 恢复只读核验：必须在当前账号看到原操作，不调用审阅或提交。
async function inspectKonachanVoteTrial(call,{postId,sessionGeneration}) {
  const query={site:'konachan',sessionGeneration,postId};
  const history=await call('get_account_sync_history',{query:{...query,confirmedOnly:false,unresolvedOnly:true}});
  const items=history?.page?.items;
  if(!Array.isArray(items)||items.length!==1||history.page.nextAfter!=null
    ||items[0].postId!==postId||items[0].baseVote!==0||items[0].targetVote!==1||items[0].state!=='unknown')throw {code:'trial_scope'};
  const inspected=await call('inspect_account_sync',{query:{site:'konachan',sessionGeneration,operationId:items[0].operationId},generation:sessionGeneration+1});
  const observation=inspected?.observation;
  if(inspected?.sessionGeneration!==sessionGeneration||inspected.operationId!==items[0].operationId
    ||!['highestScoreConfirmed','lowerScoreObserved','unvotedConfirmed'].includes(observation?.outcome)
    ||!Number.isInteger(observation.score)||observation.score<0||observation.score>3)throw {code:'trial_unknown'};
  return {probe:'konachan_vote_inspection',kind:'ready',site:'konachan',postId,score:observation.score,
    zeroConfirmed:observation.score===0&&observation.outcome==='unvotedConfirmed',
    operationId:items[0].operationId,inspectionOutcome:inspected.outcome,writeRequests:0};
}
module.exports={runKonachanVoteTrial,inspectKonachanVoteTrial};
