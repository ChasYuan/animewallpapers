// 仅专属smoke构建；Python只将本批固定目录临时改为只读，不改日常目录。
(async () => {
  const mode = '__DOWNLOAD_MODE__';
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = value => { if (!value) throw new Error('permissions_assertion'); };
  const wait = async fn => { const until = Date.now()+30000; while(Date.now()<until) { if(await fn()) return; await pause(100); } throw new Error('permissions_timeout'); };
  let passed=false, stage=mode, posts=0, decoded=0;
  try {
    await wait(() => button('downloads') && !button('downloads').disabled);
    assert(document.visibilityState === 'visible');
    if(mode.endsWith('-fail')) {
      stage=mode+'-choose'; button('downloads').click();
      await wait(() => button('choose-download-directory') && !button('choose-download-directory').disabled);
      button('choose-download-directory').click();
      await wait(async () => (await invoke('get_download_directory')).endsWith('/directory-selection-smoke'));
      await wait(() => !button('remember-download-directory').disabled);
      button('remember-download-directory').click();
      await wait(async () => (await invoke('get_download_directory_preferences')).remembered);
      await wait(() => !button('remember-download-directory').disabled);
      button('close-downloads').click();
      stage=mode+'-live'; button('settings').click();
      await wait(() => document.querySelector('[data-setting="rating"]'));
      const rating=document.querySelector('[data-setting="rating"]');
      rating.value='safe'; rating.dispatchEvent(new Event('change',{bubbles:true}));
      await wait(async () => (await invoke('get_settings')).rating==='safe');
      const live=document.querySelector('[data-setting="mode"]');
      live.value='live'; live.dispatchEvent(new Event('change',{bubbles:true}));
      document.querySelector('.settings-panel').close();
      await wait(() => [...document.querySelectorAll('.post-card img')].some(img=>img.dataset.decoded==='true' && img.closest('.post-card')?.dataset.sampleDownload==='true'));
      const img=[...document.querySelectorAll('.post-card img')].find(img=>img.dataset.decoded==='true' && img.closest('.post-card')?.dataset.sampleDownload==='true');
      decoded=1; img.closest('button.preview').click();
      await wait(() => button('save-sample') && !button('save-sample').disabled);
      stage=mode+'-save'; button('save-sample').click();
      await wait(async () => (await invoke('get_download_tasks',{before:null})).items[0]?.state==='paused');
      button('close-viewer').click(); await wait(() => !document.querySelector('.image-viewer[open]')); button('downloads').click();
      await wait(() => document.querySelector('[data-download-error="download_permission"]'));
      assert(document.querySelector('[data-download-error="download_permission"]').textContent.includes('没有写入权限'));
      const tasks=(await invoke('get_download_tasks',{before:null})).items;
      assert(tasks.length===1 && tasks[0].errorCode==='download_permission' && tasks[0].needsVerification && tasks[0].committedBytes===0 && tasks[0].sha256?.length===64);
      assert(tasks[0].destination.startsWith((await invoke('get_download_directory'))+'/'));
      assert(button('open-download-file').disabled);
    } else {
      stage=mode+'-recovery'; button('downloads').click();
      await wait(async () => !(await invoke('get_download_recovery')).running);
      await wait(() => button('remember-download-directory') && !button('remember-download-directory').disabled);
      const tasks=(await invoke('get_download_tasks',{before:null})).items;
      assert((await invoke('get_download_directory_preferences')).remembered);
      if(mode.endsWith('-restore')) {
        const recovery=await invoke('get_download_recovery');
        assert(tasks.length===1 && tasks[0].errorCode==='file_missing' && !tasks[0].needsVerification && tasks[0].state==='paused');
        assert(recovery.missing===1 && recovery.checked===1 && recovery.skipped===0);
        await wait(() => button('open-download-file')?.disabled && button('retry-download')?.disabled);
      } else if(mode.endsWith('-revoke')) {
        assert(tasks.length===2 && tasks.every(task=>task.state==='completed' && !task.needsVerification));
        stage=mode+'-forget'; button('remember-download-directory').click();
        await wait(async () => !(await invoke('get_download_directory_preferences')).remembered);
        await wait(() => !button('remember-download-directory').disabled);
        assert((await invoke('get_download_tasks',{before:null})).items.length===2);
      } else throw new Error('permissions_assertion');
      assert((await invoke('preview_read_stats')).networkAttempts===0);
    }
    posts=(await invoke('get_download_tasks',{before:null})).items.length;
    assert(document.visibilityState==='visible'); stage=mode+'-complete'; passed=true;
  } catch(error) { if(['permissions_assertion','permissions_timeout'].includes(error?.message)) stage+='-'+error.message; }
  await invoke('finish_smoke',{report:{passed,mode:mode.endsWith('-fail')?'live':'offline',posts,decoded,stage,alert:'',connection:'isolated-linux-directory-mode-0555'}});
})();
