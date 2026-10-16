// 专属离线夹具；真正调用系统默认应用，只打开本批JPEG／PNG，不接触日常记录。
(async()=>{
 const invoke=window.__TAURI_INTERNALS__.invoke, pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const button=action=>document.querySelector(`[data-action="${action}"]`);
 const assert=(value,label)=>{if(!value)throw new Error(label);};
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('timeout');};
 const format='__OPEN_FORMAT__';
 let passed=false,stage='download-open-system-'+format;
 try{
  await wait(()=>button('downloads')&&!button('downloads').disabled);
  assert(document.visibilityState==='visible','hidden');
  await wait(async()=>!(await invoke('get_download_recovery')).running);
  const tasks=(await invoke('get_download_tasks',{before:null})).items;
  assert(tasks.length===2&&tasks.every(task=>task.state==='completed'&&!task.needsVerification),'fixture-state');
  button('downloads').click();
  {
   const task=tasks.find(task=>task.format===format);assert(task,'format');
   const action=()=>document.querySelector(`[data-download-id="${task.taskId}"] [data-action="open-download-file"]`);
   await wait(()=>action()&&!action().disabled);stage='download-open-'+format;
   action().click();
   await wait(()=>document.querySelector('[data-status="download-opened"]')?.textContent==='已交给系统默认应用'&&!action().disabled);
   assert(!document.querySelector('.download-panel [role="alert"]'),'open-error');
   const checked=(await invoke('get_download_tasks',{before:null})).items.find(item=>item.taskId===task.taskId);
   assert(checked.revision>task.revision&&checked.state==='completed'&&!checked.needsVerification,'reverify');
   await invoke('smoke_stage',{stage:stage+'-handed-off'});
   // 留给独立进程／DBus观察器核对新默认应用；不将交接消息当作正文呈现证据。
   await pause(1000);
  }
  assert((await invoke('get_download_tasks',{before:null})).items.length===2,'task-count');
  assert((await invoke('preview_read_stats')).networkAttempts===0,'network');
  button('close-downloads').click();stage='download-open-system-'+format+'-complete';passed=true;
 }catch(error){stage+='-'+String(error?.code||error?.message||'failure').slice(0,40);}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:0,decoded:0,stage,alert:'',connection:'actual-system-default-image-application'}});
})();
