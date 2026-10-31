// 单ID离线读取／原生WebView解码；不把DOM事件当实体键盘或源站正文证据。
(async()=>{
 const mode=__FAVORITE_PREVIEW_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const action=name=>document.querySelector(`[data-action="${name}"]`),row=id=>document.querySelector(`[data-favorite-id="${id}"]`);
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+20000;while(Date.now()<until){if(await fn())return;await pause(40);}throw new Error('thumbnail_timeout');};
 const assert=value=>{if(!value)throw new Error('thumbnail_assertion');};
 const stats=()=>invoke('preview_read_stats');
 const query={site:'yandere',rating:'all',tag:null,before:null,limit:24};
 let stage=mode,passed=false;
 try{
  await wait(()=>action('local-favorites')&&!action('local-favorites').disabled&&document.querySelector('img[data-decoded="true"]'));
  assert(document.visibilityState==='visible');action('local-favorites').click();
  await wait(()=>document.querySelector('.favorites-list')?.getAttribute('aria-busy')==='false');
  if(mode==='favorite-thumbnails'){
   stage=mode+'-file';
   const make=(site,id)=>({site,postId:id,width:100,height:200,uploader:'收藏缩略图夹具',contentRating:'safe',aggregateScore:5,tags:['thumbnail_fixture']});
   const transfer=new DataTransfer();transfer.items.add(new File([JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:[1270237,...Array.from({length:25},(_,i)=>i+1)].map(id=>make('yandere',id)).concat([make('konachan',1270237)])})],'favorite-previews.json',{type:'application/json'}));
   const input=document.querySelector('[data-setting="favorite-import-file"]');input.files=transfer.files;input.dispatchEvent(new Event('change',{bubbles:true}));
   await wait(()=>action('confirm-favorite-import')&&!action('confirm-favorite-import').disabled);action('confirm-favorite-import').click();
   await wait(()=>row(1270237)&&document.querySelectorAll('[data-favorite-id]').length===24&&!action('favorites-next').disabled);
  }else await wait(()=>row(1270237));
  const before=await stats();
  stage=mode+'-load';action('load-favorite-thumbnails').click();
  await wait(()=>!action('load-favorite-thumbnails').disabled&&row(1270237)?.querySelector('img[data-decoded="true"]')&&document.querySelectorAll('[data-thumbnail-error]').length===23);
  const image=row(1270237).querySelector('img');assert(image.naturalWidth>0&&image.naturalHeight>0);
  const first=await stats();assert(first.registeredResources===before.registeredResources+1&&first.networkAttempts===before.networkAttempts);
  const activeToken=image.src;
  stage=mode+'-scope-begin';
  const session=await invoke('begin_favorite_previews',{query});
  stage=mode+'-scope-deny';
  let denied=false;try{await invoke('load_favorite_preview',{session,key:{site:'yandere',postId:999999},mode:'offline',connection:'auto'});}catch{denied=true;}assert(denied);
  stage=mode+'-scope-cancel';
  await invoke('cancel_favorite_previews',{session});
  stage=mode+'-scope-reload';
  action('load-favorite-thumbnails').click();await wait(()=>!action('load-favorite-thumbnails').disabled&&row(1270237)?.querySelector('img[data-decoded="true"]')?.src&&row(1270237).querySelector('img').src!==activeToken);
  assert(row(1270237).querySelector('img').src!==activeToken);
  stage=mode+'-narrow';await invoke('resize_layout_smoke',{width:400,height:700});await pause(250);
  const dialog=document.querySelector('.favorites-panel');assert(dialog.scrollWidth<=dialog.clientWidth+1);
  row(1270237).scrollIntoView({block:'center'});const box=row(1270237).querySelector('.favorite-thumbnail').getBoundingClientRect();assert(box.width>90&&box.height>80);
  stage=mode+'-page';action('favorites-next').click();await wait(()=>row(24)&&row(25)&&document.querySelectorAll('[data-favorite-id]').length===2&&!action('load-favorite-thumbnails').disabled);
  assert(!document.querySelector('[data-favorite-thumbnail]'));await wait(async()=>(await stats()).registeredResources===before.registeredResources);
  action('load-favorite-thumbnails').click();await wait(()=>!action('load-favorite-thumbnails').disabled&&document.querySelectorAll('[data-thumbnail-error]').length===2);
  action('cancel-favorite-thumbnails').click();await wait(()=>!document.querySelector('[data-favorite-thumbnail]'));
  action('favorites-previous').click();await wait(()=>row(1270237)&&!action('load-favorite-thumbnails').disabled);
  stage=mode+'-rapid-close';action('load-favorite-thumbnails').click();action('close-favorites').click();
  await wait(()=>!document.querySelector('.favorites-panel'));await wait(async()=>(await stats()).registeredResources===before.registeredResources);
  const page=await invoke('get_local_favorites',{query:{...query,limit:48}});assert(page.items.length===26&&page.items.every(item=>item.aggregateScore===5&&item.width===100&&item.height===200));
  const other=await invoke('get_local_favorites',{query:{...query,site:'konachan',limit:48}});assert(other.items.length===1);
  assert((await stats()).networkAttempts===before.networkAttempts);passed=true;stage=mode+'-complete';
 }catch(error){if(['thumbnail_timeout','thumbnail_assertion'].includes(error?.message))stage+='-'+error.message;else if(/^[a-z_]{1,32}$/.test(error?.code??''))stage+='-'+error.code;}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:document.querySelectorAll('.post-card').length,decoded:0,stage,alert:'',connection:'favorite-page-scoped-preview-native-webview'}});
})();
