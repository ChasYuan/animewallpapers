// 仅在本批独立XDG中验证普通存储失败后的恢复入口；源文件由外部审计核对。
(async()=>{
 const mode=__STARTUP_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const button=action=>document.querySelector(`[data-action="${action}"]`);
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await new Promise(resolve=>setTimeout(resolve,50));}throw new Error('timeout');};
 let stage=mode,passed=false;
 const assert=(value,label)=>{if(!value)throw new Error(label);};
 try{
  if(mode==='startup-wal-valid'||mode==='startup-journal-valid'||mode==='startup-plain-valid'){
   await wait(()=>button('latest')&&!button('latest').disabled);assert(document.visibilityState==='visible','hidden');
   const settings=await invoke('get_settings');assert(settings.rating==='safe'&&settings.display.showInfo===(mode!=='startup-wal-valid'));
   assert(!button('startup-recovery')&&(await invoke('get_download_tasks',{before:null})).items.length===1);
   await invoke('finish_smoke',{report:{passed:true,mode:'offline',posts:0,decoded:0,stage:mode+'-complete',alert:'',connection:mode==='startup-plain-valid'?'validated-plain-database-normal-startup':mode==='startup-journal-valid'?'validated-hot-journal-normal-startup':'validated-crashed-wal-normal-startup'}});return;
  }
  await wait(()=>button('startup-recovery'));
  if(mode==='startup-recovery-journal-external')assert(document.querySelector('.startup-recovery [role="alert"]')?.textContent.includes('多数据库恢复引用'),'journal-scope-message');
  assert(document.visibilityState==='visible','hidden');
  assert(!button('settings')&&!button('downloads')&&!document.querySelector('.post-card'),'normal-ui');
  let rejected=false;try{await invoke('get_settings');}catch{rejected=true;}assert(rejected,'settings-not-rejected');
  button('startup-recovery').click();await wait(()=>button('refresh-snapshots')&&!button('refresh-snapshots').disabled);
  assert(button('create-snapshot').disabled,'snapshot-write');
  const snapshots=await invoke('get_database_snapshots');
  assert(snapshots.incompleteCount===0&&snapshots.unreadableCount===0,'unreadable');
  if(mode==='startup-recovery-empty'){
   assert(snapshots.items.length===0&&!document.querySelector('[data-snapshot-id]'),'not-empty');
  }else{
   assert(snapshots.items.length===1,'snapshot-count');
   const source=snapshots.items[0],row=document.querySelector(`[data-snapshot-id="${source.id}"]`);
   assert(row.querySelector('[data-action="backup-snapshot-previews"]').disabled,'backup-write');
   stage=mode+'-verify';row.querySelector('[data-action="verify-snapshot"]').click();
   await wait(()=>document.querySelector('[data-status="snapshot-summary"]'));await wait(()=>!button('refresh-snapshots').disabled);
   stage=mode+'-create';row.querySelector('[data-action="create-recovery-profile"]').click();
   await wait(()=>mode==='startup-recovery-readonly'?document.querySelector('.snapshot-panel [role="alert"]'):document.querySelector('[data-recovery-profile]'));
   await wait(()=>!button('refresh-snapshots').disabled);
   const profiles=await invoke('get_recovery_profiles');
   if(mode==='startup-recovery-readonly'){
    assert(profiles.items.length===0&&document.querySelector('.snapshot-panel [role="alert"]'),'readonly-success');
   }else{
    assert(profiles.items.length===1&&!document.querySelector('.snapshot-panel [role="alert"]'),'copy-failed');
    const profile=profiles.items[0],copied=document.querySelector(`[data-recovery-profile="${profile.id}"]`);
    assert(profile.sourceSha256===source.sha256&&profile.restoredCount===1&&profile.sessionsRevoked&&profile.workPaused,'copy-contract');
    stage=mode+'-launch';copied.querySelector('[data-action="launch-recovery-profile"]').click();
    await wait(async()=>{assert(!document.querySelector('.snapshot-panel [role="alert"]'),'launch-failed');try{return await invoke('recovery_profile_child_status',{id:profile.id,relaunch:false});}catch{return false;}});
    await wait(()=>!button('refresh-snapshots').disabled);
    assert(!document.querySelector('.snapshot-panel [role="alert"]'),'launch-failed');
   }
  }
  button('close-snapshots').click();await wait(()=>!document.querySelector('.snapshot-panel'));
  assert(button('startup-recovery')&&!button('settings'),'lost-recovery');
  stage=mode+'-complete';passed=true;
 }catch(error){stage+='-'+String(error?.message||'failure').slice(0,50);}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'failed-storage-offline-recovery'}});
})();
