// 独立XDG：真实原生目录对话框的合成响应，不访问源站或日常目录。
(async () => {
  const mode=__EXPORT_DIRECTORY_MODE__,invoke=window.__TAURI_INTERNALS__.invoke;
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(40);}throw new Error('export_timeout');};
  const assert=value=>{if(!value)throw new Error('export_assertion');};
  const action=name=>document.querySelector(`[data-action="${name}"]`);
  let stage=mode,passed=false;
  try {
    await wait(()=>action('settings')&&!action('settings').disabled&&document.querySelectorAll('.post-card').length===3&&document.querySelectorAll('.post-card img').length===3&&[...document.querySelectorAll('.post-card img')].every(img=>img.dataset.decoded==='true'));
    assert(document.visibilityState==='visible');
    if(mode==='favorites-export-directory-save') await invoke('seed_favorite_batch');
    const read=site=>invoke('get_local_favorites',{query:{site,rating:'all',tag:null,before:null,limit:48}});
    assert((await read('yandere')).items.length===30&&(await read('konachan')).items.length===1);
    action('settings').click();
    const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
    await wait(async()=>(await invoke('get_settings')).rating==='safe'&&!rating.disabled);
    document.querySelector('.settings-panel').close();
    action('local-favorites').click();
    await wait(()=>action('export-favorites')&&!action('export-favorites').disabled);
    const original=await invoke('get_favorite_export_directory');
    assert(!original.external&&original.canChoose&&original.directory.endsWith('/collection-exports'));
    const before=JSON.stringify([await read('yandere'),await read('konachan'),await invoke('get_settings'),await invoke('get_download_directory')]);
    const exportOnce=async expected=>{
      const previous=document.querySelector('[data-setting="favorite-export-path"]')?.value;
      action('export-favorites').click();await pause(40);
      await wait(()=>!action('export-favorites').disabled&&document.querySelector('[data-setting="favorite-export-path"]')?.value!==previous&&document.querySelector('[data-setting="favorite-export-path"]')?.value);
      const path=document.querySelector('[data-setting="favorite-export-path"]').value;
      assert(path.startsWith(expected.directory+'/local-favorites-v1-')&&path.endsWith('.json')&&!path.includes('/proc/self/'));
      assert(document.querySelector('[data-status="favorite-export-result"]').textContent.includes('31'));
    };
    if(mode==='favorites-export-directory-save'||mode==='favorites-export-directory-cancel') {
      stage=mode+'-native';action('choose-favorite-export-directory').click();await pause(60);
      await wait(()=>!action('choose-favorite-export-directory').disabled);
      const selected=await invoke('get_favorite_export_directory');
      if(mode.endsWith('-cancel')) {
        assert(JSON.stringify(selected)===JSON.stringify(original));
      } else {
        assert(selected.external&&selected.directory.endsWith('/favorite-export-selection-smoke'));
        assert(document.querySelector('[data-setting="favorite-export-directory"]').value===selected.directory);
        await exportOnce(selected);await exportOnce(selected);
        action('default-favorite-export-directory').click();await pause(40);
        await wait(()=>!action('export-favorites').disabled&&document.querySelector('[data-setting="favorite-export-directory"]').value===original.directory);
        assert(!(await invoke('get_favorite_export_directory')).external);
        await exportOnce(original);
      }
    } else { await exportOnce(original); }
    assert(before===JSON.stringify([await read('yandere'),await read('konachan'),await invoke('get_settings'),await invoke('get_download_directory')]));
    assert(!document.querySelector('.favorites-panel [role="alert"]'));
    passed=true;stage=mode+'-complete';
  } catch(error) {
    const code=typeof error?.code==='string'&&/^[a-z_]{1,64}$/.test(error.code)?error.code:null;
    stage+='-'+(code??(['export_timeout','export_assertion'].includes(error?.message)?error.message:'unexpected-error'));
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:document.querySelectorAll('.post-card').length,decoded:[...document.querySelectorAll('.post-card img')].filter(img=>img.dataset.decoded==='true').length,stage,alert:'',connection:'native-export-directory-synthetic-response'}});
})();
