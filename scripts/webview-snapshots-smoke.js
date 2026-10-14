(async()=>{
  const mode='__SNAPSHOT_MODE__',expectedCount=__SNAPSHOT_PREVIEW_COUNT__,invoke=window.__TAURI_INTERNALS__.invoke;
  const framesMs=[],operations=[];let frame;
  const tick=time=>{if(framesMs.length<8192)framesMs.push(time);frame=requestAnimationFrame(tick);};frame=requestAnimationFrame(tick);
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('snapshot_timeout');};
  const measured=async(name,element,predicate)=>{element.scrollIntoView({block:'center'});const startedMs=performance.now();element.click();await wait(predicate);operations.push({name,startedMs,finishedMs:performance.now()});};
  const button=action=>document.querySelector(`[data-action="${action}"]`);
  const assert=condition=>{if(!condition)throw new Error('snapshot_assertion');};
  let passed=false,stage=mode,posts=0;
  const open=async()=>{button('settings').click();await wait(()=>button('database-snapshots'));button('database-snapshots').click();await wait(()=>button('create-snapshot')&&!button('refresh-snapshots').disabled);};
  try{
    await wait(()=>button('settings')&&button('latest')&&!button('latest').disabled&&document.querySelector('.grid-viewport')?.clientHeight>=100&&document.querySelectorAll('.post-card').length>0);
    assert(document.visibilityState==='visible');
    if(mode==='snapshots-create'){
      await invoke('seed_favorite_batch');
      button('settings').click();const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await wait(async()=> (await invoke('get_settings')).rating==='safe');document.querySelector('.settings-panel').close();
      await open();assert(document.querySelectorAll('[data-snapshot-id]').length===0);
      stage=mode+'-create';button('create-snapshot').click();
      await wait(()=>document.querySelectorAll('[data-snapshot-id]').length===1&&!button('verify-snapshot').disabled);
      button('verify-snapshot').click();await wait(()=>document.querySelector('[data-status="snapshot-result"]')?.textContent.includes('核验通过'));
      assert(document.querySelector('[data-status="snapshot-summary"] [data-count="localFavorites"]')?.textContent==='31');
      stage=mode+'-close-pending';button('create-snapshot').click();button('close-snapshots').click();await wait(()=>!document.querySelector('.snapshot-panel[open]'));
      await wait(async()=> (await invoke('get_database_snapshots')).items.length===2);
      await open();await wait(()=>document.querySelectorAll('[data-snapshot-id]').length===2);assert(!document.querySelector('.snapshot-panel [role="alert"]'));
      for(const row of [...document.querySelectorAll('[data-snapshot-id]')]){
        const id=row.dataset.snapshotId;stage=mode+'-preview-backup';await measured('backup',row.querySelector('[data-action="backup-snapshot-previews"]'),()=>document.querySelector(`[data-snapshot-backup="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-backup="${id}"] [data-count="included"]`)?.textContent===String(expectedCount));
        assert(document.querySelector(`[data-snapshot-backup="${id}"] [data-count="omitted"]`)?.textContent==='1');
        stage=mode+'-preview-restore';await measured('restore',row.querySelector('[data-action="rehearse-snapshot-previews"]'),()=>document.querySelector(`[data-snapshot-restored="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-restored="${id}"] [data-count="restored"]`)?.textContent===String(expectedCount));
        assert(document.querySelector(`[data-snapshot-restored="${id}"] [data-count="omitted"]`)?.textContent==='1');
      }
    }else{
      stage=mode+'-reopen';await open();await wait(()=>document.querySelectorAll('[data-snapshot-id]').length===2);
      for(const row of [...document.querySelectorAll('[data-snapshot-id]')]){
        const id=row.dataset.snapshotId;await measured('verify-database',row.querySelector('[data-action="verify-snapshot"]'),()=>document.querySelector(`[data-snapshot-verified="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-verified="${id}"] [data-count="localFavorites"]`)?.textContent==='31');
        stage=mode+'-rehearse';await measured('rehearse-database',row.querySelector('[data-action="rehearse-snapshot"]'),()=>document.querySelector(`[data-snapshot-rehearsed="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-rehearsed="${id}"] [data-count="localFavorites"]`)?.textContent==='31');
        assert(document.querySelector('[data-status="snapshot-result"]')?.textContent.includes('临时副本已删除'));
        stage=mode+'-preview-verify';await measured('verify-backup',row.querySelector('[data-action="verify-snapshot-previews"]'),()=>document.querySelector(`[data-snapshot-backup="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-backup="${id}"] [data-count="included"]`)?.textContent===String(expectedCount));
        assert(document.querySelector(`[data-snapshot-backup="${id}"] [data-count="omitted"]`)?.textContent==='1');
        stage=mode+'-preview-restore';await measured('restore',row.querySelector('[data-action="rehearse-snapshot-previews"]'),()=>document.querySelector(`[data-snapshot-restored="${id}"]`)&&!button('refresh-snapshots').disabled);
        assert(!document.querySelector('.snapshot-panel [role="alert"]'));
        assert(document.querySelector(`[data-snapshot-restored="${id}"] [data-count="restored"]`)?.textContent===String(expectedCount));
        assert(document.querySelector(`[data-snapshot-restored="${id}"] [data-count="omitted"]`)?.textContent==='1');
      }
      assert((await invoke('get_settings')).rating==='safe');
    }
    const snapshots=await invoke('get_database_snapshots');posts=snapshots.items.length;
    const favorites=await invoke('get_local_favorites',{query:{site:'yandere',rating:'all',tag:null,before:null,limit:48}});
    assert(favorites.items.length===30);
    assert(posts===2&&snapshots.incompleteCount===0&&snapshots.unreadableCount===0&&!button('open-snapshot-directory').disabled);
    // 目录入口状态验证，不启动系统文件管理器；不执行覆盖恢复。
    stage=mode+'-preview-restore-complete';passed=true;
  }catch(error){if(['snapshot_timeout','snapshot_assertion'].includes(error?.message))stage+='-'+error.message;}
  cancelAnimationFrame(frame);
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts,decoded:0,stage,alert:'',connection:'database-snapshot-visible-dom',snapshots:{framesMs,operations,width:innerWidth,height:innerHeight,dpr:devicePixelRatio}}});
})();
