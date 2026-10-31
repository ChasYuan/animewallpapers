// 单张已知Safe图片，实际连接方式、按ID元数据及CDN预览；不使用账号。
(async()=>{
 const invoke=window.__TAURI_INTERNALS__.invoke,action=name=>document.querySelector(`[data-action="${name}"]`);
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+25000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('thumbnail_timeout');};
 const assert=value=>{if(!value)throw new Error('thumbnail_assertion');};
 let stage='favorite-thumbnails-live',passed=false;
 try{
  await wait(()=>action('settings')&&document.querySelector('img[data-decoded="true"]'));assert(document.visibilityState==='visible');
  action('settings').click();const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
  await wait(async()=>(await invoke('get_settings')).rating==='safe'&&!rating.disabled);
  const mode=document.querySelector('[data-setting="mode"]');mode.value='live';mode.dispatchEvent(new Event('change',{bubbles:true}));document.querySelector('.settings-panel').close();
  await wait(()=>document.querySelector('.grid-viewport')?.getAttribute('aria-busy')==='false');
  stage='favorite-thumbnails-live-import';action('local-favorites').click();await wait(()=>document.querySelector('.favorites-list')?.getAttribute('aria-busy')==='false');
  const transfer=new DataTransfer();transfer.items.add(new File([JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:[{site:'yandere',postId:1270237,width:100,height:200,uploader:'收藏缩略图夹具',contentRating:'safe',aggregateScore:5,tags:['thumbnail_fixture']}]})],'favorite-previews.json',{type:'application/json'}));
  const input=document.querySelector('[data-setting="favorite-import-file"]');input.files=transfer.files;input.dispatchEvent(new Event('change',{bubbles:true}));
  await wait(()=>action('confirm-favorite-import')&&!action('confirm-favorite-import').disabled);action('confirm-favorite-import').click();
  await wait(()=>document.querySelectorAll('[data-favorite-id]').length===1&&!action('load-favorite-thumbnails').disabled);
  stage='favorite-thumbnails-live-read';action('load-favorite-thumbnails').click();
  await wait(()=>document.querySelector('[data-favorite-thumbnail] img[data-decoded="true"]'));
  const image=document.querySelector('[data-favorite-thumbnail] img');assert(image.naturalWidth>0&&image.naturalHeight>0&&image.src.includes('favorite-preview-'));
  assert(!document.querySelector('[data-thumbnail-error]'));
  const page=await invoke('get_local_favorites',{query:{site:'yandere',rating:'all',tag:null,before:null,limit:24}});
  assert(page.items.length===1&&page.items[0].width===100&&page.items[0].height===200&&page.items[0].aggregateScore===5&&page.items[0].uploader==='收藏缩略图夹具');
  stage='favorite-thumbnails-live-cancel';action('cancel-favorite-thumbnails').click();await wait(()=>!document.querySelector('[data-favorite-thumbnail]'));action('close-favorites').click();await wait(()=>!document.querySelector('.favorites-panel'));
  passed=true;stage='favorite-thumbnails-live-complete';
 }catch(error){if(['thumbnail_timeout','thumbnail_assertion'].includes(error?.message))stage+='-'+error.message;else if(/^[a-z_]{1,32}$/.test(error?.code??''))stage+='-'+error.code;}
 await invoke('finish_smoke',{report:{passed,mode:'live',posts:document.querySelectorAll('.post-card').length,decoded:passed?1:0,stage,alert:'',connection:'favorite-single-safe-live-api-cdn-preview'}});
})();
