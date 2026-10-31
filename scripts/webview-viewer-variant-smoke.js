// ANIMEWALLPAPER_VIEWER_VARIANT_SMOKE_V2；仅独立XDG，真实Safe公开正文，不使用账号。
(async()=>{
 const invoke=window.__TAURI_INTERNALS__.invoke,button=name=>document.querySelector(`[data-action="${name}"]`);
 const kind='__VIEWER_VARIANT__',postId=__VIEWER_POST__;
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+25000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('variant_timeout');};
 const assert=value=>{if(!value)throw new Error('variant_assertion');};
 const decoded=img=>img?.dataset.decoded==='true'&&img.complete&&img.naturalWidth>0;
 const image=quality=>document.querySelector(`.image-viewer img[data-quality="${quality}"]`);
 const settle=async()=>{await new Promise(requestAnimationFrame);await new Promise(requestAnimationFrame);await pause(100);};
 const capture=async(name,img)=>{
  await settle();const rect=img.getBoundingClientRect(),fit=Math.min(rect.width/img.naturalWidth,rect.height/img.naturalHeight);
  const width=img.naturalWidth*fit,height=img.naturalHeight*fit,clip=img.closest('.viewer-stage').getBoundingClientRect();
  await invoke('capture_render_validation',{capture:name,geometry:{x:rect.x+(rect.width-width)/2,y:rect.y+(rect.height-height)/2,width,height,
   viewportWidth:innerWidth,viewportHeight:innerHeight,clipX:clip.x,clipY:clip.y,clipWidth:clip.width,clipHeight:clip.height,dpr:devicePixelRatio}});
 };
 const reference=async(quality,img)=>{
  const result=await invoke('save_render_reference',{kind:quality,resource:decodeURIComponent(new URL(img.src).pathname.slice(1))});
  assert(result.postId===postId&&result.kind===quality&&result.width===img.naturalWidth&&result.height===img.naturalHeight);
 };
 const idle=async()=>{const stats=await invoke('preview_read_stats');return stats.viewerSampleLeases===0&&stats.viewerValidationActive===0;};
 let passed=false,stage='viewer-variant-setup',posts=0,decodedCount=0;
 try{
  await wait(()=>button('settings')&&button('latest')&&!button('latest').disabled);assert(document.visibilityState==='visible');
  button('settings').click();
  const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
  await wait(async()=>(await invoke('get_settings')).rating==='safe');
  const mode=document.querySelector('[data-setting="mode"]');mode.value='live';mode.dispatchEvent(new Event('change',{bubbles:true}));
  const path=document.querySelector('[data-setting="connection"]');path.value='api';path.dispatchEvent(new Event('change',{bubbles:true}));
  document.querySelector('.settings-panel').close();await wait(()=>!button('latest').disabled);
  stage='viewer-variant-known-post';
  const reopened=await invoke('reopen_saved_post',{key:{site:'yandere',postId},mode:'live',connection:'api'});
  assert(reopened.post.postId===postId&&reopened.post.contentRating==='safe');
  await invoke('add_local_favorite',{token:reopened.post.previewToken});
  button('local-favorites').click();
  await wait(()=>document.querySelector(`[data-favorite-id="${postId}"] [data-action="reopen-favorite"]`));
  document.querySelector(`[data-favorite-id="${postId}"] [data-action="reopen-favorite"]`).click();
  await wait(()=>decoded(image('preview'))&&button('view-'+kind)&&!button('view-'+kind).disabled);
  const low=image('preview'),lowSource=low.src;
  stage='viewer-variant-preview';await capture('viewer',low);await reference('preview',low);
  stage='viewer-variant-'+kind;button('view-'+kind).click();
  assert(document.querySelector('[data-viewer-quality]').dataset.viewerQuality==='preview');
  await wait(()=>document.querySelector('[data-viewer-quality]')?.dataset.viewerQuality===kind&&decoded(image(kind)));
  const high=image(kind);assert(low.isConnected&&low.src===lowSource&&getComputedStyle(low).visibility==='hidden');
  const variant=reopened.post.imageVariants.find(image=>image.kind===kind),large=kind==='original'&&['jpg','jpeg'].includes(variant?.format);
  assert(high.naturalWidth<=(large?6144:4096)&&high.naturalHeight<=(large?6144:4096)&&high.naturalWidth*high.naturalHeight<=(large?24:16)*1024*1024);
  assert((await invoke('preview_read_stats')).viewerSampleLeases===1);
  assert(button('view-sample').disabled&&button('view-jpeg').disabled&&button('view-original').disabled);
  await capture(kind,high);await reference(kind,high);
  stage='viewer-variant-zoom';button('zoom-in').click();await wait(()=>Number(document.querySelector('.viewer-surface').dataset.zoom)>1);await capture('zoom',high);
  stage='viewer-variant-hidden';high.style.visibility='hidden';await capture('hidden',high);high.style.removeProperty('visibility');
  stage='viewer-variant-return';button('view-preview').click();await wait(idle);await wait(()=>document.querySelector('[data-viewer-quality]').dataset.viewerQuality==='preview');
  assert(low.isConnected&&low.src===lowSource&&!image(kind));await capture('returned',low);
  let duplicate=false;try{await capture('returned',low);}catch{duplicate=true;}assert(duplicate);
  await wait(()=>button('toggle-favorite')&&!button('toggle-favorite').disabled);button('toggle-favorite').click();
  await wait(()=>button('toggle-favorite').getAttribute('aria-pressed')==='false'&&!button('toggle-favorite').disabled);
  stage='viewer-variant-cancel';button('view-'+kind).click();await wait(async()=>(await invoke('preview_read_stats')).viewerSampleLeases===1);button('view-preview').click();await wait(idle);
  stage='viewer-variant-close-loading';button('view-'+kind).click();await wait(async()=>(await invoke('preview_read_stats')).viewerSampleLeases===1);
  button('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer[open]'));await wait(idle);
  assert((await invoke('get_download_tasks',{before:null})).items.length===0);
  passed=true;posts=1;decodedCount=1;stage='viewer-variant-complete';
 }catch(error){if(['variant_timeout','variant_assertion'].includes(error?.message))stage+='-'+error.message;}
 await invoke('finish_smoke',{report:{passed,mode:'live',posts,decoded:decodedCount,stage,alert:'',connection:'explicit-safe-'+kind+'-webkit-composited'}});
})();
