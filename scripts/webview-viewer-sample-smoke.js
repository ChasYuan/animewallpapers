// 独立XDG的真实Sample显示与资源释放；不保存图片或操作源站账号。
(async()=>{
 const invoke=window.__TAURI_INTERNALS__.invoke,button=action=>document.querySelector(`[data-action="${action}"]`);
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('sample_view_timeout');};
 const assert=value=>{if(!value)throw new Error('sample_view_assertion');};
 const framesMs=[],operations=[];let frame;const tick=time=>{if(framesMs.length<8192)framesMs.push(time);frame=requestAnimationFrame(tick);};frame=requestAnimationFrame(tick);
 let passed=false,stage='viewer-sample-live-setup',posts=0,decoded=0;
 try{
  await wait(()=>button('settings')&&button('latest')&&!button('latest').disabled);
  assert(document.visibilityState==='visible');button('settings').click();
  const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
  await wait(async()=>(await invoke('get_settings')).rating==='safe');
  const mode=document.querySelector('[data-setting="mode"]');mode.value='live';mode.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('.settings-panel').close();
  await wait(()=>[...document.querySelectorAll('.post-card img')].some(img=>img.dataset.decoded==='true'&&img.closest('.post-card')?.dataset.sampleDownload==='true'));
  const img=[...document.querySelectorAll('.post-card img')].find(img=>img.dataset.decoded==='true'&&img.closest('.post-card')?.dataset.sampleDownload==='true');img.closest('button.preview').click();
  await wait(()=>button('view-sample')&&!button('view-sample').disabled&&document.querySelector('.image-viewer img[data-quality="preview"]')?.dataset.decoded==='true');
  const low=document.querySelector('.image-viewer img[data-quality="preview"]');const lowWidth=low.naturalWidth;
  const previewSource=low.src;
  stage='viewer-sample-live-load';const startedMs=performance.now();button('view-sample').click();
  assert(document.querySelector('[data-viewer-quality]').dataset.viewerQuality==='preview');
  await wait(()=>document.querySelector('[data-viewer-quality]')?.dataset.viewerQuality==='sample');
  operations.push({name:'sample-view',startedMs,finishedMs:performance.now()});
  const high=document.querySelector('.image-viewer img[data-quality="sample"]');
  stage='viewer-sample-live-dimensions';
  assert(high?.dataset.decoded==='true'&&high.naturalWidth>lowWidth&&high.naturalWidth<=4096&&high.naturalHeight<=4096);
  assert(low.isConnected&&low.src===previewSource&&getComputedStyle(high).visibility==='visible'&&getComputedStyle(low).visibility==='hidden');
  stage='viewer-sample-live-lease';
  assert((await invoke('preview_read_stats')).viewerSampleLeases===1);
  stage='viewer-sample-live-zoom';
  // 点击只更新Svelte状态，断言等待实际DOM更新，保留原来的缩放要求。
  button('zoom-in').click();await wait(()=>Number(document.querySelector('.viewer-surface').dataset.zoom)>1);
  stage='viewer-sample-live-preview';
  button('view-preview').click();await wait(async()=>(await invoke('preview_read_stats')).viewerSampleLeases===0);
  assert(document.querySelector('[data-viewer-quality]').dataset.viewerQuality==='preview'&&Number(document.querySelector('.viewer-surface').dataset.zoom)===1);
  assert(low.isConnected&&low.src===previewSource&&getComputedStyle(low).visibility==='visible'&&!document.querySelector('.image-viewer img[data-quality="sample"]'));
  stage='viewer-sample-live-release';button('view-sample').click();
  await wait(async()=>(await invoke('preview_read_stats')).viewerSampleLeases===1);
  button('view-preview').click();
  await wait(async()=>{const stats=await invoke('preview_read_stats');return stats.viewerSampleLeases===0&&stats.viewerValidationActive===0;});
  assert(document.querySelector('[data-viewer-quality]').dataset.viewerQuality==='preview'&&!document.querySelector('.image-viewer img[data-quality="sample"]'));
  stage='viewer-sample-live-close-loading';button('view-sample').click();
  await wait(async()=>(await invoke('preview_read_stats')).viewerSampleLeases===1);
  button('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer[open]'));
  await wait(async()=>{const stats=await invoke('preview_read_stats');return stats.viewerSampleLeases===0&&stats.viewerValidationActive===0;});
  assert((await invoke('get_download_tasks',{before:null})).items.length===0);
  decoded=1;posts=1;stage='viewer-sample-live-complete';passed=true;
 }catch(error){if(['sample_view_timeout','sample_view_assertion'].includes(error?.message))stage+='-'+error.message;}
 cancelAnimationFrame(frame);
 const report={passed,mode:'live',posts,decoded,stage,alert:'',connection:'explicit-sample-render-visible-dom',snapshots:{framesMs,operations,width:innerWidth,height:innerHeight,dpr:devicePixelRatio}};
 try {await invoke('finish_smoke',{report});}
 catch {await invoke('finish_smoke',{report:{passed:false,mode:'live',posts:0,decoded:0,stage:stage+'-receipt-rejected',alert:'',connection:'explicit-sample-render-visible-dom'}});}
})();
