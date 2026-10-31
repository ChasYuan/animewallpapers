// ANIMEWALLPAPER_DOWNLOAD_HISTORY_CLEAR_REFRESH_V1：隔离smoke产物，零网络，图片文件独立核对。
// ANIMEWALLPAPER_DOWNLOAD_HISTORY_REVIEW_FOCUS_V1：审阅定位说明，确认保持明确操作，取消／结果定位。
(async () => {
  const mode = '__DOWNLOAD_HISTORY_MODE__';
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async fn => { const until=Date.now()+15000; while(Date.now()<until) { if(await fn()) return; await pause(50); } throw new Error('history_timeout'); };
  const assert = value => { if(!value) throw new Error('history_assertion'); };
  const rows = async () => (await invoke('get_download_tasks',{before:null})).items;
  const reviewed = () => [...document.querySelectorAll('[data-history-review-id]')].map(node=>Number(node.dataset.historyReviewId)).sort((a,b)=>a-b);
  const review = async () => {
    await wait(()=>button('review-download-history') && !button('review-download-history').disabled);
    button('review-download-history').click();
    await wait(()=>document.querySelector('[data-status="download-history-review"]'));
    await wait(()=>document.activeElement===document.getElementById('download-history-review-title'));
    assert(button('choose-download-directory').disabled);
    assert([...document.querySelectorAll('[data-action="verify-download"]')].every(node=>node.disabled));
  };
  const confirm = async () => {
    button('confirm-clear-download-history').scrollIntoView({block:'nearest'});
    button('confirm-clear-download-history').focus();
    button('confirm-clear-download-history').click();
    await wait(()=>!document.querySelector('[data-status="download-history-review"]'));
    await wait(()=>button('refresh-downloads') && !button('refresh-downloads').disabled);
  };
  let passed=false, stage=mode+'-start';
  try {
    await wait(()=>button('downloads') && !button('downloads').disabled);
    await wait(async()=>!(await invoke('get_download_recovery')).running);
    assert(document.visibilityState==='visible');
    if(mode==='download-history-restart') {
      stage=mode+'-retention';
      const before=await rows();assert(before.length===1 && before[0].postId===3 && before[0].state==='paused');
      button('downloads').click();
      await wait(()=>button('review-download-history') && !button('review-download-history').disabled);
      button('review-download-history').click();
      await wait(()=>document.querySelector('[data-status="download-opened"]')?.textContent.includes('没有可清理'));
      assert(!button('confirm-clear-download-history'));
      const result=await invoke('configure_download_history_smoke',{step:3});
      assert(result.protocol==='ANIMEWALLPAPER_DOWNLOAD_HISTORY_SMOKE_V1');
      const after=await rows();assert(after.length===2 && after.some(task=>task.postId===5 && task.taskId>4));
    } else {
      await invoke('configure_download_history_smoke',{step:0});
      button('downloads').click();
      stage=mode+'-close-pending';
      await wait(()=>button('review-download-history') && !button('review-download-history').disabled);
      button('review-download-history').click();button('close-downloads').click();
      await wait(()=>!document.querySelector('.download-panel[open]'));
      await pause(200);assert((await rows()).length===3);
      button('downloads').click();
      stage=mode+'-verify-result';
      await wait(()=>document.querySelector('[data-download-id="2"] [data-action="verify-download"]:not(:disabled)'));
      const verify=document.querySelector('[data-download-id="2"] [data-action="verify-download"]');
      verify.focus();verify.click();
      await wait(()=>document.querySelector('[data-status="download-opened"]')?.textContent.includes('yandere #2'));
      await wait(()=>document.activeElement===document.querySelector('[data-status="download-opened"]'));
      assert((await rows()).some(task=>task.postId===2 && task.state==='completed' && !task.needsVerification));
      stage=mode+'-cancel';
      await review();assert(JSON.stringify(reviewed())==='[1,2]');
      button('cancel-clear-download-history').click();
      await wait(()=>!document.querySelector('[data-status="download-history-review"]'));
      await wait(()=>document.activeElement===button('review-download-history'));
      assert((await rows()).length===3);
      stage=mode+'-exact-batch';
      await review();assert(JSON.stringify(reviewed())==='[1,2]');
      await invoke('resize_layout_smoke',{width:400,height:500});await pause(200);
      const panel=document.querySelector('.download-panel');
      assert(panel.scrollWidth<=panel.clientWidth+1 && panel.getBoundingClientRect().left>=0 && panel.getBoundingClientRect().right<=innerWidth);
      await invoke('configure_download_history_smoke',{step:1});
      assert(JSON.stringify(reviewed())==='[1,2]');
      stage=mode+'-clear-refresh-failure';
      await invoke('history_list_smoke_control',{control:'failure'});
      await confirm();
      await wait(()=>document.querySelector('[data-status="download-list-error"]'));
      await wait(()=>document.activeElement===document.querySelector('[data-status="download-list-error"]'));
      assert(!document.querySelector('[data-download-id]') && !document.querySelector('[data-status="download-list-empty"]'));
      assert(button('review-download-history').disabled);
      await invoke('history_list_smoke_control',{control:'pass'});
      await wait(()=>!document.querySelector('[data-status="download-list-error"]') && document.querySelectorAll('[data-download-id]').length===2);
      const after=await rows();assert(after.length===2 && after.some(task=>task.postId===3) && after.some(task=>task.postId===4));
      assert(document.querySelector('[data-status="download-opened"]')?.textContent.includes('条数：2'));
      stage=mode+'-stale';
      await review();assert(JSON.stringify(reviewed())==='[4]');
      await invoke('configure_download_history_smoke',{step:2});
      await confirm();
      assert((await rows()).length===2);
      assert(document.querySelector('.download-panel [role="alert"]')?.textContent.includes('审阅已失效'));
      await wait(()=>document.activeElement===document.querySelector('[data-status="download-operation-error"]'));
      stage=mode+'-clear-current-lost-receipt';
      await review();assert(JSON.stringify(reviewed())==='[4]');
      await invoke('history_list_smoke_control',{control:'loseClearAndRead'});
      await confirm();
      await wait(()=>document.querySelector('[data-status="download-list-error"]'));
      await wait(()=>document.activeElement===document.querySelector('[data-status="download-operation-error"]'));
      assert(document.querySelector('[data-download-id="4"]'));
      assert(button('review-download-history').disabled);
      assert([...document.querySelectorAll('[data-action="verify-download"], [data-action="open-download-file"]')].every(node=>node.disabled));
      assert(!document.querySelector('[data-status="download-opened"]'));
      // 只读恢复不得重发清理，旧已完成行随后消失，未决行与文件保留。
      await invoke('history_list_smoke_control',{control:'pass'});
      await wait(()=>!document.querySelector('[data-status="download-list-error"]')&&!document.querySelector('[data-download-id="4"]')&&!button('refresh-downloads').disabled);
      const final=await rows();assert(final.length===1 && final[0].postId===3 && final[0].needsVerification);
    }
    passed=true;stage=mode+'-complete';
  } catch (_) { passed=false; }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'isolated-download-history-ui'}});
})();
