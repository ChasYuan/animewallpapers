// ANIMEWALLPAPER_SNAPSHOT_PARTIAL_V1：独立XDG真实目录错误与备份，无合成存储回执。
(async()=>{
 const mode=__SNAPSHOT_PARTIAL_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async condition=>{const until=performance.now()+12000;while(!await condition()){if(performance.now()>until)throw new Error('snapshot-partial-timeout');await pause(30);}};
 const action=name=>document.querySelector(`[data-action="${name}"]`);
 const snapshots=()=>document.querySelectorAll('[data-snapshot-id]');
 const profiles=()=>document.querySelectorAll('[data-recovery-profile]');
 let stage=mode,checks=0,passed=false,diagnostic='';
 const assert=value=>{if(!value)throw new Error('snapshot-partial-assertion');++checks;};
 try{
  await wait(()=>action('settings')&&!action('settings').disabled);action('settings').click();
  action('database-snapshots').click();await wait(()=>action('refresh-snapshots')&&!action('refresh-snapshots').disabled);
  if(mode==='snapshot-partial-profiles'){
   await wait(()=>document.querySelector('.snapshot-panel [role="alert"]'));
   stage='snapshot-partial-created-visible';action('create-snapshot').click();
   await wait(()=>snapshots().length===1&&!action('refresh-snapshots').disabled);
   assert(document.querySelector('[data-status="snapshot-profiles-error"]')&&!document.querySelector('[data-status="snapshot-list-error"]'));
   assert(action('create-database-recovery-profile').disabled&&action('create-recovery-profile').disabled&&!action('create-snapshot').disabled);
   action('verify-snapshot').click();await wait(()=>document.querySelector('[data-status="snapshot-summary"]'));
   assert(snapshots().length===1&&profiles().length===0);
  }else if(mode==='snapshot-partial-seed'){
   await wait(()=>snapshots().length===1);action('create-database-recovery-profile').click();
   await wait(()=>profiles().length===1&&!action('refresh-snapshots').disabled);
   assert(!document.querySelector('[data-status="snapshot-profiles-error"]'));
  }else if(mode==='snapshot-partial-snapshots'){
   stage='snapshot-partial-recovery-visible';await wait(()=>profiles().length===1&&!action('refresh-snapshots').disabled);
   assert(document.querySelector('[data-status="snapshot-list-error"]')&&!document.querySelector('[data-status="snapshot-profiles-error"]')&&!document.querySelector('[data-status="snapshot-list-empty"]'));
   assert(action('create-snapshot').disabled&&!action('verify-recovery-profile').disabled);
   action('verify-recovery-profile').click();await wait(()=>document.querySelector('[data-recovery-verified="true"]'));
   assert(profiles().length===1&&snapshots().length===0);
  }else{
   await wait(()=>snapshots().length===1&&profiles().length===1);
   assert(!document.querySelector('.snapshot-panel [role="alert"]'));
   action('refresh-snapshots').click();await wait(()=>!action('refresh-snapshots').disabled);
   assert(snapshots().length===1&&profiles().length===1&&!document.querySelector('.snapshot-panel [role="alert"]'));
  }
  assert((await invoke('preview_read_stats')).networkAttempts===0&&document.visibilityState==='visible');
  passed=true;stage=mode+'-complete';
 }catch(error){diagnostic=JSON.stringify({message:String(error?.message).slice(0,160),snapshots:snapshots().length,profiles:profiles().length});}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'real-filesystem-partial-backup-lists-no-user-data'}});
})();
