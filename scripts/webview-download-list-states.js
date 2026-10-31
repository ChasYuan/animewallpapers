// ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1：合成读取故障／状态行，不创建下载或访问图片文件。
// ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1：窗口内有界游标轨迹，失败／空页仍可返回，轮询不添加历史。
// ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1：文件名与折叠完整位置，长目录、主题、轮询焦点。
// ANIMEWALLPAPER_DOWNLOAD_ITEM_CAPTURE_V1：仅截取本独立smoke窗口，固定浅深两图。
// ANIMEWALLPAPER_DOWNLOAD_LANDING_POLL_V1：推迟明确翻页的布局帧，跨过一次轮询，验证落点不被后台读取消。
// ANIMEWALLPAPER_DOWNLOAD_PATH_WHITESPACE_V1：完整路径的空格／换行／制表符不合并，不规范化双斜杠。
// ANIMEWALLPAPER_DOWNLOAD_INTEGER_V1：本地64位任务／修订通过真实IPC分页，不接受舍入数字。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke, pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('download-states-timeout'); await pause(40); }
  };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const status = name => document.querySelector(`[data-status="download-list-${name}"]`);
  const control = value => invoke('download_list_smoke_control', { control: value });
  const refresh = async () => { await wait(() => button('refresh-downloads') && !button('refresh-downloads').disabled); button('refresh-downloads').click(); };
  const row = () => document.querySelector('[data-download-id="1"]');
  let passed = false, checks = 0, stage = 'download-states-ready', diagnostic = '';
  const assert = condition => { if (!condition) throw new Error('download-states-assertion'); ++checks; };
  try {
    await wait(() => document.querySelector('.post-card') && !button('downloads').disabled);
    stage = 'download-states-initial-loading'; button('downloads').click();
    await wait(() => status('loading'));
    assert(!status('empty') && !status('error'));
    stage = 'download-states-initial-failure';
    await wait(() => status('error') && !button('refresh-downloads').disabled);
    assert(!status('empty') && !row() && !status('loading'));
    assert(button('review-download-history').disabled);
    stage = 'download-states-retry-empty';
    await control('pass'); await refresh();
    await wait(() => status('empty') && !status('error'));
    assert(!status('loading') && !row());
    stage = 'download-states-record';
    await control('records'); await refresh();
    await wait(() => row() && !button('refresh-downloads').disabled);
    assert(!status('empty') && !status('error'));
    assert(!button('verify-download').disabled && !button('review-download-history').disabled);
    stage = 'download-states-poll-focus';
    const verify = button('verify-download'); verify.focus();
    await pause(1300);
    assert(document.activeElement === verify && !verify.disabled);
    stage = 'download-states-background-failure';
    await control('failure');
    await wait(() => status('error') && !button('refresh-downloads').disabled);
    assert(row() && status('error').textContent.includes('上次成功读取') && !status('empty'));
    assert(button('verify-download').disabled && button('open-download-file').disabled && button('review-download-history').disabled);
    stage = 'download-states-failed-next-page';
    button('download-next-page').click();
    await wait(() => status('error') && !button('refresh-downloads').disabled && !row());
    assert(!status('empty') && !status('error').textContent.includes('上次成功读取') && button('download-next-page').disabled);
    await wait(() => document.activeElement === status('error')); assert(true);
    assert(!button('download-previous-page').disabled);
    stage='download-states-previous-from-error';await control('records');button('download-previous-page').focus();button('download-previous-page').click();
    await wait(()=>row()&&!status('error')&&!button('refresh-downloads').disabled);
    assert(button('download-previous-page').disabled&&button('download-first-page').disabled);
    stage='download-states-previous-from-empty';button('download-next-page').click();await wait(()=>status('empty')&&!button('refresh-downloads').disabled);
    assert(!button('download-previous-page').disabled);
    button('download-previous-page').click();await wait(()=>row()&&!button('refresh-downloads').disabled);assert(button('download-previous-page').disabled);
    button('download-next-page').click();await wait(()=>status('empty')&&!button('refresh-downloads').disabled);
    stage = 'download-states-return-first';
    await control('pass'); button('download-first-page').click();
    await wait(() => status('empty') && !status('error') && !button('refresh-downloads').disabled);
    assert(!row() && button('download-first-page').disabled);
    await wait(() => document.activeElement === status('empty')); assert(true);
    stage = 'download-states-operation-error';
    await control('records'); await refresh();
    await wait(() => row() && !button('refresh-downloads').disabled);
    button('verify-download').click();
    await wait(() => document.querySelector('.download-panel [role="alert"]:not([data-status="download-list-error"])') && !button('refresh-downloads').disabled);
    await wait(() => document.activeElement === document.querySelector('[data-status="download-operation-error"]')); assert(true);
    await control('pass');
    await wait(() => status('empty') && !row());
    assert(document.querySelector('.download-panel [role="alert"]:not([data-status="download-list-error"])') && !status('error'));
    await refresh();
    await wait(() => !document.querySelector('.download-panel [role="alert"]') && !button('refresh-downloads').disabled);
    assert(status('empty'));
    stage = 'download-states-operation-user-focus';
    await control('records'); await refresh();
    await wait(() => row() && !button('verify-download').disabled);
    button('verify-download').focus(); button('verify-download').click();
    button('close-downloads').focus();
    await wait(() => document.querySelector('[data-status="download-operation-error"]') && !button('refresh-downloads').disabled);
    await pause(100); assert(document.activeElement === button('close-downloads'));
    stage = 'download-states-stale-poll-after-action';
    await control('records'); await refresh();
    await wait(() => row() && !button('refresh-downloads').disabled);
    const beforeSlow = await control('stats');
    await control('slowRecords'); await refresh();
    await wait(async () => (await control('stats')).started > beforeSlow.started);
    assert(!button('verify-download').disabled);
    await control('pass'); button('verify-download').click();
    await wait(() => status('empty') && !button('refresh-downloads').disabled);
    assert((await control('stats')).finished === beforeSlow.finished);
    await wait(async () => (await control('stats')).finished > beforeSlow.finished);
    await pause(50); assert(!row() && status('empty'));
    stage = 'download-states-page-position';
    await invoke('resize_layout_smoke', {width:400,height:500}); await pause(100);
    await control('pages'); await refresh();
    const rows = () => [...document.querySelectorAll('[data-download-id]')];
    await wait(() => rows().length === 24 && !button('refresh-downloads').disabled);
    const panel = document.querySelector('.download-panel');
    const firstFocused = () => document.activeElement === rows()[0]?.querySelector('[data-action="verify-download"]');
    const firstVisible = () => { const control = rows()[0]?.querySelector('[data-action="verify-download"]').getBoundingClientRect(), bounds = panel.getBoundingClientRect(); return control && control.top >= bounds.top && control.bottom <= bounds.bottom; };
    const captureTheme=document.documentElement.dataset.theme;
    for(const theme of ['light','dark']){
      document.documentElement.dataset.theme=theme;rows()[0].scrollIntoView({block:'start'});await pause(60);
      const rect=panel.getBoundingClientRect();
      if(theme==='light')await invoke('capture_render_validation',{capture:'downloadnarrowlight',geometry:{x:rect.x,y:rect.y,width:rect.width,height:rect.height,viewportWidth:innerWidth,viewportHeight:innerHeight,clipX:rect.x,clipY:rect.y,clipWidth:rect.width,clipHeight:rect.height,dpr:devicePixelRatio}});
    }
    document.documentElement.dataset.theme=captureTheme;
    panel.scrollTop = panel.scrollHeight;
    button('download-next-page').focus(); button('download-next-page').click();
    await wait(() => rows().length === 4 && firstFocused() && firstVisible()); assert(true);
    const olderIds=rows().map(row=>row.dataset.downloadId).join(',');
    stage='download-states-previous-page-poll-race';
    const originalFrame=window.requestAnimationFrame;
    try {
      window.requestAnimationFrame=callback=>originalFrame.call(window,time=>setTimeout(()=>callback(time),1200));
      button('download-previous-page').focus();button('download-previous-page').click();await pause(1500);
    } finally { window.requestAnimationFrame=originalFrame; }
    await wait(()=>rows().length===24&&firstFocused()&&firstVisible());assert(button('download-previous-page').disabled&&button('download-first-page').disabled);
    button('download-next-page').click();await wait(()=>rows().length===4&&firstFocused());assert(rows().map(row=>row.dataset.downloadId).join(',')===olderIds);
    panel.scrollTop = panel.scrollHeight;
    button('download-first-page').focus(); button('download-first-page').click();
    await wait(() => rows().length === 24 && firstFocused()); await pause(100);
    assert(button('download-previous-page').disabled);
    stage = 'download-states-collapsed-location'; assert(firstVisible());
    const first=rows()[0],location=first.querySelector('[data-download-location]');
    assert(!location.open&&first.querySelector('[data-download-filename]').textContent==='图片.jpg');
    assert(location.querySelector('.directory').textContent.includes('很长的本地目录/')&&new TextEncoder().encode(location.querySelector('.directory').textContent).byteLength>1000);
    const expectedPath='/合成长路径/含  空格\n和换行\t目录/'+'很长的本地目录/'.repeat(80)+'/图片.jpg';
    assert(location.querySelector('.directory').textContent===expectedPath);
    assert(getComputedStyle(location.querySelector('.directory')).whiteSpace==='pre-wrap'&&getComputedStyle(first.querySelector('[data-download-filename]')).whiteSpace==='pre-wrap');
    const focused = document.activeElement, position = panel.scrollTop;
    await pause(1300);
    assert(document.activeElement === focused && Math.abs(panel.scrollTop - position) <= 1);
    const summary=location.querySelector('summary');summary.focus();summary.click();await pause(50);
    assert(location.open&&document.activeElement===summary);
    const theme=document.documentElement.dataset.theme;
    for(const value of ['light','dark']){
      document.documentElement.dataset.theme=value;await pause(40);assert(panel.scrollWidth<=panel.clientWidth+1&&document.documentElement.scrollWidth<=innerWidth+1);
      if(value==='dark'){
        const rect=panel.getBoundingClientRect();await invoke('capture_render_validation',{capture:'downloadnarrowdark',geometry:{x:rect.x,y:rect.y,width:rect.width,height:rect.height,viewportWidth:innerWidth,viewportHeight:innerHeight,clipX:rect.x,clipY:rect.y,clipWidth:rect.width,clipHeight:rect.height,dpr:devicePixelRatio}});
      }
    }
    document.documentElement.dataset.theme=theme;
    await pause(1300);assert(location.open&&document.activeElement===summary);
    summary.click();assert(!location.open&&document.activeElement===summary);
    await control('pass'); await refresh(); await wait(() => status('empty'));
    for (const fault of ['unsafeIds','duplicateIds','invalidCursor','unorderedRecords']) {
      stage='download-states-invalid-'+fault;
      await control('records');await refresh();await wait(()=>row()&&!status('error'));
      await control(fault);await refresh();
      await wait(()=>status('error')?.textContent.includes('下载记录回执无效')&&!button('refresh-downloads').disabled);
      assert(row()&&document.querySelectorAll('[data-download-id]').length===1);
      assert(button('verify-download').disabled&&button('open-download-file').disabled&&button('review-download-history').disabled);
      assert(!status('empty'));
    }
    stage='download-states-large-integers';
    await control('largeIntegers');
    await refresh();
    const large=id=>id===28?'9223372036854775807':String(9007199254741000n+BigInt(id));
    const largeRows=()=>document.querySelectorAll('[data-download-id]');
    await wait(()=>largeRows().length===24&&largeRows()[0].dataset.downloadId===large(28)&&!button('refresh-downloads').disabled);
    assert(largeRows()[23].dataset.downloadId===large(5)&&!status('error'));
    assert(!button('verify-download').disabled);
    button('download-next-page').click();
    await wait(()=>largeRows().length===4&&largeRows()[0].dataset.downloadId===large(4)&&!button('refresh-downloads').disabled);
    assert(largeRows()[3].dataset.downloadId===large(1)&&!status('error'));
    button('download-previous-page').click();
    await wait(()=>largeRows().length===24&&largeRows()[0].dataset.downloadId===large(28)&&!button('refresh-downloads').disabled);
    let decoded=false;
    try { await invoke('verify_download',{taskId:large(28)}); }
    catch(error) { decoded=error?.code==='cancelled'; }
    assert(decoded); // 合成记录没有真实存储行，必须到达存储拒绝，而非IPC解析失败。
    await control('records');await refresh();await wait(()=>row()&&!button('refresh-downloads').disabled);
    stage='download-states-ipc-identities';
    const resources=(await invoke('preview_read_stats')).registeredResources;
    for (const taskId of [0,-1,9007199254740992]) {
      for (const command of ['verify_download','cancel_download','open_download_file','retry_download']) {
        let rejected=false;
        try { await invoke(command,{taskId,token:'lookup-invalid-boundary'}); } catch (error) { rejected=error?.code==='invalid_input'||taskId>Number.MAX_SAFE_INTEGER&&typeof error==='string'&&error.startsWith('invalid args ')&&error.includes(command); }
        assert(rejected);
      }
      for (const command of ['get_download_tasks','review_download_history']) {
        let rejected=false;
        try { await invoke(command,{before:taskId}); } catch (error) { rejected=error?.code==='invalid_input'||taskId>Number.MAX_SAFE_INTEGER&&typeof error==='string'&&error.startsWith('invalid args ')&&error.includes(command); }
        assert(rejected);
      }
    }
    assert((await invoke('preview_read_stats')).registeredResources===resources);
    stage = 'download-states-close-late-error';
    await control('slowFailure'); await refresh();
    button('close-downloads').click();
    await wait(() => !document.querySelector('.download-panel'));
    await control('pass'); button('downloads').click();
    await wait(() => status('empty'));
    await pause(500);
    assert(!status('error') && !document.querySelector('.download-panel [role="alert"]'));
    assert((await invoke('get_download_tasks', { before: null })).items.length === 0);
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'download-list-states-complete';
  } catch (error) {
    if (['download-states-timeout', 'download-states-assertion'].includes(error?.message)) stage += '-' + error.message;
    diagnostic = JSON.stringify({ name: error?.name, message: String(error?.message).slice(0, 160),
      loading: !!status('loading'), empty: !!status('empty'), row: !!row(), error: status('error')?.textContent,
      refreshDisabled: button('refresh-downloads')?.disabled,rows:document.querySelectorAll('[data-download-id]').length,activeTask:document.activeElement?.closest('[data-download-id]')?.dataset.downloadId,activeAction:document.activeElement?.dataset.action,control:document.querySelector('[data-download-id] [data-action="verify-download"]')?.getBoundingClientRect(),panel:document.querySelector('.download-panel')?.getBoundingClientRect(),scroll:document.querySelector('.download-panel')?.scrollTop });
  }
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: 'synthetic-read-faults-real-empty-storage-no-downloads' } });
})();
