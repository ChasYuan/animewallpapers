// ANIMEWALLPAPER_ACCOUNT_VIEWER_SELECTION_V1：仅合成账号／离线图片，不访问源站。
// ANIMEWALLPAPER_VIEWER_ACCOUNT_SCORE_V1：主动单图只读、前后账号范围、取消与切图隔离。
// ANIMEWALLPAPER_VIEWER_WRITE_AVAILABILITY_V1：普通能力关闭、错误／旧会话与能力迟到不生成发送入口。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const open = id => document.querySelector(`[data-account-post-id="${id}"] [data-action="open-account-post"]`);
  const assert = value => { if (!value) throw new Error('account-viewer-assertion'); };
  const wait = async condition => {
    const deadline = performance.now() + 15000;
    while (!await condition()) { if (performance.now() > deadline) throw new Error('account-viewer-timeout'); await pause(25); }
  };
  const history = () => invoke('get_view_history', {query:{site:'yandere',rating:'all',before:null,limit:24}});
  const configure = failure => invoke('configure_verification_smoke', {outcome:'highestScoreConfirmed',failure,delayed:false});
  const first = 1270237, second = 1270235;
  let stage = 'account-viewer-ready', passed = false, decoded = 0, scoreChecks = 0;
  try {
    await wait(() => action('account-collections') && !action('account-collections').disabled);
    assert(document.visibilityState === 'visible');
    action('account-collections').click();
    await wait(() => open(first) && open(second));
    await invoke('resize_layout_smoke',{width:400,height:500});
    stage = 'account-viewer-loading-selection';
    open(first).focus(); open(first).click();
    await wait(() => action('cancel-reopen'));
    await wait(() => document.activeElement===action('cancel-reopen'));
    const panel=document.querySelector('.account-read'),cancelBounds=action('cancel-reopen').getBoundingClientRect(),panelBounds=panel.getBoundingClientRect();
    assert(cancelBounds.top>=panelBounds.top&&cancelBounds.bottom<=panelBounds.bottom);
    const blocked = open(first).disabled && open(second).disabled;
    open(second).click();
    await wait(() => document.querySelector('.image-viewer img[data-decoded="true"]'));
    decoded++;
    assert(document.querySelector('.image-viewer img').alt === `yandere #${first}`);
    await wait(async () => (await history()).items.length === 1);
    if (!blocked) throw new Error('account-viewer-stale-selection');
    const scoreResult=()=>document.querySelector('[data-status="viewer-account-result"]');
    const scoreError=()=>document.querySelector('[data-status="viewer-account-error"]');
    const writeAvailability=()=>document.querySelector('[data-status="viewer-account-write-availability"]');
    const scoreIdle=()=>action('read-viewer-account-score')&&!action('read-viewer-account-score').disabled;
    const scoreControl=(outcome='highestScoreConfirmed',failure=false,delayed=false,fault=null)=>invoke('configure_verification_smoke',{outcome,failure,delayed,fault});
    const readScore=async()=>{document.querySelector('[data-viewer-account-score]').open=true;action('read-viewer-account-score').focus();action('read-viewer-account-score').click();await pause(0);await wait(scoreIdle);};
    for(const [outcome,score] of [['highestScoreConfirmed','3'],['lowerScoreObserved','2'],['noVoteEvidence','—'],['postUnavailable','—']]){
      stage='viewer-score-'+outcome;await scoreControl(outcome);await readScore();
      assert(scoreResult()?.textContent.includes('synthetic_user')&&scoreResult()?.textContent.includes('#'+first)&&scoreResult()?.textContent.includes('个人评分 '+score)&&!scoreError());
      assert(writeAvailability()?.textContent.includes('可审阅当前图片的0／3评分')&&!action('confirm-account-vote'));
      if(outcome==='noVoteEvidence')assert(document.querySelector('[data-status="viewer-account-observation"]').textContent.includes('不能据此判断为0分'));
      scoreChecks++;
    }
    stage='viewer-write-availability-input';
    for(const query of [{site:'yandere',sessionGeneration:2,postId:first},{site:'yandere',sessionGeneration:1,postId:first,targetVote:3}]){
      let rejected=false;try{await invoke('get_account_vote_availability',{query});}catch{rejected=true;}
      assert(rejected);scoreChecks++;
    }
    const availability=await invoke('get_account_vote_availability',{query:{site:'yandere',sessionGeneration:1,postId:first}});
    assert(availability.availability==='ready'&&availability.postId===first&&availability.sessionGeneration===1
      &&!('reviewId' in availability)&&!('targets' in availability));scoreChecks++;
    for(const fault of ['wrongAvailabilitySession','failedAvailability']){
      stage='viewer-write-'+fault;await scoreControl('highestScoreConfirmed',false,false,fault);await readScore();
      assert(scoreResult()&&!scoreError()&&writeAvailability()?.textContent.includes('尚未核对当前图片的修改能力')
        &&!document.querySelector('.image-viewer').textContent.includes('synthetic_private_availability')&&!action('confirm-account-vote'));
      scoreChecks++;
    }
    stage='viewer-write-cancel-late';await scoreControl('highestScoreConfirmed',false,false,'delayedAvailability');
    action('read-viewer-account-score').click();await wait(()=>action('cancel-viewer-account-score'));await pause(120);
    action('cancel-viewer-account-score').click();await wait(scoreIdle);await pause(650);
    assert(!scoreResult()&&!writeAvailability()&&!action('confirm-account-vote'));scoreChecks++;
    for(const fault of ['disconnectedStatus','busyStatus']){
      stage='viewer-score-'+fault;await scoreControl('highestScoreConfirmed',false,false,fault);await readScore();
      assert(scoreError()&&!scoreResult());scoreChecks++;
    }
    stage='viewer-score-failure';await scoreControl('highestScoreConfirmed',true);await readScore();
    assert(scoreError()&&!scoreResult()&&!document.querySelector('.image-viewer').textContent.includes('synthetic_private_sample_body'));scoreChecks++;
    for(const fault of ['wrongSession','wrongPost','changedStatusAfterProbe']){
      stage='viewer-score-'+fault;await scoreControl('highestScoreConfirmed',false,false,fault);await readScore();
      assert(scoreError()?.textContent.includes('本次回执或账号会话已变化')&&!scoreResult());scoreChecks++;
    }
    stage='viewer-score-cancel';await scoreControl('highestScoreConfirmed',false,true);
    action('read-viewer-account-score').click();await wait(()=>action('cancel-viewer-account-score'));action('cancel-viewer-account-score').click();await wait(scoreIdle);await pause(650);
    assert(!scoreResult()&&document.querySelector('[data-status="viewer-account-notice"]').textContent.includes('未发起评分修改'));scoreChecks++;
    stage='viewer-score-preserve-focus';await scoreControl('lowerScoreObserved',false,true);
    action('read-viewer-account-score').focus();action('read-viewer-account-score').click();await wait(()=>action('cancel-viewer-account-score'));action('close-viewer').focus();await wait(scoreIdle);await pause(80);
    assert(scoreResult()&&document.activeElement===action('close-viewer'));scoreChecks++;
    stage='viewer-score-narrow';await invoke('resize_layout_smoke',{width:400,height:500});await pause(100);
    assert(document.querySelector('.image-viewer').scrollWidth<=document.querySelector('.image-viewer').clientWidth+1);
    await invoke('resize_layout_smoke',{width:640,height:600});
    stage='viewer-score-close-late';await scoreControl('highestScoreConfirmed',false,true);
    action('read-viewer-account-score').click();await wait(()=>action('cancel-viewer-account-score'));
    action('close-viewer').click();
    await wait(() => !document.querySelector('.image-viewer') && !open(second).disabled);
    assert(document.activeElement === open(first));
    stage = 'account-viewer-next-selection';
    open(second).focus(); open(second).click();
    await wait(() => document.querySelector('.image-viewer img[data-decoded="true"]'));
    decoded++;
    assert(document.querySelector('.image-viewer img').alt === `yandere #${second}`);
    await pause(650);assert(!scoreResult()&&!scoreError());scoreChecks++;
    await wait(async () => (await history()).items.length === 2);
    action('close-viewer').click();
    await wait(() => !document.querySelector('.image-viewer') && !open(first).disabled);
    assert(document.activeElement === open(second));
    const before = JSON.stringify(await history());
    stage = 'account-viewer-cancel-late';
    open(first).focus(); open(first).click(); await wait(() => action('cancel-reopen'));
    action('cancel-reopen').focus(); action('cancel-reopen').click();
    await pause(600);
    assert(!document.querySelector('.image-viewer') && !action('cancel-reopen') && !open(second).disabled);
    assert(document.activeElement === open(first));
    assert(JSON.stringify(await history()) === before);
    stage = 'account-viewer-error-selection';
    await configure(true); open(first).focus();open(first).click();await wait(()=>action('cancel-reopen'));action('close-account-read').focus();
    await wait(() => action('retry-reopen'));
    stage='account-viewer-error-preserve-focus';
    await pause(80);assert(document.activeElement===action('close-account-read'));
    assert(open(first).disabled && open(second).disabled);
    open(second).click(); await pause(50);
    assert(!document.querySelector('.image-viewer'));
    await configure(false); action('retry-reopen').click();
    await wait(() => document.querySelector('.image-viewer img[data-decoded="true"]'));
    decoded++;
    assert(document.querySelector('.image-viewer img').alt === `yandere #${first}`);
    action('close-viewer').click();
    await wait(() => !document.querySelector('.image-viewer'));
    action('close-account-read').click(); await wait(() => !document.querySelector('.account-read'));
    assert(scoreChecks===19);stage = 'account-viewer-selection-complete'; passed = true;
  } catch (error) {
    if (['account-viewer-assertion','account-viewer-timeout','account-viewer-stale-selection'].includes(error?.message)) stage += '-' + error.message;
  }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:2,decoded,stage,alert:JSON.stringify({scoreChecks}),connection:'synthetic-account-offline-lookup'}});
})();
