// 仅 smoke-test Release 注入。rAF 是回调节奏，不能当作合成器实际呈现帧。
(async () => {
  const report = {
    passed: false, stage: 'ready', readyMs: 0, phases: [],
    maxMounted: 0, maxDecoded: 0, viewportWidth: 0, viewportHeight: 0,
    devicePixelRatio: window.devicePixelRatio,
  };
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const downloadVariant = '__DOWNLOAD_VARIANT__';
  const button = action => document.querySelector(`[data-action="${action}"]`);
  report.live = {firstDecodedMs: 0, total: 0, downloadsCompleted: 0, cacheSamples: []};
  report.live.downloadProbe = {variant:downloadVariant,postIds:[],gridPostIds:[],acceptedTasks:0,completedTasks:0,samples:[]};
  const seenGrid=new Set();
  const seenJpeg=new Set();
  const seenOriginal=new Map();
  const originalFileSelection='__ORIGINAL_FILE_SELECTION__';
  const originalFormat='__ORIGINAL_FORMAT__';
  let activityTimer=null, activityInFlight=false, activityFailed=false;
  const decoded = (image) => image.dataset.decoded === 'true' && image.complete && image.naturalWidth > 0;
  const waitFor = async (condition) => {
    const deadline = performance.now() + 25000;
    while (!condition()) {
      if (performance.now() > deadline) throw new Error('ready-timeout');
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  };
  try {
    await waitFor(() => button('settings') && !button('settings').disabled);
    report.stage = 'filters';
    const filters = document.querySelector('[data-action="advanced-filters"]');
    if (!filters || filters.open) throw new Error('filters-state');
    filters.querySelector('summary').click();
    await waitFor(() => filters.open && filters.clientHeight > 0);
    const aspect = filters.querySelector('[data-setting="aspect-max"]');
    aspect.scrollIntoView({block:'nearest'});
    await new Promise(resolve => setTimeout(resolve, 100));
    if (aspect.getBoundingClientRect().height <= 0 || document.querySelector('.grid-viewport').clientHeight < 100) throw new Error('filters-layout');
    filters.querySelector('summary').click();
    await waitFor(() => !filters.open);
    report.stage = 'settings';
    button('settings').click();
    const rating = document.querySelector('[data-setting="rating"]');
    rating.value = 'safe'; rating.dispatchEvent(new Event('change', {bubbles:true}));
    // 使用实际界面持久化，先等待状态落盘，再启动匿名 Live 列表。
    const deadline = performance.now() + 25000;
    while ((await invoke('get_settings')).rating !== 'safe') {
      if (performance.now() > deadline) throw new Error('settings-timeout');
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    const live = document.querySelector('[data-setting="mode"]');
    const started = performance.now();
    live.value = 'live'; live.dispatchEvent(new Event('change', {bubbles:true}));
    document.querySelector('.settings-panel').close();
    await new Promise(resolve => setTimeout(resolve, 100));
    report.stage = 'first-preview';
    await waitFor(() => [...document.querySelectorAll('.post-card img')].some(decoded));
    report.live.firstDecodedMs = performance.now() - started;
    report.stage = 'preview-settle';
    await waitFor(() => document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false'
      && document.querySelectorAll('.post-card img').length > 0
      && [...document.querySelectorAll('.post-card img')].every(decoded));
    report.live.total = Number(document.querySelector('.grid-viewport').dataset.total);
    report.live.cacheSamples.push(await invoke('preview_read_stats'));
    const viewport = document.querySelector('.grid-viewport');
    viewport.scrollIntoView({block:'end'});
    await new Promise(resolve => setTimeout(resolve, 100));
    report.viewportWidth = viewport.clientWidth;
    report.viewportHeight = viewport.clientHeight;
    report.stage = 'viewport';
    const rect = viewport.getBoundingClientRect();
    report.stage = `viewport-${Math.round(rect.top)}-${Math.round(rect.bottom)}-${innerHeight}`;
    // DOMRect保留小数、innerHeight为整数；最多容许1 CSS像素的舍入差。
    if (viewport.clientHeight < 100 || rect.top < -1 || rect.bottom > innerHeight + 1) throw new Error('viewport-not-visible');
    report.readyMs = performance.now() - started;
    report.viewportWidth = viewport.clientWidth;
    report.viewportHeight = viewport.clientHeight;
    let bounded = true;
    const measure = (name, duration, scroll) => new Promise((resolve, reject) => {
      const phase = { name, timestampsMs: [] };
      report.phases.push(phase);
      let start;
      const tick = (timestamp) => {
        if (document.visibilityState !== 'visible' || viewport.clientHeight < 100) { reject(new Error('hidden')); return; }
        start ??= timestamp;
        phase.timestampsMs.push(timestamp);
        const mounted = document.querySelectorAll('.post-card').length;
        for(const card of document.querySelectorAll('.post-card')) {
          seenGrid.add(Number(card.dataset.postId));
          if(card.dataset.jpegDownload==='true') seenJpeg.add(Number(card.dataset.postId));
          if(card.dataset.originalDownload==='true') {
            const bytes=Number(card.dataset.originalBytes);
            const format=card.dataset.originalFormat==='png'?'png':['jpg','jpeg'].includes(card.dataset.originalFormat)?'jpeg':null;
            if(!format) throw new Error('image-unavailable');
            if(!Number.isSafeInteger(bytes) || bytes<=0 || bytes>(format==='jpeg'?16:8)*1024*1024) throw new Error('image-unavailable');
            if(originalFormat==='all' || originalFormat===format) seenOriginal.set(Number(card.dataset.postId),bytes);
          }
        }
        report.maxMounted = Math.max(report.maxMounted, mounted);
        report.maxDecoded = Math.max(report.maxDecoded, [...document.querySelectorAll('.post-card img')].filter(decoded).length);
        bounded &&= mounted <= (Math.ceil(viewport.clientHeight / Number(viewport.dataset.stride)) + 3) * Number(viewport.dataset.columns);
        // 固定时长、覆盖整条列表，按时间而非帧数推进；上／下行经过相同位置。
        const progress = Math.min(1, (timestamp - start) / duration);
        if (scroll) viewport.scrollTop = (viewport.scrollHeight - viewport.clientHeight) * scroll(progress);
        if (progress < 1 && phase.timestampsMs.length < 10000) requestAnimationFrame(tick);
        else if (progress < 1) reject(new Error('frame-limit'));
        else resolve();
      };
      requestAnimationFrame(tick);
    });
    report.stage = 'cold-down';
    await measure('cold-down', 6000, progress => progress);
    report.live.cacheSamples.push(await invoke('preview_read_stats'));
    report.stage = 'cold-up';
    await measure('cold-up', 6000, progress => 1 - progress);
    await waitFor(() => [...document.querySelectorAll('.post-card img')].every(decoded));
    report.live.cacheSamples.push(await invoke('preview_read_stats'));
    report.stage = 'warm-down';
    await measure('warm-down', 6000, progress => progress);
    report.live.cacheSamples.push(await invoke('preview_read_stats'));
    // 同一启动方式／观察器对照preview和Sample；不把两次成功当作持续重叠。
    report.stage = 'downloads-up';
    const candidates=downloadVariant==='original' ? [...seenOriginal].sort((a,b)=>(originalFileSelection==='smallest'?a[1]-b[1]:b[1]-a[1]) || a[0]-b[0]).slice(0,2).map(item=>item[0]) : downloadVariant==='jpeg' ? [...seenJpeg].sort((a,b)=>a-b).slice(0,2) : [...document.querySelectorAll('.post-card[data-sample-download="true"]')].slice(0,2).map(card=>Number(card.dataset.postId));
    if(candidates.length!==2) throw new Error('image-unavailable');
    report.live.downloadProbe.postIds=candidates;
    report.live.downloadProbe.gridPostIds=[...seenGrid].sort((a,b)=>a-b);
    const probeStarted=performance.now();
    const sampleActivity=async()=>{
      if(activityInFlight) return;
      activityInFlight=true;
      try {
        const active=await invoke('get_download_activity');
        if(report.live.downloadProbe.samples.length>=512) throw new Error('activity-limit');
        report.live.downloadProbe.samples.push({elapsedMs:performance.now()-probeStarted,activeTasks:active.length,
          readingTasks:active.filter(task=>task.phase==='reading').length,
          writingTasks:active.filter(task=>task.phase==='writing').length,
          committingTasks:active.filter(task=>task.phase==='committing').length,
          receivedBytes:active.reduce((n,task)=>n+task.receivedBytes,0),
          writtenBytes:active.reduce((n,task)=>n+task.writtenBytes,0)});
      } catch { activityFailed=true; }
      finally {activityInFlight=false;}
    };
    await sampleActivity();
    activityTimer=setInterval(()=>{void sampleActivity();},100);
    const scroll = measure('downloads-up', 6000, progress => 1 - progress);
    const accepted=await invoke('start_download_burst_smoke',{postIds:candidates,variant:downloadVariant});
    if(accepted.length!==2 || new Set(accepted).size!==2) throw new Error('download-start-timeout');
    report.live.downloadProbe.acceptedTasks=accepted.length;
    await sampleActivity();
    await scroll;
    const finishDeadline = performance.now() + 25000;
    while (true) {
      const tasks = (await invoke('get_download_tasks', {before:null})).items;
      report.live.downloadsCompleted = tasks.filter(task => task.state === 'completed' && !task.needsVerification).length;
      report.live.downloadProbe.completedTasks=report.live.downloadsCompleted;
      if (report.live.downloadsCompleted === 2) break;
      if (performance.now() > finishDeadline) throw new Error('download-timeout');
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    clearInterval(activityTimer); activityTimer=null;
    await waitFor(()=>!activityInFlight); await sampleActivity();
    if(activityFailed || report.live.downloadProbe.samples.at(-1)?.activeTasks!==0) throw new Error('download-observation');
    await waitFor(() => [...document.querySelectorAll('.post-card img')].every(decoded));
    report.live.cacheSamples.push(await invoke('preview_read_stats'));
    report.passed = bounded && viewport.scrollTop === 0 && Number(viewport.dataset.total) === report.live.total && report.live.total > 0 && report.live.downloadsCompleted === 2
      && !document.querySelector('[role="alert"]');
    report.stage = 'complete';
  } catch (error) {
    if (['viewport-not-visible', 'filters-state', 'filters-layout', 'ready-timeout', 'settings-timeout', 'download-timeout', 'download-start-timeout', 'download-observation', 'image-unavailable', 'hidden', 'frame-limit'].includes(error?.message)) report.stage += '-' + error.message;
  }
  if(activityTimer!==null) clearInterval(activityTimer);
  await waitFor(()=>!activityInFlight).catch(()=>{});
  await window.__TAURI_INTERNALS__.invoke('finish_performance', { report });
})();
