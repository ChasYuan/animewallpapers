// 仅离线专属XDG：原生WebKit合成PNG，不把图像经IPC回传。
(async()=>{
 const invoke=window.__TAURI_INTERNALS__.invoke;
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const end=Date.now()+25000;while(Date.now()<end){if(await fn())return;await pause(50);}throw new Error('render_timeout');};
 const settle=async()=>{await new Promise(requestAnimationFrame);await new Promise(requestAnimationFrame);await pause(100);};
 const decoded=img=>img?.dataset.decoded==='true'&&img.complete&&img.naturalWidth>0&&img.naturalHeight>0;
 const action=name=>document.querySelector(`[data-action="${name}"]`);
 const live=__LIVE_RENDER__;
 let stage='render-setup',passed=false,posts=0;
 try{
  if(live){
   await wait(()=>action('settings')&&action('latest')&&!action('latest').disabled);
   action('settings').click();
   const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
   await wait(async()=>(await invoke('get_settings')).rating==='safe');
   const mode=document.querySelector('[data-setting="mode"]');mode.value='live';mode.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('.settings-panel').close();
  }
  await wait(()=>[...document.querySelectorAll('.post-card img')].filter(decoded).length>=3);
  if(document.visibilityState!=='visible')throw new Error('render_hidden');
  const first=live?[...document.querySelectorAll('.post-card img')].find(img=>decoded(img)&&img.closest('.post-card')?.dataset.sampleDownload==='true'):document.querySelector('.post-card img');
  if(!first)throw new Error('render_no_sample');
  const chosenPost=Number(first.closest('.post-card').dataset.postId);
  first.scrollIntoView({block:'center',inline:'nearest'});
  const capture=async(name,img)=>{
   await settle();const rect=img.getBoundingClientRect();
   const fit=Math.min(rect.width/img.naturalWidth,rect.height/img.naturalHeight);
   const width=img.naturalWidth*fit,height=img.naturalHeight*fit;
   const clip=(img.closest('.viewer-stage')??img.closest('.grid-viewport')).getBoundingClientRect();
   const info=img.closest('.post-card')?.querySelector('.info')?.getBoundingClientRect();
   const bottom=Math.min(clip.bottom,info?.top??clip.bottom);
   const geometry={x:rect.x+(rect.width-width)/2,y:rect.y+(rect.height-height)/2,width,height,viewportWidth:innerWidth,viewportHeight:innerHeight,
    clipX:clip.x,clipY:clip.y,clipWidth:clip.width,clipHeight:bottom-clip.y,dpr:devicePixelRatio};
   await invoke('capture_render_validation',{capture:name,geometry});
  };
  stage='render-grid';await capture('grid',first);
  first.closest('button.preview').click();
  await wait(()=>decoded(document.querySelector('.image-viewer img'))&&!action('zoom-in').disabled);
  const image=document.querySelector('.image-viewer img');
  stage='render-viewer';await capture('viewer',image);
  if(live){
   const reference=async(kind,img)=>{
    const receipt=await invoke('save_render_reference',{kind,resource:decodeURIComponent(new URL(img.src).pathname.slice(1))});
    if(receipt.postId!==chosenPost||receipt.kind!==kind)throw new Error('render_reference_identity');
   };
   stage='render-preview-reference';await reference('preview',image);
   stage='render-sample-load';action('view-sample').click();
   await wait(()=>document.querySelector('[data-viewer-quality]')?.dataset.viewerQuality==='sample');
   const high=document.querySelector('.image-viewer img[data-quality="sample"]');
   await capture('sample',high);stage='render-sample-reference';await reference('sample',high);
  }
  const visibleImage=live?document.querySelector('.image-viewer img[data-quality="sample"]'):image;
  stage='render-zoom';action('zoom-in').click();
  await wait(()=>Number(document.querySelector('.viewer-surface').dataset.zoom)>1);
  await capture('zoom',visibleImage);
  stage='render-hidden-control';visibleImage.style.visibility='hidden';
  await capture('hidden',visibleImage);
  visibleImage.style.removeProperty('visibility');
  if(live){action('view-preview').click();await wait(()=>document.querySelector('[data-viewer-quality]')?.dataset.viewerQuality==='preview');}
  action('fit-image').click();
  await wait(()=>Number(document.querySelector('.viewer-surface').dataset.zoom)===1);
  stage='render-return';await capture('returned',image);
  stage='render-duplicate';let duplicate=false;
  try {await capture('returned',image);}catch {duplicate=true;}
  if(!duplicate)throw new Error('render_duplicate_accepted');
  stage='render-close';action('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer'));
  if((await invoke('get_download_tasks',{before:null})).items.length)throw new Error('render_download_created');
  posts=document.querySelectorAll('.post-card').length;stage='render-complete';passed=true;
 }catch(error){if(['render_timeout','render_hidden','render_duplicate_accepted','render_download_created','render_no_sample','render_reference_identity'].includes(error?.message))stage+='-'+error.message;}
 await invoke('finish_smoke',{report:{passed,mode:live?'live':'offline',posts,decoded:passed?3:0,stage,alert:'',connection:live?'native-webkit-composited-safe-live':'native-webkit-composited-offline-fixture'}});
})();
