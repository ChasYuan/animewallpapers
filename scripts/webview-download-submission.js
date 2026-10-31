// ANIMEWALLPAPER_DOWNLOAD_SUBMISSION_V1：真实SQLite合成队列与异常回执；无正文、网络或外部目录。
// ANIMEWALLPAPER_VIEWER_DOWNLOAD_RECORDS_V1：结果反馈直接打开记录，关闭后仍在原图。
// ANIMEWALLPAPER_VIEWER_PREFERENCE_RETURN_V1：同图返回后重读已持久化偏好，未确认前不按旧值保存。
(async()=>{
  const invoke=window.__TAURI_INTERNALS__.invoke,pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const action=name=>document.querySelector(`[data-action="${name}"]`);
  const feedback=()=>document.querySelector('[data-save-status]');
  const wait=async condition=>{const end=performance.now()+12000;while(!await condition()){if(performance.now()>end)throw Error('submission-timeout');await pause(25);}};
  const tasks=()=>invoke('get_download_tasks',{before:null});
  const control=outcome=>invoke('configure_download_submission_smoke',{outcome});
  const current=()=>Number(document.querySelector('.viewer-bottom strong')?.textContent.match(/#(\d+)/)?.[1]);
  const settled=state=>wait(()=>feedback()?.dataset.saveResult===state&&!action('save-preferred').disabled);
  const records=async(count,total=count)=>{
    const opener=action('viewer-downloads'),post=current();opener.focus();opener.click();
    await wait(()=>document.querySelectorAll('[data-download-id]').length===count);
    assert(document.querySelector('.image-viewer').open&&document.querySelector('.download-panel').open&&current()===post);
    if(feedback().dataset.saveResult==='queued'){
      const row=document.querySelector('[data-download-id="1"]');
      await wait(()=>document.activeElement===row?.querySelector('[data-action="verify-download"]'));
      assert(row.querySelector('[data-download-task-label]').textContent==='任务 #1'&&row.hasAttribute('data-download-target')&&!action('download-first-page').disabled);
    }else assert(action('download-first-page').disabled);
    document.querySelector('.download-panel').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));
    assert(current()===post);
    action('close-downloads').click();await wait(()=>!document.querySelector('.download-panel'));await pause(80);
    assert(document.activeElement===opener&&current()===post&&(await tasks()).items.length===total);
  };
  let passed=false,checks=0,stage='submission-ready',diagnostic='';
  const assert=value=>{if(!value)throw Error('submission-assertion');checks++;};
  try{
    await wait(()=>action('go-live')&&!action('go-live').disabled);action('go-live').click();
    await wait(()=>document.querySelector('[data-connection="api"]')&&document.querySelector('[data-grid-index="0"] img[data-decoded="true"]'));
    const ids=[...document.querySelectorAll('.post-card')].map(row=>Number(row.dataset.postId));
    document.querySelector('[data-grid-index="0"]').click();await wait(()=>action('save-preferred')&&!action('save-preferred').disabled);
    stage='submission-valid-receipt';action('save-preferred').focus();action('save-preferred').click();await settled('queued');
    assert((await tasks()).items.length===1&&feedback().textContent.includes('#1'));
    await wait(()=>document.activeElement===feedback());
    stage='submission-queued-records';await records(1);
    stage='submission-return-preference';
    const samePost=current();
    for(const variant of ['original','preview']){
      stage='submission-preference-open-'+variant;
      action('viewer-downloads').focus();action('viewer-downloads').click();
      await wait(()=>document.querySelector('[data-setting="download-preference"]')&&!document.querySelector('[data-setting="download-preference"]').disabled);
      const select=document.querySelector('[data-setting="download-preference"]');select.value=variant;select.dispatchEvent(new Event('change',{bubbles:true}));
      stage='submission-preference-saved-'+variant;
      await wait(async()=>await invoke('get_download_preference')===variant&&!select.disabled);
      if(variant==='original')await control('preferenceSlow');
      action('close-downloads').click();await wait(()=>!document.querySelector('.download-panel'));
      if(variant==='original'){
        stage='submission-preference-loading-original';
        await wait(()=>document.querySelector('[data-status="viewer-preference-loading"]'));
        document.querySelector('.image-viewer').dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,bubbles:true,cancelable:true}));await pause(50);
        assert(action('save-preferred').disabled&&(await tasks()).items.length===1);
      }
      stage='submission-preference-returned-'+variant;
      await wait(()=>!document.querySelector('[data-status="viewer-preference-loading"]')&&action('save-preferred').textContent.includes(variant==='original'?'原文件':'预览'));
      assert(current()===samePost&&document.activeElement===action('viewer-downloads')&&(await tasks()).items.length===1);
      assert(action('save-preferred').disabled===(variant==='original'));
    }
    stage='submission-return-preference-failure';action('viewer-downloads').click();await wait(()=>document.querySelector('.download-panel'));
    await control('preferenceFailure');action('close-downloads').click();await wait(()=>action('reload-viewer-download-preference'));
    assert(action('save-preferred').disabled&&(await tasks()).items.length===1);
    action('reload-viewer-download-preference').focus();action('reload-viewer-download-preference').click();
    await wait(()=>!action('save-preferred').disabled&&document.activeElement===action('save-preferred'));
    assert(current()===samePost&&!action('reload-viewer-download-preference')&&(await tasks()).items.length===1);
    document.querySelector('[data-file-variants]').open=true;
    for(const [outcome,save] of [['lost','save-sample'],['wrongPost','save-jpeg'],['wrongVariant','save-preview'],['invalidId','save-preview']]){
      stage='submission-'+outcome;const before=(await tasks()).items.length;
      await control(outcome);action(save).focus();action(save).click();await settled('unknown');
      await wait(()=>document.activeElement===feedback());
      assert(feedback().textContent.includes('结果尚未确认')&&!feedback().textContent.includes('已创建保存任务'));
      await pause(80);const page=await tasks();assert(page.items.length===before+1&&page.items[0].postId===ids[0]);
      if(outcome==='lost'){stage='submission-unknown-records';await records(before+1);}
    }
    stage='submission-late-return-to-same-post';await control('slowLost');action('save-preview').focus();action('save-preview').click();
    await wait(async()=>(await tasks()).items.length===6);
    document.querySelector('.image-next').click();await wait(()=>current()===ids[1]);
    document.querySelector('.image-previous').click();await wait(()=>current()===ids[0]);
    await wait(()=>!action('save-preferred').disabled);await pause(100);
    assert(feedback().dataset.saveResult==='idle'&&feedback().textContent==='');
    assert(!action('viewer-downloads'));
    document.querySelector('[data-file-variants]').open=true;
    stage='submission-close-late';await control('slowLost');action('save-sample').click();await wait(async()=>(await tasks()).items.length===7);
    action('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer'));await pause(1700);
    assert(!document.querySelector('.image-viewer')&&(await tasks()).items.length===7);
    stage='submission-authoritative-records';action('downloads').click();await wait(()=>document.querySelectorAll('[data-download-id]').length===7);
    assert([...document.querySelectorAll('[data-download-id]')].every(row=>row.dataset.downloadId));
    assert((await invoke('preview_read_stats')).networkAttempts===0&&document.visibilityState==='visible');
    passed=true;stage='download-submission-complete';
  }catch(error){diagnostic=JSON.stringify({message:String(error?.message).slice(0,150),result:feedback()?.dataset.saveResult,text:feedback()?.textContent,current:current(),tasks:(await tasks()).items.length,preference:await invoke('get_download_preference'),select:document.querySelector('[data-setting="download-preference"]')?.value,loading:!!document.querySelector('[data-status="viewer-preference-loading"]'),preferred:action('save-preferred')?.textContent,alerts:[...document.querySelectorAll('[role="alert"]')].map(node=>node.textContent)});}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'synthetic-queue-real-sqlite-no-body-no-network'}});
})();
