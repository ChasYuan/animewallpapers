(async()=>{
 const mode=__DATABASE_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const button=action=>document.querySelector(`[data-action="${action}"]`);
 const assert=(value,label)=>{if(!value)throw new Error(label);};
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await new Promise(resolve=>setTimeout(resolve,50));}throw new Error('timeout');};
 let passed=false,stage=mode;
 try{
  assert(document.visibilityState==='visible','hidden');
  if(mode==='recovery-database-opened'){
   await wait(()=>button('latest')&&!button('latest').disabled);
   assert((await invoke('get_settings')).rating==='safe','rating');
   assert((await invoke('get_recovery_profiles')).items.length===0,'isolation');
   const rows=(await invoke('get_download_tasks',{before:null})).items;
   assert(rows.length===1&&rows[0].state==='paused'&&rows[0].errorCode==='file_missing'&&!rows[0].needsVerification&&rows[0].committedBytes===0,'download-state');
   button('downloads').click();await wait(()=>document.querySelector('[data-download-id] [data-download-state="paused"]'));
  }else{
   await wait(()=>button('startup-recovery'));assert(!button('settings'),'normal-ui');
   button('startup-recovery').click();await wait(()=>button('refresh-snapshots')&&!button('refresh-snapshots').disabled);
   const snapshots=await invoke('get_database_snapshots');assert(snapshots.items.length===1,'snapshot-count');
   const row=document.querySelector(`[data-snapshot-id="${snapshots.items[0].id}"]`);
   if(mode==='startup-recovery-database-corrupt-backup'){
    stage=mode+'-reject-image';row.querySelector('[data-action="create-recovery-profile"]').click();
    await wait(()=>document.querySelector('.snapshot-panel [role="alert"]'));await wait(()=>!button('refresh-snapshots').disabled);
    assert((await invoke('get_recovery_profiles')).items.length===0,'silent-fallback');
   }
   if(mode!=='startup-recovery-database-reopen'){
    stage=mode+'-create';row.querySelector('[data-action="create-database-recovery-profile"]').click();
    await wait(()=>document.querySelector('[data-recovery-profile]'));await wait(()=>!button('refresh-snapshots').disabled);
   }
   const profiles=await invoke('get_recovery_profiles');assert(profiles.items.length===1,'profile-count');
   const profile=profiles.items[0];assert(profile.formatVersion===2&&profile.includeImages===false&&profile.restoredCount===0&&profile.omittedCount===1&&profile.imageBytes===0,'database-contract');
   const copied=document.querySelector(`[data-recovery-profile="${profile.id}"]`);
   assert(copied.querySelector('[data-status="recovery-database-only"]'),'missing-label');
   if(mode!=='startup-recovery-database-reopen'){
    stage=mode+'-verify';copied.querySelector('[data-action="verify-recovery-profile"]').click();
    await wait(()=>copied.querySelector('[data-recovery-verified="true"]'));await wait(()=>!button('refresh-snapshots').disabled);
   }
   stage=mode+'-launch';copied.querySelector('[data-action="launch-recovery-profile"]').click();
   await wait(async()=>{try{return await invoke('recovery_profile_child_status',{id:profile.id,relaunch:mode==='startup-recovery-database-reopen'});}catch{return false;}});
   await wait(()=>!button('refresh-snapshots').disabled);assert(!document.querySelector('.snapshot-panel [role="alert"]'),'launch-error');
   button('close-snapshots').click();await wait(()=>!document.querySelector('.snapshot-panel'));
  }
  passed=true;stage=mode+'-complete';
 }catch(error){stage+='-'+String(error?.code||error?.message||'failure').slice(0,48);}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'database-only-explicit-recovery'}});
})();
