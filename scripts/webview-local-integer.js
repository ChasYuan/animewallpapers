// v1数字原文通过文件导入；不能先用JSON.parse把大ID舍入后再构造夹具。
(async()=>{
 const mode=__LOCAL_INTEGER_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
 const a='9007199254740993',b='9007199254740992',maximum='9223372036854775807';
 const action=name=>document.querySelector(`[data-action="${name}"]`),row=id=>document.querySelector(`[data-favorite-id="${id}"]`);
 const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
 const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(40);}throw new Error('integer_timeout');};
 const assert=value=>{if(!value)throw new Error('integer_assertion');};
 const read=site=>invoke('get_local_favorites',{query:{site,rating:'all',tag:null,before:null,limit:48}});
 let stage=mode,passed=false;
 try{
  await wait(()=>action('local-favorites')&&!action('local-favorites').disabled);assert(document.visibilityState==='visible');action('local-favorites').click();
  await wait(()=>document.querySelector('.favorites-list')?.getAttribute('aria-busy')==='false'&&action('export-favorites')&&!action('export-favorites').disabled);
  const exportOnce=async count=>{
   const old=document.querySelector('[data-setting="favorite-export-path"]')?.value;
   action('export-favorites').click();await pause(40);
   await wait(()=>!action('export-favorites').disabled&&document.querySelector('[data-setting="favorite-export-path"]')?.value&&document.querySelector('[data-setting="favorite-export-path"]').value!==old);
   assert(document.querySelector('[data-status="favorite-export-result"]').textContent.includes(String(count)));
  };
  if(mode==='local-integer-import'){
   stage=mode+'-file';
   const item=(site,id)=>`{"site":"${site}","postId":${id},"width":100,"height":200,"uploader":"测试","contentRating":"safe","aggregateScore":${id===maximum?'-9223372036854775808':'5'},"tags":["integer_fixture"]}`;
   const ids=[a,b,maximum,...Array.from({length:23},(_,i)=>String(i+1))];
   const json=`{"format":"anime-wallpaper.local-favorites","version":1,"items":[${[...ids.map(id=>item('yandere',id)),item('konachan',a)].join(',')}]}`;
   const transfer=new DataTransfer();transfer.items.add(new File([json],'local-integer-v1.json',{type:'application/json'}));
   const input=document.querySelector('[data-setting="favorite-import-file"]');input.files=transfer.files;input.dispatchEvent(new Event('change',{bubbles:true}));
   await wait(()=>action('confirm-favorite-import')&&!action('confirm-favorite-import').disabled);action('confirm-favorite-import').click();
   await wait(()=>row(a)&&row(b)&&row(maximum)&&document.querySelectorAll('[data-favorite-id]').length===24&&!action('favorites-next').disabled);
   const records=(await read('yandere')).items;assert(records[0].postId===a&&records[1].postId===b&&records[2].postId===maximum&&records[2].aggregateScore==='-9223372036854775808');
   assert(row(maximum).textContent.includes('-9223372036854775808'));await exportOnce(27);
   stage=mode+'-pages';action('favorites-next').click();await wait(()=>row(22)&&row(23)&&document.querySelectorAll('[data-favorite-id]').length===2);action('favorites-previous').click();await wait(()=>row(a)&&row(b));
   stage=mode+'-reopen';row(a).querySelector('[data-action="reopen-favorite"]').click();await wait(()=>action('cancel-reopen')&&document.querySelector('.favorite-batch-review [role="alert"]'));
   assert(document.querySelector('.favorite-batch-review').textContent.includes(a));action('cancel-reopen').click();await wait(()=>!action('cancel-reopen'));
   stage=mode+'-single';row(a).querySelector('[data-action="remove-favorite"]').click();await wait(()=>!row(a)&&row(b)&&!action('refresh-favorites').disabled);
   assert((await read('konachan')).items[0].postId===a);
   stage=mode+'-batch';for(const id of [b,maximum,'1'])row(id).querySelector('[data-action="select-favorite"]').click();
   await wait(()=>!action('review-favorite-batch').disabled);action('review-favorite-batch').click();await wait(()=>action('confirm-favorite-batch'));assert(document.querySelector('[data-status="favorite-batch-review"]').textContent.includes(maximum));
   action('confirm-favorite-batch').click();await wait(()=>!row(b)&&!row(maximum)&&!row(1)&&!action('refresh-favorites').disabled);await exportOnce(23);
  }
  const remaining=(await read('yandere')).items;assert(remaining.length===22&&remaining.every(item=>typeof item.postId==='number'&&item.postId>=2&&item.postId<=23));
  assert((await read('konachan')).items[0].postId===a);
  if(mode==='local-integer-restore')await exportOnce(23);
  assert(!document.querySelector('.favorites-panel [role="alert"]'));passed=true;stage=mode+'-complete';
 }catch(error){if(['integer_timeout','integer_assertion'].includes(error?.message))stage+='-'+error.message;}
 await invoke('finish_smoke',{report:{passed,mode:'offline',posts:document.querySelectorAll('.post-card').length,decoded:0,stage,alert:'',connection:'lossless-local-id-v1-file-native-ipc'}});
})();
