// 仅独立XDG的smoke观察；生产start_recovery仍使用原24条分页／250ms／单许可。
(async () => {
  const count = __RECOVERY_COUNT__, init = __RECOVERY_INIT__;
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = value => { if (!value) throw new Error('scale_assertion'); };
  const wait = async fn => { const end=Date.now()+10000; while(Date.now()<end) { if(await fn()) return; await pause(25); } throw new Error('scale_ui_timeout'); };
  let passed=false,stage='download-recovery-scale-ready',frame;
  const origin=performance.now(), samples=[],operations=[],framesMs=[];
  let visible=true, lastFrame=-100;
  const animate = now => {
    visible &&= document.visibilityState==='visible';
    if(now-lastFrame>=90 && framesMs.length<4000) { framesMs.push(now-origin);lastFrame=now; }
    frame=requestAnimationFrame(animate);
  };
  const status = async () => {
    const current=await invoke('get_download_recovery');
    samples.push({atMs:performance.now()-origin,...current});return current;
  };
  const measure = async (name,action) => {
    const running=(await invoke('get_download_recovery')).running;
    const start=performance.now();const result=await action();
    operations.push({name,elapsedMs:performance.now()-start,duringRecovery:running});return result;
  };
  try {
    await wait(()=>button('downloads')&&!button('downloads').disabled);
    assert(document.visibilityState==='visible' && [100,1000].includes(count));
    if(init) {
      assert((await invoke('get_download_tasks',{before:null})).items.length===0);
      await invoke('finish_smoke',{report:{passed:true,mode:'offline',posts:0,decoded:0,stage:'download-recovery-scale-init-complete',alert:'',connection:'isolated-no-network'}});return;
    }
    requestAnimationFrame(animate);
    const first=await status();assert(first.running && first.checked<count/2);
    stage='download-recovery-scale-manual';
    const verified=await measure('verify',()=>invoke('verify_download',{taskId:1}));
    assert(verified.state==='completed'&&!verified.needsVerification);
    await measure('ui-review',async()=>{
      button('downloads').click();
      await wait(()=>button('review-download-history')&&!button('review-download-history').disabled);
      button('review-download-history').click();
      await wait(()=>document.querySelector('[data-status="download-history-review"]'));
      assert(document.querySelectorAll('[data-history-review-id]').length>=1);
    });
    await measure('ui-cancel',async()=>{
      button('cancel-clear-download-history').click();
      await wait(()=>!document.querySelector('[data-status="download-history-review"]'));
      await wait(()=>button('review-download-history')&&!button('review-download-history').disabled);
      button('close-downloads').click();
      await wait(()=>!document.querySelector('.download-panel[open]'));
    });
    stage='download-recovery-scale-scanning';
    let tick=0;
    const end=Date.now()+count*300+15000;
    while(Date.now()<end) {
      const current=await status();
      if(!current.running)break;
      if(tick%5===0) {
        const page=await measure('page',()=>invoke('get_download_tasks',{before:count-24}));
        assert(page.items.length===24 && page.nextBefore!==null);
      }
      if(tick%10===0) {
        const review=await measure('review',()=>invoke('review_download_history',{before:null}));
        assert(review.items.length>0 && review.items.length<=24 && review.reviewId);
        await measure('cancel-review',()=>invoke('cancel_download_history_review',{reviewId:review.reviewId}));
      }
      assert(samples.length<360 && operations.length<250);
      tick++;await pause(1000);
    }
    const final=samples.at(-1);
    assert(!final.running&&!final.incomplete && final.checked===count-1 && final.verified===count-1 && final.failed===0 && final.missing===0 && final.skipped===0);
    stage='download-recovery-scale-final';
    const ids=new Set();let before=null;
    do {
      const page=await invoke('get_download_tasks',{before});
      assert(page.items.length>0 && page.items.length<=24);
      for(const task of page.items) {assert(!ids.has(task.taskId)&&task.state==='completed'&&!task.needsVerification&&!task.errorCode);ids.add(task.taskId);}
      before=page.nextBefore;
    }while(before!==null && ids.size<=count);
    assert(ids.size===count && (await invoke('get_download_activity')).length===0);
    assert(visible && document.visibilityState==='visible');
    passed=true;stage='download-recovery-scale-complete';
  } catch (_) { passed=false; }
  cancelAnimationFrame(frame);
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'isolated-production-recovery-no-network',recoveryScale:{count,samples,operations,framesMs,visible}}});
})();
