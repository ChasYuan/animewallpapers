// 专属smoke构建，真实匿名预览保存与同目录重启；无账号／源站写入。
(async () => {
  const mode = '__DOWNLOAD_MODE__';
  const directoryMode = mode.startsWith('downloads-directory-');
  const jpeg = mode.startsWith('downloads-jpeg-');
  const sample = mode.startsWith('downloads-sample-') || directoryMode;
  const kind = jpeg ? 'jpeg' : sample ? 'sample' : 'preview';
  const livePhase = mode === 'downloads-live' || mode === 'downloads-sample-live' || mode === 'downloads-jpeg-live' || mode === 'downloads-directory-save';
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = value => { if (!value) throw new Error('downloads_assertion'); };
  const wait = async fn => { const until = Date.now() + 30000; while (Date.now() < until) { if (await fn()) return; await pause(100); } throw new Error('downloads_timeout'); };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  let passed = false, stage = mode, posts = 0, decoded = 0, selectedDirectory = '';
  try {
    await wait(() => button('latest') && !button('latest').disabled && button('downloads') && !button('downloads').disabled);
    assert(document.visibilityState === 'visible');
    if (directoryMode) {
      stage = mode + '-directory';
      button('downloads').click();
      await wait(() => button('choose-download-directory') && !button('choose-download-directory').disabled);
      const originalDirectory = await invoke('get_download_directory');
      if (mode.endsWith('-restore')) {
        await wait(async () => !(await invoke('get_download_recovery')).running);
        const status = await invoke('get_download_recovery');
        assert(status.skipped === 1 && status.checked === 0);
        const task = (await invoke('get_download_tasks',{before:null})).items[0];
        assert(task.needsVerification && task.state === 'completed');
        let denied = false;
        try { await invoke('verify_download',{taskId:task.taskId}); }
        catch (cause) { denied = cause?.code === 'download_directory_denied'; }
        assert(denied);
      }
      button('choose-download-directory').click();
      await wait(() => button('choose-download-directory').disabled);
      await wait(() => !button('choose-download-directory').disabled);
      assert(!document.querySelector('.download-panel [role="alert"]'));
      const selected = await invoke('get_download_directory');
      if (mode.endsWith('-cancel')) {
        assert(selected === originalDirectory);
        assert((await invoke('get_download_tasks',{before:null})).items.length === 0);
        assert((await invoke('preview_read_stats')).networkAttempts === 0);
        await invoke('finish_smoke',{report:{passed:true,mode:'offline',posts:0,decoded:0,stage:mode+'-complete',alert:'',connection:'native-directory-synthetic-cancel'}});
        return;
      }
      assert(selected !== originalDirectory && selected.endsWith('/directory-selection-smoke'));
      selectedDirectory = selected;
      if (livePhase) {
        button('close-downloads').click(); await wait(() => !document.querySelector('.download-panel[open]'));
      } else {
        const task = (await invoke('get_download_tasks',{before:null})).items[0];
        button('verify-download').click();
        await wait(async () => !(await invoke('get_download_tasks',{before:null})).items[0].needsVerification);
        await wait(() => !button('default-download-directory').disabled);
        button('default-download-directory').click();
        await wait(async () => (await invoke('get_download_directory')) === originalDirectory);
        await invoke('verify_download',{taskId:task.taskId});
      }
    }
    if (livePhase) {
      button('settings').click();
      const rating = document.querySelector('[data-setting="rating"]');
      rating.value = 'safe'; rating.dispatchEvent(new Event('change', {bubbles:true}));
      await wait(async () => (await invoke('get_settings')).rating === 'safe');
      const live = document.querySelector('[data-setting="mode"]');
      live.value = 'live'; live.dispatchEvent(new Event('change', {bubbles:true}));
      document.querySelector('.settings-panel').close();
      const eligible = img => img.dataset.decoded === 'true' && img.naturalWidth > 0 && (!sample || img.closest('.post-card')?.dataset.sampleDownload === 'true') && (!jpeg || img.closest('.post-card')?.dataset.jpegDownload === 'true');
      await wait(() => [...document.querySelectorAll('.post-card img')].some(eligible));
      const image = [...document.querySelectorAll('.post-card img')].find(eligible);
      stage = 'downloads-live-open-viewer'; decoded = 1; image.closest('button.preview').click();
      const saveAction = jpeg ? 'save-jpeg' : sample ? 'save-sample' : 'save-preview';
      await wait(() => button(saveAction) && !button(saveAction).disabled);
      stage = mode + '-save'; button(saveAction).click();
      await wait(async () => (await invoke('get_download_tasks',{before:null})).items[0]?.state === 'completed');
      button('close-viewer').click(); await wait(() => !document.querySelector('.image-viewer[open]'));
      stage = mode + '-history'; button('downloads').click();
      await wait(() => document.querySelector('[data-download-state="completed"]'));
      await wait(() => button('verify-download') && !button('verify-download').disabled);
      const previousRevision = (await invoke('get_download_tasks',{before:null})).items[0].revision;
      stage = mode + '-verify'; button('verify-download').click();
      await wait(async () => (await invoke('get_download_tasks',{before:null})).items[0].revision > previousRevision);
      await wait(async () => !(await invoke('get_download_tasks',{before:null})).items[0].needsVerification && !document.querySelector('.download-panel [role="alert"]'));
      const task = (await invoke('get_download_tasks',{before:null})).items[0];
      assert(task.variant === kind);
      if (directoryMode) assert(task.destination.startsWith(selectedDirectory + '/') && task.destination.endsWith('-sample.jpg'));
      assert(task.committedBytes > 0 && task.sha256.length === 64 && task.width > 0 && task.height > 0);
      await invoke('clear_preview_cache');
      const verified = await invoke('verify_download',{taskId:task.taskId});
      assert(verified.state === 'completed');
    } else if (mode.endsWith('-damaged') || mode.endsWith('-missing')) {
      stage = mode + '-recovery'; button('downloads').click();
      await wait(async () => !(await invoke('get_download_recovery')).running);
      const status = await invoke('get_download_recovery');
      const task = (await invoke('get_download_tasks',{before:null})).items[0];
      assert(status.checked === 1 && status.verified === 0 && !status.incomplete);
      if (mode.endsWith('-damaged')) assert(status.failed === 1 && task.needsVerification && task.errorCode === 'download_integrity');
      else assert(status.missing === 1 && !task.needsVerification && task.errorCode === 'file_missing');
      await wait(() => button('open-download-file') && button('open-download-file').disabled && document.querySelector('[data-status="download-recovery"]'));
      assert((await invoke('preview_read_stats')).networkAttempts === 0);
    } else if (!directoryMode) {
      stage = mode + '-history'; button('downloads').click();
      await wait(async () => !(await invoke('get_download_recovery')).running);
      assert((await invoke('get_download_recovery')).verified === 1);
      await wait(() => document.querySelector('[data-download-state="completed"]'));
      await wait(() => button('verify-download') && !button('verify-download').disabled);
      const previousRevision = (await invoke('get_download_tasks',{before:null})).items[0].revision;
      stage = mode + '-verify'; button('verify-download').click();
      await wait(async () => (await invoke('get_download_tasks',{before:null})).items[0].revision > previousRevision);
      await wait(() => !button('verify-download').disabled);
      assert(!document.querySelector('.download-panel [role="alert"]'));
    }
    posts = (await invoke('get_download_tasks',{before:null})).items.length;
    const damaged = mode.endsWith('-damaged') || mode.endsWith('-missing');
    await wait(() => button('open-download-file') && button('open-download-file').disabled === damaged && button('open-download-directory') && !button('open-download-directory').disabled);
    // 只验证入口与任务状态；本批不启动系统查看器或文件管理器。
    assert(posts > 0 && document.visibilityState === 'visible');
    stage = mode + '-complete'; passed = true;
  } catch (error) { if (['downloads_assertion','downloads_timeout'].includes(error?.message)) stage += '-' + error.message; }
  await invoke('finish_smoke',{report:{passed,mode:'live',posts,decoded,stage,alert:'',connection:directoryMode?'native-directory-synthetic-response':jpeg?'jpeg-save-visible-dom':sample?'sample-save-visible-dom':'preview-save-visible-dom'}});
})();
