// ANIMEWALLPAPER_NATIVE_WINDOW_CLOSE_V1：本地生成下载，正常原生关闭；不调用finish_smoke模拟成功退出。
(async()=>{
 const mode=__WINDOW_CLOSE_MODE__,invoke=window.__TAURI_INTERNALS__.invoke,pause=ms=>new Promise(r=>setTimeout(r,ms));
 const wait=async fn=>{const end=performance.now()+30000;while(!await fn()){if(performance.now()>end)throw new Error('native-close-timeout');await pause(50);}};
 let stage=mode;
 try{
  await wait(()=>document.querySelectorAll('.post-card img[data-decoded="true"]').length>0);
  if(mode==='window-close-active'){
   const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
   await wait(async()=>!rating.disabled&&(await invoke('get_settings')).lastSearch?.rating==='safe'&&document.querySelector('.grid-viewport')?.getAttribute('aria-busy')==='false');
   await invoke('save_download_preference',{variant:'jpeg'});await invoke('start_local_competition');
   await wait(async()=>{const page=await invoke('get_download_tasks',{before:null}),active=await invoke('get_download_activity');return page.items.filter(t=>t.state==='completed'&&!t.needsVerification).length===1&&active.length===1&&active.some(a=>a.receivedBytes>=8192&&a.receivedBytes<a.totalBytes);});
  }else{
   await wait(async()=>!(await invoke('get_download_recovery')).running);
   const page=await invoke('get_download_tasks',{before:null});
   if(page.items.filter(t=>t.state==='completed'&&!t.needsVerification).length!==1||page.items.filter(t=>t.state==='paused').length!==1
     ||(await invoke('get_download_activity')).length!==0||(await invoke('get_settings')).rating!=='safe'
     ||await invoke('get_download_preference')!=='jpeg'||(await invoke('preview_read_stats')).networkAttempts!==0)throw new Error('native-close-recovery');
  }
  if(document.visibilityState!=='visible')throw new Error('native-close-hidden');
  await invoke('request_native_window_close');
  await pause(5000);throw new Error('native-close-did-not-exit');
 }catch(error){await invoke('finish_smoke',{report:{passed:false,mode:'offline',posts:0,decoded:0,stage:stage+'-failed',alert:String(error?.message).slice(0,120),connection:'native-window-close-failed'}});}
})();
