// 仅新XDG／离线样本，固定400ms收藏写入，成功与首次失败单变量对照。
(async()=>{
 const mode=__VIEWER_NAVIGATION_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const action=name=>document.querySelector(`[data-action="${name}"]`),pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+15000;while(Date.now()<until){if(await fn())return;await pause(20);}throw new Error('navigation_timeout');};
 const assert=value=>{if(!value)throw new Error('navigation_assertion');};
 const current=()=>Number(document.querySelector('.viewer-bottom strong')?.textContent.match(/#([0-9]+)/)?.[1]);
 const query={site:'yandere',rating:'all',tag:null,before:null,limit:24};
 let stage=mode,passed=false;
 try{
  await wait(()=>document.querySelectorAll('.post-card').length===3&&document.querySelector('[data-grid-index="0"] img[data-decoded="true"]'));
  assert(document.visibilityState==='visible');const ids=[...document.querySelectorAll('.post-card')].map(row=>Number(row.dataset.postId));
  document.querySelector('[data-grid-index="0"]').click();await wait(()=>action('toggle-favorite')&&!action('toggle-favorite').disabled&&document.querySelector('.image-viewer img[data-decoded="true"]'));
  assert(current()===ids[0]);stage=mode+'-pending';action('toggle-favorite').click();await pause(20);
  assert(action('toggle-favorite').disabled);document.querySelector('.image-next').click();await pause(100);
  if(current()!==ids[0]){
   await pause(450);
   const lost=mode.endsWith('failure')&&!document.querySelector('.image-viewer [role="alert"]')&&(await invoke('get_local_favorites',{query})).items.length===0;
   throw new Error(lost?'navigation_lost_failure':'navigation_early');
  }
  if(mode.endsWith('failure')){
   stage=mode+'-failed';await wait(()=>document.querySelector('.image-viewer [role="alert"]')&&action('retry-favorite-state'));await pause(50);
   assert(action('toggle-favorite').disabled);action('retry-favorite-state').click();await wait(()=>!action('toggle-favorite').disabled);
   assert(current()===ids[0]&&action('toggle-favorite').getAttribute('aria-pressed')==='false');
   assert((await invoke('get_local_favorites',{query})).items.length===0);
  }else{
   // 连续方向可以合并到最后目标，反向返回不会短暂访问第三张。
   document.querySelector('.image-next').click();await pause(20);document.querySelector('.image-previous').click();await pause(20);
   assert(current()===ids[0]&&document.querySelector('[data-status="viewer-navigation-wait"]'));
   stage=mode+'-committed';await wait(()=>current()===ids[1]&&action('toggle-favorite')&&!action('toggle-favorite').disabled);
   const page=await invoke('get_local_favorites',{query});assert(page.items.length===1&&page.items[0].postId===ids[0]);
  }
  stage=mode+'-close-priority';action('toggle-favorite').click();await pause(20);assert(action('toggle-favorite').disabled);
  document.querySelector('.image-next').click();action('close-viewer').click();await pause(100);
  assert(document.querySelector('.image-viewer[open]'));
  await wait(()=>!document.querySelector('.image-viewer[open]'));
  const favorites=(await invoke('get_local_favorites',{query})).items;
  assert(favorites.length===(mode.endsWith('failure')?1:2));
  const history=await invoke('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:24}});
  assert(history.items.length===(mode.endsWith('failure')?1:2));assert(!history.items.some(item=>item.post.postId===ids[2]));
  passed=true;stage=mode+'-complete';
 }catch(error){if(['navigation_timeout','navigation_assertion','navigation_early','navigation_lost_failure'].includes(error?.message))stage+='-'+error.message;}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:document.querySelectorAll('.post-card').length,decoded:0,stage,alert:'',connection:'pending-local-write-navigation-order'}});
})();
