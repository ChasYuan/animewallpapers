// 专属XDG：真实Sample备份→持久恢复副本→重启发现与核验；不替换当前库。
(async()=>{
 const mode=__PROFILE_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const button=action=>document.querySelector(`[data-action="${action}"]`),pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('profile_timeout');};
 const assert=value=>{if(!value)throw new Error('profile_assertion');};
 let passed=false,stage=mode,posts=0,decoded=0;
 try{
  await wait(()=>button('settings')&&!button('latest').disabled);assert(document.visibilityState==='visible');
  if(mode==='recovery-profile-opened'){
   stage=mode+'-data';assert((await invoke('get_recovery_profiles')).items.length===0);assert((await invoke('get_database_snapshots')).items.length===0);
   assert((await invoke('get_settings')).rating==='safe');
   await wait(async()=>{const rows=(await invoke('get_download_tasks',{before:null})).items;return rows.length===1&&rows[0].state==='completed'&&!rows[0].needsVerification;});
   button('downloads').click();await wait(()=>document.querySelector('[data-download-id] [data-download-state="completed"]'));
   await invoke('finish_smoke',{report:{passed:true,mode:'offline',posts:1,decoded:0,stage:'recovery-profile-opened-complete',alert:'',connection:'recovered-profile-actual-application-startup'}});return;
  }
  if(mode==='recovery-profile-live'){
   assert((await invoke('get_recovery_profiles')).items.length===0);
   stage=mode+'-save';button('settings').click();
   const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));await wait(async()=>(await invoke('get_settings')).rating==='safe');
   const input=document.querySelector('[data-setting="mode"]');input.value='live';input.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('.settings-panel').close();
   await wait(()=>[...document.querySelectorAll('.post-card img')].some(img=>img.dataset.decoded==='true'&&img.closest('.post-card').dataset.sampleDownload==='true'));
   const image=[...document.querySelectorAll('.post-card img')].find(img=>img.dataset.decoded==='true'&&img.closest('.post-card').dataset.sampleDownload==='true');image.closest('button.preview').click();
   await wait(()=>button('save-sample')&&!button('save-sample').disabled);button('save-sample').click();
   await wait(async()=>{const rows=(await invoke('get_download_tasks',{before:null})).items;return rows.length===1&&rows[0].state==='completed'&&!rows[0].needsVerification;});
   button('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer[open]'));decoded=1;
  }
  stage=mode+'-open';button('settings').click();await wait(()=>button('database-snapshots'));button('database-snapshots').click();await wait(()=>button('refresh-snapshots')&&!button('refresh-snapshots').disabled);
  if(mode==='recovery-profile-live'){
   button('create-snapshot').click();await wait(async()=>(await invoke('get_database_snapshots')).items.length===1);await wait(()=>!button('refresh-snapshots').disabled);
   const source=(await invoke('get_database_snapshots')).items[0];const row=()=>document.querySelector(`[data-snapshot-id="${source.id}"]`);
   stage=mode+'-backup';row().querySelector('[data-action="backup-snapshot-previews"]').click();await wait(()=>document.querySelector(`[data-snapshot-backup="${source.id}"]`));await wait(()=>!button('refresh-snapshots').disabled);
   stage=mode+'-create';row().querySelector('[data-action="create-recovery-profile"]').click();await wait(()=>document.querySelector('[data-recovery-profile]'));await wait(()=>!button('refresh-snapshots').disabled);
  }
  stage=mode+'-verify';const profiles=await invoke('get_recovery_profiles');assert(profiles.items.length===1&&profiles.incompleteCount===0&&profiles.unreadableCount===0);
  const profile=profiles.items[0];assert(profile.restoredCount===1&&profile.omittedCount===0&&profile.sessionsRevoked&&profile.workPaused&&profile.summary.downloadRecords===1);
  const row=document.querySelector(`[data-recovery-profile="${profile.id}"]`);assert(row);
  if(mode!=='recovery-profile-relaunch'){row.querySelector('[data-action="verify-recovery-profile"]').click();await wait(()=>row.querySelector('[data-recovery-verified="true"]'));await wait(()=>!button('refresh-snapshots').disabled);}
  if(['recovery-profile-launch','recovery-profile-relaunch'].includes(mode)){
   stage=mode+'-child';row.querySelector('[data-action="launch-recovery-profile"]').click();
   await wait(async()=>{try{return await invoke('recovery_profile_child_status',{id:profile.id,relaunch:mode==='recovery-profile-relaunch'});}catch{return false;}});
   await wait(()=>!button('refresh-snapshots').disabled);
  }
  assert(!document.querySelector('.snapshot-panel [role="alert"]'));
  assert((await invoke('get_download_tasks',{before:null})).items.length===1);
  button('close-snapshots').click();posts=1;stage=mode+'-complete';passed=true;
 }catch(error){if(['profile_timeout','profile_assertion'].includes(error?.message))stage+='-'+error.message;}
 await invoke('finish_smoke',{report:{passed,mode:mode==='recovery-profile-opened'?'offline':'live',posts,decoded,stage,alert:'',connection:'persistent-copy-visible-ui-rust-image-validation'}});
})();
