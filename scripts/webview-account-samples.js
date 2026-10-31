// ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1：真实IPC／合成只读观测，普通构建不注入。
(async()=>{
  const invoke=window.__TAURI_INTERNALS__.invoke,pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async fn=>{const end=Date.now()+15000;while(!await fn()){if(Date.now()>end)throw new Error('sample_ui_timeout');await pause(30);}};
  const assert=value=>{if(!value)throw new Error('sample_ui_assertion');};
  const button=action=>document.querySelector(`[data-action="${action}"]`),panel=()=>document.querySelector('.account-read');
  const input=()=>document.querySelector('[data-setting="account-sample-id"]'),result=()=>document.querySelector('[data-status="account-sample"]');
  const configure=(outcome,failure=false,delayed=false)=>invoke('configure_verification_smoke',{outcome,failure,delayed});
  const type=value=>{input().value=value;input().dispatchEvent(new Event('input',{bubbles:true}));};
  let attempts=0,writeChecks=0,passed=false,stage='samples-start',diagnostic='';
  const submit=()=>{attempts++;input().closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));};
  const open=async()=>{
    button('account-collections').click();await wait(()=>input()&&!button('probe-account-post').disabled);
    const details=document.querySelector('[data-account-samples]');if(!details.open)details.querySelector('summary').click();
  };
  try{
    await wait(()=>button('account-collections')&&!button('account-collections').disabled);await open();
    await invoke('resize_layout_smoke',{width:640,height:600});await pause(300);
    input().scrollIntoView({block:'center'});await new Promise(requestAnimationFrame);
    const rect=input().getBoundingClientRect();assert(rect.width>0&&rect.left>=0&&rect.right<=innerWidth+1&&panel().scrollWidth<=panel().clientWidth+1);
    await wait(()=>panel()?.querySelector('[data-account-post-id="1000"]'));
    const mirror=panel().querySelector('[data-account-post-id="1000"]').textContent;
    // ANIMEWALLPAPER_UNVOTED_PROBE_V1：固定目标及全部对照，错误／迟到回执不更新镜像。
    const unvotedResult=()=>document.querySelector('[data-status="account-unvoted"]');
    const unvotedError=()=>document.querySelector('[data-status="account-unvoted-error"]');
    const unvotedControl=control=>invoke('configure_unvoted_smoke',{control});
    let unvotedChecks=0;
    stage='unvoted-consistent';
    type('1270384');await unvotedControl('consistent');button('probe-account-unvoted').click();
    await wait(()=>unvotedResult()&&!button('probe-account-post').disabled);
    assert(unvotedResult().textContent.includes('#1270384')&&unvotedResult().textContent.includes('未确认0分')&&unvotedResult().textContent.includes('没有更新镜像'));
    assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);unvotedChecks++;
    stage='unvoted-type-change';type('665115');await wait(()=>!unvotedResult());type('1270384');
    for(const control of ['wrongSession','wrongPost','wrongQuery','invalidReport','failure']){
      stage='unvoted-'+control;await unvotedControl(control);button('probe-account-unvoted').click();await pause(0);
      await wait(()=>unvotedError()&&!button('probe-account-post').disabled);
      assert(!unvotedResult()&&!panel().textContent.includes('synthetic_private_unvoted_body'));
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);unvotedChecks++;
    }
    stage='unvoted-cancel';await unvotedControl('delayed');button('probe-account-unvoted').click();
    await wait(()=>button('cancel-account-read'));button('cancel-account-read').click();
    await wait(()=>!button('probe-account-post').disabled);await pause(650);
    assert(!unvotedResult()&&!unvotedError());unvotedChecks++;
    stage='unvoted-close';button('probe-account-unvoted').click();await wait(()=>button('cancel-account-read'));
    button('close-account-read').click();await wait(()=>!panel());await open();await pause(650);
    assert(input().value===''&&!unvotedResult()&&!unvotedError());unvotedChecks++;
    assert(unvotedChecks===8);
    // ANIMEWALLPAPER_ACCOUNT_PAGINATION_V2：绑定评分3查询，拒绝旧fav统计。
    stage='pagination-ui';
    document.querySelector('[data-account-pagination]').open=true;
    let paginationChecks=0;
    const pages=()=>document.querySelector('[data-status="account-pagination"]');
    const pageError=()=>document.querySelector('[data-status="account-pagination-error"]');
    const pageControl=control=>invoke('configure_pagination_smoke',{control});
    for(const [control,expected] of [['fullWindow','24 / 24 / 24'],['shortPage','24 / 2'],['empty','各页条数：0']]){
      stage='pagination-'+control;await pageControl(control);button('probe-account-pagination').click();
      await pause(0);
      await wait(()=>pages()&&!button('probe-account-pagination').disabled);
      assert(pages().textContent.includes(expected)&&!pageError());
      assert(pages().textContent.includes(control==='fullWindow'?'三页检查窗口上限':'本次读到短页'));
      if(control==='empty'||control==='unknownVotes')assert(pages().textContent.includes('观测到的个人评分：—'));
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);paginationChecks++;
    }
    for(const control of ['wrongSession','wrongQuery','invalidReport','unknownVotes','failure']){
      stage='pagination-'+control;await pageControl(control);button('probe-account-pagination').click();
      await pause(0);
      await wait(()=>pageError()&&!button('probe-account-pagination').disabled);
      assert(!pages()&&!panel().textContent.includes('synthetic_private_pagination_body'));
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);paginationChecks++;
    }
    stage='pagination-cancel-late';await pageControl('delayed');button('probe-account-pagination').click();
    await wait(()=>button('cancel-account-read'));button('cancel-account-read').click();
    await wait(()=>!button('probe-account-pagination').disabled);await pause(650);
    assert(!pages()&&!pageError()&&panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);paginationChecks++;
    stage='pagination-close-late';button('probe-account-pagination').click();await wait(()=>button('cancel-account-read'));
    button('close-account-read').click();await wait(()=>!panel());await open();await pause(650);
    assert(!pages()&&!pageError()&&input().value==='');paginationChecks++;
    assert(paginationChecks===10);
    // ANIMEWALLPAPER_ACCOUNT_CONTINUATION_V2：显式续读及未知回执后只读恢复。
    const reopen=async()=>{button('close-account-read').click();await wait(()=>!panel());await open();};
    for(const control of ['ready','completeNext','failure','lostReceipt','delayed']){
      stage='continuation-'+control;
      await invoke('configure_continuation_smoke',{control});await reopen();
      await wait(()=>button('continue-account-mirror')&&!button('continue-account-mirror').disabled);
      button('continue-account-mirror').click();await pause(0);
      if(control==='delayed'){
        await wait(()=>button('cancel-account-read'));button('cancel-account-read').click();
        await pause(650);await wait(()=>!button('cancel-account-read'));
        assert(!button('continue-account-mirror'));
      }else{
        await wait(()=>!button('cancel-account-read'));
        if(control==='completeNext'||control==='failure')assert(!button('continue-account-mirror'));
        else assert(button('continue-account-mirror'));
        assert(!panel().textContent.includes('synthetic_private_continuation_body'));
        if(control==='ready'||control==='lostReceipt')assert(panel().textContent.includes('96'));
      }
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);
    }
    stage='continuation-close';
    await invoke('configure_continuation_smoke',{control:'delayed'});await reopen();
    await wait(()=>button('continue-account-mirror')&&!button('continue-account-mirror').disabled);
    button('continue-account-mirror').click();await wait(()=>button('cancel-account-read'));
    button('close-account-read').click();await wait(()=>!panel());await pause(650);await open();
    assert(!button('continue-account-mirror'));
    // ANIMEWALLPAPER_ACCOUNT_CONTINUOUS_V1 ANIMEWALLPAPER_ACCOUNT_CONTINUOUS_CAPACITY_V1：明确启动及容量／页数停止。
    let continuousChecks=0;
    const running=()=>document.querySelector('[data-status="account-continuous-reading"]');
    const progress=()=>document.querySelector('[data-status="account-read-progress"]');
    for(const control of ['ready','failure','lostReceipt','capacity','pageLimit']){
      stage='continuous-'+control;await invoke('configure_continuation_smoke',{control});await reopen();
      button('continuous-account-mirror').click();await pause(0);
      await wait(()=>!running()&&!button('reload-account-mirror').disabled);
      if(control==='ready'){
        assert(progress().textContent.includes('98')&&!button('continue-account-mirror'));
        stage='continuous-restart-from-first';
        button('continuous-account-mirror').click();await wait(()=>running()&&progress().textContent.includes('48'));
        await wait(()=>!running()&&!button('reload-account-mirror').disabled);
        assert(progress().textContent.includes('98')&&!button('continue-account-mirror'));continuousChecks++;
      }
      else if(control==='pageLimit'){
        assert(progress().textContent.includes('24000')&&progress().textContent.includes('仍未确认完整集合')&&!button('continue-account-mirror'));
      }else {
        const seen=control==='lostReceipt'?'96':'48';assert(progress().textContent.includes(seen));
        await pause(1200);assert(progress().textContent.includes(seen)&&!running());
        const alert=panel().querySelector('[data-status="account-read-error"]'),rect=alert?.getBoundingClientRect(),bounds=panel().getBoundingClientRect();
        assert(alert&&document.activeElement===alert&&rect.top>=bounds.top&&rect.bottom<=document.querySelector('[data-account-pagination-footer]').getBoundingClientRect().top);
        if(control==='capacity')assert(alert.textContent.includes('本地镜像容量上限')&&alert.textContent.includes('本页未提交'));
      }
      assert(!panel().textContent.includes('synthetic_private_continuation_body'));continuousChecks++;
    }
    stage='continuous-between-batches-stop';await invoke('configure_continuation_smoke',{control:'ready'});await reopen();
    await invoke('resize_layout_smoke',{width:400,height:500});await pause(150);
    button('continuous-account-mirror').click();await wait(()=>running()&&progress().textContent.includes('96'));
    const stop=button('cancel-account-read'),stopRect=stop.getBoundingClientRect(),footer=document.querySelector('[data-account-pagination-footer]');
    assert(footer.contains(stop)&&stopRect.top>=panel().getBoundingClientRect().top&&stopRect.bottom<=innerHeight&&stopRect.left>=0&&stopRect.right<=innerWidth&&panel().scrollWidth<=panel().clientWidth+1);
    stop.focus();stop.click();await wait(()=>!running()&&!button('reload-account-mirror').disabled);await pause(1200);
    assert(progress().textContent.includes('96')&&button('continue-account-mirror')&&document.activeElement===button('continuous-account-mirror'));continuousChecks++;
    await invoke('resize_layout_smoke',{width:640,height:600});await pause(150);
    stage='continuous-close-between-batches';await invoke('configure_continuation_smoke',{control:'ready'});await reopen();
    button('continuous-account-mirror').click();await wait(()=>running()&&progress().textContent.includes('96'));
    button('close-account-read').click();await wait(()=>!panel());await pause(1200);await open();
    assert(progress().textContent.includes('96')&&!running());continuousChecks++;
    stage='continuous-cancel-in-flight';await invoke('configure_continuation_smoke',{control:'delayed'});await reopen();
    button('continuous-account-mirror').click();await wait(()=>running()&&button('cancel-account-read'));
    button('cancel-account-read').click();await wait(()=>!running()&&!button('reload-account-mirror').disabled);await pause(700);
    assert(progress().textContent.includes('48')&&!button('continue-account-mirror'));continuousChecks++;
    assert(continuousChecks===9);
    await invoke('configure_continuation_smoke',{control:'disabled'});await reopen();
    // ANIMEWALLPAPER_ACCOUNT_WRITE_UI_V1：只走合成写回IPC，普通E与正常关闭开关不显示。
    if(document.querySelector('[data-account-vote]')){
      const configureWrite=control=>invoke('configure_account_vote_smoke',{control});
      const voteReview=()=>document.querySelector('[data-status="account-vote-review"]');
      const voteResult=()=>document.querySelector('[data-status="account-vote-result"]');
      const voteUnknown=()=>document.querySelector('[data-status="account-vote-unconfirmed"]');
      const voteError=()=>document.querySelector('[data-status="account-vote-error"]');
      const voteInput=(name,value)=>{const field=document.querySelector(`[data-setting="${name}"]`);field.value=value;field.dispatchEvent(new Event(name==='vote-target'?'change':'input',{bubbles:true}));return field;};
      const reviewWrite=async(target='3')=>{
        document.querySelector('[data-account-vote]').open=true;voteInput('vote-post-id','1000');voteInput('vote-target',target);
        button('review-account-vote').click();await pause(0);await wait(()=>!button('review-account-vote').disabled);
      };
      const confirmWrite=async()=>{voteInput('vote-confirm-id','1000');await wait(()=>button('confirm-account-vote')&&!button('confirm-account-vote').disabled);button('confirm-account-vote').click();};
      const settledWrite=async()=>{await pause(0);await wait(()=>!button('review-account-vote').disabled);};
      stage='write-startup-scope';await wait(()=>!button('review-account-vote').disabled);
      assert(document.querySelector('[data-setting="vote-post-id"]').readOnly&&document.querySelector('[data-setting="vote-post-id"]').value==='1000');
      assert([...document.querySelector('[data-setting="vote-target"]').options].map(o=>o.value).join(',')==='3,0');
      writeChecks++;
      for(const control of ['wrongScope','scopeUnavailable']){
        stage='write-'+control;await configureWrite(control);button('close-account-read').click();await wait(()=>!panel());await open();
        await wait(()=>document.querySelector('[data-status="account-vote-scope-error"]'));
        assert(button('review-account-vote').disabled&&!voteReview()&&!panel().textContent.includes('synthetic_private_write_scope'));
        await configureWrite('normal');button('retry-account-vote-scope').click();await wait(()=>!button('review-account-vote').disabled);
        assert(document.querySelector('[data-setting="vote-post-id"]').value==='1000'&&(await configureWrite('normal')).sent===0);writeChecks++;
      }
      for(const control of ['delayedReview','delayedReviewCancelReceipt']){
        stage='write-review-cancel-'+control;await configureWrite('reset');await configureWrite(control);
        document.querySelector('[data-account-vote]').open=true;voteInput('vote-target','3');button('review-account-vote').focus();button('review-account-vote').click();
        await wait(()=>button('cancel-account-vote'));
        assert(document.querySelector('[data-status="account-vote-pending"]').textContent.includes('只读核对')&&button('cancel-account-vote').textContent==='停止读取');
        button('cancel-account-vote').focus();button('cancel-account-vote').click();await settledWrite();await pause(650);
        assert(!voteReview()&&!voteUnknown()&&!voteResult()&&(await configureWrite('normal')).sent===0&&!panel().textContent.includes('synthetic_private_vote_review_cancel'));
        if(control==='delayedReviewCancelReceipt')assert(voteError()?.textContent.includes('未发起评分修改')&&!button('open-vote-sync-history'));
        else assert(!voteError());
        writeChecks++;
      }
      for(const control of ['baseTwo','wrongBaseReview']){
        stage='write-unrestorable-base-'+control;await configureWrite('reset');await configureWrite(control);await reviewWrite();
        assert(voteError()?.textContent.includes('可恢复的0／3范围')&&!voteReview()&&!voteUnknown()&&!button('confirm-account-vote')&&(await configureWrite('normal')).sent===0);writeChecks++;
      }
      stage='write-review';await configureWrite('reset');await reviewWrite();
      await wait(()=>document.activeElement===document.querySelector('[data-setting="vote-confirm-id"]'));
      assert(voteReview()?.textContent.includes('1000')&&button('confirm-account-vote').disabled);voteInput('vote-confirm-id','999');assert(button('confirm-account-vote').disabled);writeChecks++;
      stage='write-confirm-composition';const field=voteInput('vote-confirm-id','1000');field.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
      field.closest('form').dispatchEvent(new SubmitEvent('submit',{bubbles:true,cancelable:true,submitter:button('confirm-account-vote')}));await pause(60);
      assert(voteReview()&&(await configureWrite('normal')).sent===0);field.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));writeChecks++;
      stage='write-confirm';await confirmWrite();await settledWrite();assert(voteResult()&&!voteReview()&&!voteUnknown());
      await wait(()=>document.activeElement===voteResult());
      let stats=await configureWrite('normal');assert(stats.sent===1&&stats.score===3);writeChecks++;
      stage='write-open-own-history';button('open-vote-sync-history').focus();button('open-vote-sync-history').click();
      await wait(()=>document.querySelector('.sync-history [data-sync-operation-id="77"]'));
      const ownRecord=document.querySelector('.sync-history [data-sync-operation-id="77"]');
      await wait(()=>document.activeElement===ownRecord);
      assert(ownRecord.textContent.includes('#1000')&&ownRecord.dataset.syncHighlight==='true'&&!ownRecord.querySelector('[data-action="inspect-sync-operation"]'));
      assert(document.querySelector('[data-status="sync-history-result-context"]').textContent.includes('本次提交记录')&&(await configureWrite('normal')).sent===1);
      button('close-sync-history').click();await wait(()=>!document.querySelector('.sync-history'));await wait(()=>document.activeElement===button('open-vote-sync-history'));writeChecks++;
      stage='write-restore';await reviewWrite('0');assert(voteReview());await confirmWrite();await settledWrite();stats=await configureWrite('normal');assert(stats.sent===2&&stats.score===0&&!voteUnknown());writeChecks++;
      for(const control of ['wrongHistory','missingHistory']){
        stage='write-history-'+control;await configureWrite('reset');await configureWrite(control);await reviewWrite();await confirmWrite();await settledWrite();
        button('open-vote-sync-history').focus();button('open-vote-sync-history').click();
        await wait(()=>document.querySelector('.sync-history')&&!button('refresh-sync-history').disabled);
        assert(document.querySelectorAll('.sync-history [data-sync-operation-id]').length===0&&(await configureWrite('normal')).sent===1);
        if(control==='wrongHistory'){
          const failure=document.querySelector('[data-status="sync-history-error"]');assert(failure);await wait(()=>document.activeElement===failure);
        }else assert(document.querySelector('[data-status="sync-history-result-context"]').textContent.includes('不存在'));
        button('close-sync-history').click();await wait(()=>!document.querySelector('.sync-history'));await wait(()=>document.activeElement===button('open-vote-sync-history'));writeChecks++;
      }
      for(const control of ['wrongReview','unknownRead']){
        stage='write-'+control;await configureWrite(control);await reviewWrite();assert(voteError()&&!voteReview()&&!voteResult()&&!panel().textContent.includes('synthetic_private_write_body'));writeChecks++;
        await wait(()=>document.activeElement===voteError());
      }
      for(const control of ['wrongReceipt','lostReceipt']){
        stage='write-'+control;await configureWrite('reset');await configureWrite(control);await reviewWrite();await confirmWrite();await settledWrite();
        assert(voteError()&&voteUnknown()&&!voteReview()&&!voteResult());stats=await configureWrite('normal');assert(stats.sent===1&&stats.score===3);await pause(500);assert((await configureWrite('normal')).sent===1);writeChecks++;
        if(control==='lostReceipt'){
          stage='write-lost-receipt-pending-history';button('open-vote-sync-history').focus();button('open-vote-sync-history').click();
          await wait(()=>document.querySelector('.sync-history')&&!button('refresh-sync-history').disabled);
          assert(button('sync-unresolved-records').getAttribute('aria-pressed')==='true'&&document.querySelector('.sync-history [data-sync-operation-id="77"]')&&!button('review-clear-sync-history'));
          assert((await configureWrite('normal')).sent===1);
          button('close-sync-history').click();await wait(()=>!document.querySelector('.sync-history'));await wait(()=>document.activeElement===button('open-vote-sync-history'));writeChecks++;
        }
      }
      stage='write-cancel-in-flight';await configureWrite('reset');await configureWrite('delayed');await reviewWrite();await confirmWrite();await wait(()=>button('cancel-account-vote'));
      assert(document.querySelector('[data-status="account-vote-pending"]').textContent.includes('正在提交并核验')&&button('cancel-account-vote').textContent.includes('停止等待'));
      button('cancel-account-vote').click();await settledWrite();await pause(650);assert(!voteResult()&&voteUnknown()&&(await configureWrite('normal')).sent===1);writeChecks++;
      await wait(()=>document.activeElement===voteUnknown());
      stage='write-preserve-active-focus';await configureWrite('reset');await configureWrite('delayed');await reviewWrite();await confirmWrite();await wait(()=>button('cancel-account-vote'));
      button('close-account-read').focus();await settledWrite();await pause(80);
      assert(voteResult()&&document.activeElement===button('close-account-read')&&(await configureWrite('normal')).sent===1);writeChecks++;
      stage='write-close-in-flight';await configureWrite('reset');await configureWrite('delayed');await reviewWrite();await confirmWrite();await wait(()=>button('cancel-account-vote'));
      button('close-account-read').click();await wait(()=>!panel());await pause(650);await open();assert(!voteReview()&&!voteResult()&&!voteUnknown()&&(await configureWrite('normal')).sent===1);writeChecks++;
      assert(writeChecks===22);await configureWrite('reset');
    }
    for(const value of ['0','1e3','9007199254740993']){
      stage='samples-invalid';type(value);input().closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
      await wait(()=>document.querySelector('[data-status="account-sample-error"]'));assert(!result());
    }
    stage='samples-clear-previous-mirror-report';await configure('highestScoreConfirmed');button('verify-account-post').click();
    await wait(()=>document.querySelector('[data-status="account-verification"]')&&!button('probe-account-post').disabled);
    for(const [id,outcome,score,hint] of [
      ['1000','highestScoreConfirmed','3','没有更新镜像'],['665115','lowerScoreObserved','2','较低个人评分'],
      ['1001','lowerScoreObserved','1','较低个人评分'],['1270384','noVoteEvidence','—','不能据此判断0分'],['42','postUnavailable','—','无法区分隐藏']]){
      stage='samples-'+outcome+'-'+id;await configure(outcome);type(id);submit();
      await wait(()=>result()?.textContent.includes('#'+id)&&result()?.textContent.includes(hint)&&result()?.textContent.includes('个人评分 '+score)&&!button('probe-account-post').disabled);
      assert(result().textContent.includes('#'+id)&&result().textContent.includes('个人评分 '+score));
      assert(!document.querySelector('[data-status="account-verification"]'));
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);
    }
    stage='samples-failure';await configure('highestScoreConfirmed',true);type('665115');submit();
    await wait(()=>document.querySelector('[data-status="account-sample-error"]')&&!button('probe-account-post').disabled);
    assert(!result()&&!panel().textContent.includes('synthetic_private_sample_body'));
    assert(panel().querySelector('[data-status="account-read-connected"]')&&panel().querySelector('[data-account-post-id="1000"]').textContent===mirror);
    stage='samples-cancel';await configure('lowerScoreObserved',false,true);type('665115');submit();
    await wait(()=>button('cancel-account-read'));button('cancel-account-read').click();
    await wait(()=>!button('probe-account-post').disabled);await pause(650);assert(!result());
    stage='samples-close-late';await configure('noVoteEvidence',false,true);type('1270384');submit();
    await wait(()=>button('cancel-account-read'));button('close-account-read').click();await wait(()=>!panel());
    await open();await pause(650);assert(!result()&&input().value==='');
    stage='samples-switch';await configure('lowerScoreObserved');type('665115');submit();
    await wait(()=>result()&&!button('probe-account-post').disabled);
    button('switch-account-read').click();await wait(()=>!input());assert(!result());
    button('switch-account-read').click();await wait(input);assert(input().value===''&&!result());
    const site=document.querySelector('[data-setting="account-read-site"]');site.value='konachan';site.dispatchEvent(new Event('change',{bubbles:true}));
    await wait(()=>!input());site.value='yandere';site.dispatchEvent(new Event('change',{bubbles:true}));
    await wait(input);assert(input().value===''&&!result());
    stage='samples-logout';await configure('noVoteEvidence');type('1270384');submit();await wait(()=>result()&&!button('probe-account-post').disabled);
    button('disconnect-account-read').click();await wait(()=>button('connect-account-read'));assert(!input()&&!result());
    button('close-account-read').click();await wait(()=>!panel());
    assert(attempts===10&&(await invoke('preview_read_stats')).networkAttempts===0&&document.visibilityState==='visible');
    passed=true;stage='account-samples-complete';diagnostic=JSON.stringify({unvotedChecks,continuousChecks,writeChecks});
  }catch(error){
    if(['sample_ui_timeout','sample_ui_assertion'].includes(error?.message))stage+='-'+error.message;
    diagnostic=JSON.stringify({type:['Error','TypeError'].includes(error?.name)?error.name:'command-failed',paginationShown:!!document.querySelector('[data-status="account-pagination"]'),paginationError:!!document.querySelector('[data-status="account-pagination-error"]'),pageButtonDisabled:button('probe-account-pagination')?.disabled,voteReview:!!document.querySelector('[data-status="account-vote-review"]'),voteResult:!!document.querySelector('[data-status="account-vote-result"]'),voteError:document.querySelector('[data-status="account-vote-error"]')?.textContent,voteTarget:document.querySelector('[data-setting="vote-target"]')?.value,voteStats:document.querySelector('[data-account-vote]')?await invoke('configure_account_vote_smoke',{control:'normal'}):null});
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:attempts,decoded:0,stage,alert:diagnostic,connection:'sample-observations-synthetic-ipc-no-write'}});
})();
