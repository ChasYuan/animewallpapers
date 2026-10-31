// ANIMEWALLPAPER_SAVED_INTEGER_V1：独立夹具的大ID规则操作与重启；不访问源站。
(async()=>{
  const mode=__SAVED_INTEGER_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const action=(name,root=document)=>root.querySelector(`[data-action="${name}"]`);
  const row=id=>document.querySelector(`[data-saved-id="${id}"]`);
  const input=id=>row(id)?.querySelector('[data-setting="saved-rename-name"]');
  const type=(node,value)=>{node.value=value;node.dispatchEvent(new Event('input',{bubbles:true}));};
  const read=()=>invoke('get_saved_searches');
  const wait=async condition=>{const end=performance.now()+12000;while(!await condition()){if(performance.now()>end)throw Error('saved-integer-timeout');await pause(30);}};
  const idle=async()=>{await pause(0);await wait(()=>!action('reload-saved').disabled);await pause(70);};
  let passed=false,checks=0,stage='saved-integer-ready',diagnostic='';
  const assert=value=>{if(!value)throw Error('saved-integer-assertion');checks++;};
  try{
    await wait(()=>action('saved-searches')&&!action('latest').disabled);
    await wait(async()=>(await invoke('get_settings')).lastSearch!==null);
    if(mode==='saved-integer-seed'){
      assert((await read()).length===0);
      const spec={site:'yandere',rating:'all',page:1,limit:24,tags:['tattoo'],excludedTags:[]};
      await invoke('change_saved_search',{action:{kind:'create',name:'甲',spec}});
      await invoke('change_saved_search',{action:{kind:'create',name:'乙',spec:{...spec,tags:['seifuku']}}});
      assert((await read()).length===2);
    }else{
      const first='9007199254740993',second='9007199254740994',third='9007199254740995';
      action('saved-searches').click();await idle();
      const initial=await read();assert(initial.every(item=>typeof item.id==='string'));
      if(mode==='saved-integer-edit'){
        assert(initial.map(item=>item.id).join(',')===[first,second].join(',')&&row(first)&&row(second));
        stage='saved-integer-independent-drafts';type(input(first),'甲已改名');type(input(second),'乙未提交');
        action('rename-saved',row(first)).focus();action('rename-saved',row(first)).click();await idle();
        assert((await read()).find(item=>item.id===first).name==='甲已改名'&&input(second).value==='乙未提交');
        assert(document.activeElement===action('apply-saved',row(first)));
        stage='saved-integer-home-move-replace';action('home-saved',row(second)).click();await idle();
        assert(action('home-saved',row(second)).getAttribute('aria-pressed')==='true');
        action('move-saved-up',row(second)).click();await idle();
        assert(document.querySelector('[data-saved-id]').dataset.savedId===second&&input(second).value==='乙未提交');
        action('replace-saved',row(first)).click();await idle();assert((await read()).find(item=>item.id===first).spec.tags.length===0);
        stage='saved-integer-delete-exact';action('delete-saved',row(first)).focus();action('delete-saved',row(first)).click();await idle();
        assert(!row(first)&&row(second)&&document.activeElement===action('apply-saved',row(second)));
        assert((await read()).length===1&&(await read())[0].id===second&&(await read())[0].name==='乙');
        stage='saved-integer-autoincrement';type(document.querySelector('[data-setting="saved-name"]'),'新增');
        action('create-saved').focus();action('create-saved').click();await idle();
        assert(row(third)&&document.activeElement===action('apply-saved',row(third))&&input(second).value==='乙未提交');
        for(const kind of ['delete','rename','replace','move','setHome']){
          const before=JSON.stringify(await read());let rejected=false;
          const extra=kind==='rename'?{name:'不得修改'}:kind==='replace'?{spec:{site:'yandere',rating:'all',page:1,limit:24}}:kind==='move'?{direction:'up'}:{};
          try{await invoke('change_saved_search',{action:{kind,id:Number(second),...extra}});}catch{rejected=true;}
          assert(rejected&&JSON.stringify(await read())===before);
        }
        stage='saved-integer-apply-exact';action('apply-saved',row(second)).click();
        await wait(()=>!document.querySelector('.saved-panel').open&&document.querySelector('[data-setting="search"]').value==='seifuku');
        assert((await invoke('get_settings')).homeSearch.tags.join(',')==='seifuku');
      }else{
        assert(mode==='saved-integer-restore'&&initial.map(item=>item.id).join(',')===[second,third].join(','));
        assert(!row(first)&&row(second)&&row(third)&&input(second).value==='乙'&&input(third).value==='新增');
        assert(initial[0].isHome&&initial[0].spec.tags.join(',')==='seifuku');
        assert(document.querySelector('[data-setting="search"]').value==='seifuku');
      }
    }
    assert((await invoke('preview_read_stats')).networkAttempts===0&&document.visibilityState==='visible');
    passed=true;stage=mode+'-complete';
  }catch(error){diagnostic=JSON.stringify({message:String(error?.message).slice(0,150),rules:await read(),alert:document.querySelector('[data-status="saved-error"]')?.textContent});}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'saved-integer-real-storage-zero-network'}});
})();
