// ANIMEWALLPAPER_HISTORY_INTEGER_V1：真实隔离SQLite、两类历史大游标／元数据与重启，无源站。
(async()=>{
  const mode=__HISTORY_INTEGER_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async test=>{const until=performance.now()+12000;while(!await test()){if(performance.now()>until)throw Error('history-integer-timeout');await pause(30);}};
  const action=name=>document.querySelector(`[data-action="${name}"]`);
  let stage=mode,passed=false,checks=0;
  const assert=value=>{if(!value)throw Error('history-integer-assertion');checks++;};
  try{
    await wait(()=>action('refresh-list')&&!action('refresh-list').disabled);
    assert(document.visibilityState==='visible');
    if(mode==='history-integer-seed') {
      await invoke('history_list_smoke_control',{control:'seed'});
      assert((await invoke('get_search_history',{query:{before:null,limit:48}})).items.length===25);
      assert((await invoke('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:48}})).items.length===25);
    }else{
      const legacy=JSON.parse('[9007199254740992,9007199254740993]');assert(legacy[0]===legacy[1]);
      for(const kind of ['search','view']){
        const search=kind==='search',names=search?{open:'search-history',close:'close-history',next:'next-history',previous:'previous-history',refresh:'refresh-history'}:
          {open:'view-history',close:'close-view-history',next:'next-view-history',previous:'previous-view-history',refresh:'refresh-view-history'};
        const rows=()=>[...document.querySelectorAll(search?'[data-history-id]':'[data-view-history-id]')];
        const ids=()=>rows().map(row=>search?row.dataset.historyId:row.dataset.viewHistoryId);
        const idle=async()=>{await pause(0);await wait(()=>action(names.refresh)&&!action(names.refresh).disabled);};
        stage=mode+'-'+kind;action(names.open).click();await idle();
        const first=ids();assert(first.length===20&&new Set(first).size===20&&first.every(id=>BigInt(id)>9007199254740991n));
        assert(!action(names.next).disabled&&!document.querySelector(`[data-status="${kind}-history-error"]`));
        if(!search){
          assert(rows()[0].dataset.viewPostId==='9007199254740993'&&rows()[1].dataset.viewPostId==='9007199254740992');
          assert(rows()[0].textContent.includes('-9223372036854775808'));
          const before=JSON.stringify(await invoke('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:48}}));
          rows()[0].querySelector('[data-action="reopen-history-post"]').click();
          await wait(()=>document.querySelector('[data-status="saved-post-error"]'));
          assert(document.querySelector('[data-status="saved-post-error"]').textContent.includes('暂不能从源站重开'));
          action('cancel-reopen').click();await wait(()=>!action('cancel-reopen'));
          assert(before===JSON.stringify(await invoke('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:48}})));
        }
        action(names.next).click();await idle();const second=ids();
        assert(second.length===5&&second.every(id=>BigInt(id)<BigInt(first.at(-1)))&&action(names.next).disabled);
        action(names.previous).click();await idle();assert(ids().join(',')===first.join(','));
        let rejected=false;const query={before:Number(first[0]),limit:20,...(!search?{site:'yandere',rating:'all'}:{})};
        try{await invoke(search?'get_search_history':'get_view_history',{query});}catch{rejected=true;}
        assert(rejected&&ids().join(',')===first.join(','));
        action(names.close).click();await wait(()=>!action(names.close));
      }
    }
    assert((await invoke('preview_read_stats')).networkAttempts===0);
    passed=true;stage=mode+'-complete';
  }catch(cause){stage+='-'+String(cause?.message||'failure').slice(0,100);}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:'',connection:'lossless-history-ids-isolated-sqlite-no-network'}});
})();
