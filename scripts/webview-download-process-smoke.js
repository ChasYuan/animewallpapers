// 写盘夹具来自真正无析构退出的专属子进程；本页面只核验已有记录，不访问源站。
(async()=>{
 const mode=__PROCESS_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const button=action=>document.querySelector(`[data-action="${action}"]`);
 const assert=(value,label)=>{if(!value)throw new Error(label);};
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await new Promise(resolve=>setTimeout(resolve,50));}throw new Error('timeout');};
 const partial=mode.includes('partial'),expected=partial?'paused':'completed';let stage=mode,passed=false;
 try{
  await wait(()=>button('latest')&&!button('latest').disabled);assert(document.visibilityState==='visible','hidden');
  await wait(async()=>{const status=await invoke('get_download_recovery');return !status.running&&!status.incomplete;});
  const before=(await invoke('get_download_tasks',{before:null})).items;assert(before.length===1,'task-count');
  assert(before[0].state===expected&&!before[0].needsVerification,'recovery-state');
  assert(!partial||before[0].errorCode==='file_missing','missing-state');
  assert((await invoke('get_download_activity')).length===0,'unexpected-active');
  button('downloads').click();await wait(()=>document.querySelector(`[data-download-id="1"] [data-download-state="${expected}"]`));
  const row=document.querySelector('[data-download-id="1"]');await wait(()=>!row.querySelector('[data-action="verify-download"]').disabled);
  if(partial)assert(row.querySelector('[data-action="retry-download"]')?.disabled===true,'offline-retry');
  stage=mode+'-verify';row.querySelector('[data-action="verify-download"]').click();
  await wait(async()=>{const rows=(await invoke('get_download_tasks',{before:null})).items;return rows.length===1&&rows[0].revision>before[0].revision&&rows[0].state===expected&&!rows[0].needsVerification;});
  assert(!document.querySelector('.download-panel [role="alert"]'),'visible-error');
  button('close-downloads').click();stage=mode+'-complete';passed=true;
 }catch(error){stage+='-'+String(error?.code||error?.message||'failure').slice(0,40);}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'real-process-exit-synthetic-jpeg-file-recovery'}});
})();
