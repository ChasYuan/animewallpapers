// 测试构建限定：每30秒提交并释放一段轨迹，最长30分钟；不发送源站写操作。
(async () => {
  const durationSeconds = __STABILITY_SECONDS__, live = __STABILITY_LIVE__, workflow = __STABILITY_INTERACTIONS__;
  const liveGrid = __STABILITY_LIVE_GRID__;
  const coverageGoal = __STABILITY_COVERAGE_GOAL__;
  const cacheModel = __STABILITY_CACHE_MODEL__;
  const instrumentation = __STABILITY_INSTRUMENTATION__;
  const previewMode = __STABILITY_PREVIEW_MODE__;
  const resourceUriMode = __STABILITY_RESOURCE_URI_MODE__;
  const imageReadyMode = __STABILITY_IMAGE_READY_MODE__;
  const imageVisibility = __STABILITY_VISIBILITY_PROBE__;
  const domCohortEnabled = __STABILITY_DOM_COHORT__;
  const imageCohortEnabled = __STABILITY_IMAGE_COHORT__;
  const nativeFramesEnabled = __STABILITY_NATIVE_FRAMES__;
  const webCacheProbeEnabled = __STABILITY_WEB_CACHE_PROBE__;
  const webCacheIdleControl = __STABILITY_WEB_CACHE_IDLE_CONTROL__;
  const decodedPosts = new Set();
  let pageChanges = 0;
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const decoded = image => image.dataset.decoded === 'true' && image.complete && image.naturalWidth > 0;
  const report = {passed:false, stage:'ready', readyMs:0, phases:[], maxMounted:0, maxDecoded:0,
    viewportWidth:0, viewportHeight:0, devicePixelRatio:devicePixelRatio, timeOriginMs:performance.timeOrigin,
    instrumentation, previewMode, resourceUriMode, stableUriImagesVerified:false};
  const queueSnapshot = () => {
    const read = window.__ANIMEWALLPAPER_PREVIEW_QUEUE__;
    if (typeof read !== 'function') throw new Error('queue-diagnostics-unavailable');
    return read();
  };
  const queueIdle = () => {
    const state = queueSnapshot();
    return state.tasks === 0 && state.waiting === 0 && state.running === 0
      && state.ready === 0 && state.cancelledRunning === 0 && state.frameScheduled === false;
  };
  const sampleQueue = point => {
    if (report.queueSamples.length >= 64) throw new Error('queue-sample-limit');
    report.queueSamples.push({point,timestampMs:performance.now(),...queueSnapshot()});
  };
  let longTaskObserver;
  const longTaskSupported = typeof PerformanceObserver !== 'undefined'
    && PerformanceObserver.supportedEntryTypes?.includes('longtask') === true;
  const observeTasks = entries => {
    for (const entry of entries) {
      report.longTasks.count++;
      report.longTasks.maxDurationMs = Math.max(report.longTasks.maxDurationMs,entry.duration);
    }
  };
  let waitingStage = 'startup';
  let nativeTraceActive = false;
  const previewFailures = ['network','response','busy','resource_denied','display','unknown'];
  const rejectGridFailures = () => {
    if (document.querySelector('[role="alert"]')) throw new Error('ui-error');
    const failure = document.querySelector('.post-card .failure');
    if (failure) throw new Error(previewFailures.includes(failure.dataset.previewError)
      ? `preview-${failure.dataset.previewError}` : 'preview-failed');
  };
  const gridDecoded = () => {
    rejectGridFailures();
    const cards = document.querySelectorAll('.post-card');
    const images = [...document.querySelectorAll('.post-card img')];
    if (previewMode !== 'normal') return cards.length > 0 && images.length === 0
      && document.querySelectorAll('.post-card [data-preview-placeholder]').length === cards.length;
    const loaded = cards.length > 0 && images.length === cards.length && images.every(decoded);
    if (loaded && imageReadyMode !== 'default' && !images.every(image => image.dataset.readyMethod === imageReadyMode)) throw new Error('image-ready-method');
    if (loaded && resourceUriMode === 'stable-offline') {
      if (!images.every(image => new URL(image.src).pathname.startsWith('/diagnostic-stable-'))) throw new Error('resource-uri-mismatch');
      report.stableUriImagesVerified = true;
    }
    return loaded;
  };
  const rememberDecoded = () => {
    if (liveGrid) {
      const ids = new Set(report.liveGrid.postIds);
      const snapshot = window.__ANIMEWALLPAPER_DECODED_GRID__;
      if (typeof snapshot !== 'function') throw new Error('live-grid-state');
      const observed = snapshot();
      if (!Array.isArray(observed) || observed.length > 300 || observed.some(id => !Number.isSafeInteger(id) || !ids.has(id)))
        throw new Error('live-grid-state');
      for (const id of observed) decodedPosts.add(id);
      for (const card of document.querySelectorAll('.post-card')) {
        const id = Number(card.dataset.postId);
        if (!Number.isSafeInteger(id) || !ids.has(id)) throw new Error('live-grid-state');
        if (decoded(card.querySelector('img'))) decodedPosts.add(id);
      }
      report.liveGrid.decodedPostIds = [...decodedPosts].sort((a,b) => a-b);
      return;
    }
    if (!coverageGoal) return;
    const site = document.querySelector('[data-setting="site"]')?.value;
    if (!['yandere','konachan'].includes(site)) throw new Error('coverage-state');
    for (const card of document.querySelectorAll('.post-card')) {
      if (!/^\d{1,20}$/.test(card.dataset.postId) || !decoded(card.querySelector('img')))
        throw new Error('coverage-state');
      decodedPosts.add(`${site}:${card.dataset.postId}`);
    }
    if (decodedPosts.size > 2000) throw new Error('coverage-state');
    // 仅输出去重数量，不输出站点图片ID；图片内容本身未做哈希去重。
    report.coverage = {goal:coverageGoal,decodedPosts:decodedPosts.size,pageChanges};
  };
  const wait = async (condition, stage = waitingStage) => {
    waitingStage = stage;
    const deadline = performance.now() + 25000;
    while (!await condition()) {
      if (performance.now() > deadline) throw new Error('ready-timeout');
      await pause(50);
    }
  };
  try {
    await wait(() => document.querySelector('[data-action="settings"]')?.disabled === false, 'startup');
    await wait(() => typeof window.__ANIMEWALLPAPER_PREVIEW_QUEUE__ === 'function', 'queue-diagnostics');
    if (previewMode !== 'normal' && (live || liveGrid || workflow || coverageGoal)) throw new Error('preview-mode');
    await wait(() => typeof window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__ === 'function', 'preview-mode');
    if (await window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__(previewMode) !== previewMode) throw new Error('preview-mode');
    if (resourceUriMode !== 'unique' && (live || liveGrid || workflow || coverageGoal || previewMode !== 'normal' || webCacheProbeEnabled)) throw new Error('resource-uri-scope');
    if (typeof window.__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__ !== 'function'
      || window.__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__(resourceUriMode) !== resourceUriMode) throw new Error('resource-uri-unavailable');
    // 两种URI组都重新挂载起点预览，避免初始旧地址影响对照。
    if (previewMode === 'normal') {
      await window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__('placeholder');
      await wait(queueIdle, 'image-ready-setup');
      if (imageVisibility.enabled) {
        if (live || liveGrid || workflow || coverageGoal || resourceUriMode !== 'unique' || webCacheProbeEnabled || imageReadyMode !== 'default' || cacheModel !== 'default') throw new Error('image-visibility-scope');
        imageVisibility.configure();
      }
      const transport = await invoke('get_transport_probe');
      if (transport.origin !== null) {
        if (live || liveGrid || workflow || coverageGoal || resourceUriMode !== 'unique' || webCacheProbeEnabled || imageReadyMode !== 'default') throw new Error('transport-scope');
        window.__ANIMEWALLPAPER_SET_TRANSPORT_ORIGIN__(transport.origin);
        report.transportProbe = transport.report;
      }
      if (imageReadyMode !== 'default') {
        if (live || liveGrid || workflow || coverageGoal || resourceUriMode !== 'unique' || webCacheProbeEnabled) throw new Error('image-ready-scope');
        if (typeof window.__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__ !== 'function' || typeof window.__ANIMEWALLPAPER_IMAGE_READY_STATS__ !== 'function') throw new Error('image-ready-unavailable');
        const baseline = window.__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__(imageReadyMode);
        report.imageReady = {baseline,current:baseline};
      }
      await window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__('normal');
    }
    let configuration;
    try { configuration = await invoke('configure_performance_cache', {requested:cacheModel}); }
    catch { throw new Error('cache-configuration'); }
    if (!['web-browser','document-browser','document-viewer'].includes(configuration?.actual)
      || configuration.requested !== cacheModel
      || cacheModel !== 'default' && configuration.actual !== cacheModel) throw new Error('cache-configuration');
    report.cacheModel = configuration;
    await invoke('resize_layout_smoke', {width:2400,height:1600});
    await pause(300);
    let firstDecodedMs = 0;
    if (liveGrid) {
      waitingStage = 'live-grid-preparation';
      const prepare = window.__ANIMEWALLPAPER_PREPARE_LIVE_GRID__;
      if (typeof prepare !== 'function' || workflow || coverageGoal) throw new Error('live-grid-state');
      const started = performance.now();
      const receipt = await prepare();
      if (receipt.posts !== 300 || receipt.connection !== 'api' || receipt.pagesRead < 13 || receipt.pagesRead > 20
        || receipt.postIds.length !== 300 || new Set(receipt.postIds).size !== 300) throw new Error('live-grid-state');
      report.liveGrid = {...receipt,decodeObservation:"decode-ready-and-dom",preparationMs:performance.now()-started,decodedPostIds:[]};
      await pause(0);
      await wait(() => document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false'
        && gridDecoded() && queueIdle(), 'live-grid-preview');
      firstDecodedMs = performance.now() - started;
    } else if (live) {
      document.querySelector('[data-action="settings"]').click();
      const rating = document.querySelector('[data-setting="rating"]');
      rating.value = 'safe'; rating.dispatchEvent(new Event('change', {bubbles:true}));
      await wait(async () => (await invoke('get_settings')).rating === 'safe', 'safe-settings');
      const mode = document.querySelector('[data-setting="mode"]');
      const started = performance.now();
      mode.value = 'live'; mode.dispatchEvent(new Event('change', {bubbles:true}));
      document.querySelector('.settings-panel').close();
      await pause(0);
      await wait(() => {
        rejectGridFailures();
        return document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false'
          && [...document.querySelectorAll('.post-card img')].some(decoded);
      }, 'first-preview');
      firstDecodedMs = performance.now() - started;
    }
    await wait(() => document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false'
      && gridDecoded() && queueIdle(), 'initial-grid');
    if (previewMode !== 'normal') {
      // 启动时可能已申请预览；只比较卸载／读取结束后的累计计数，不将它们假称零。
      await wait(async () => {
        const stats = await invoke('preview_read_stats');
        if (stats.readSlotsInUse !== 0 || (previewMode === 'placeholder' ? stats.activeLeases !== 0 : stats.activeLeases < 1)) return false;
        report.previewDisabledBaseline = stats;
        return true;
      }, 'preview-mode-settled');
    }
    rememberDecoded();
    if (domCohortEnabled) {
      if (typeof window.__ANIMEWALLPAPER_DOM_COHORT__ !== 'function') throw new Error('dom-cohort-unavailable');
      window.__ANIMEWALLPAPER_DOM_COHORT__('begin');
    }
    if (imageCohortEnabled) {
      if (!domCohortEnabled || typeof window.__ANIMEWALLPAPER_IMAGE_COHORT__ !== 'function') throw new Error('image-cohort-unavailable');
      window.__ANIMEWALLPAPER_IMAGE_COHORT__('begin');
    }
    const viewport = document.querySelector('.grid-viewport');
    viewport.scrollIntoView({block:'end'}); await pause(100);
    let total = Number(viewport.dataset.total);
    if (liveGrid ? total !== 300 : live ? total < 1 || total > 24 : total !== 1000) throw new Error('list-size');
    report.readyMs = performance.now();
    report.viewportWidth = viewport.clientWidth; report.viewportHeight = viewport.clientHeight;
    if (live) report.live = {firstDecodedMs,total,downloadsCompleted:0,cacheSamples:[]};
    for (let index = 1; index <= durationSeconds / 30; index++) {
      report.stage = 'checkpoint';
      report.queueSamples = [];
      if (nativeFramesEnabled) {
        await invoke('measurement_native_frame_trace',{operation:'begin'});
        nativeTraceActive = true;
      }
      report.longTasks = {supported:longTaskSupported,count:longTaskSupported ? 0 : null,maxDurationMs:longTaskSupported ? 0 : null};
      if (longTaskSupported) {
        longTaskObserver = new PerformanceObserver(list => observeTasks(list.getEntries()));
        longTaskObserver.observe({type:'longtask'});
      }
      const phase = {name:`segment-${index}`,timestampsMs:[]}; report.phases = [phase];
      await new Promise((resolve,reject) => {
        let start, inspectedAt = -Infinity, sampledAt = -Infinity;
        const tick = timestamp => {
          if (document.visibilityState !== 'visible') {reject(new Error('hidden'));return;}
          start ??= timestamp; phase.timestampsMs.push(timestamp);
          const elapsed = timestamp - start;
          if (instrumentation === 'full' || timestamp - inspectedAt >= 1000 || elapsed >= 30000) {
            inspectedAt = timestamp;
            const rect = viewport.getBoundingClientRect();
            if (viewport.clientHeight < 100 || rect.top < -1 || rect.bottom > innerHeight + 1) {reject(new Error('hidden'));return;}
            const mounted = document.querySelectorAll('.post-card').length;
            report.maxMounted = Math.max(report.maxMounted,mounted);
            report.maxDecoded = Math.max(report.maxDecoded,[...document.querySelectorAll('.post-card img')].filter(decoded).length);
            const bound = (Math.ceil(viewport.clientHeight / Number(viewport.dataset.stride)) + 3) * Number(viewport.dataset.columns);
            if (!Number.isFinite(bound) || mounted < 1 || mounted > bound || Number(viewport.dataset.total) !== total
              || document.querySelector('[role="alert"]')) {reject(new Error('grid-state'));return;}
            try {rejectGridFailures();} catch (error) {reject(error);return;}
            if (liveGrid) {try {rememberDecoded();} catch (error) {reject(error);return;}}
          }
          if (timestamp - sampledAt >= 1000) {
            sampledAt = timestamp;
            try {sampleQueue('scroll');} catch (error) {reject(error);return;}
          }
          // 每段：下行10s、上行10s、顶部稳定10s；不按帧数推进。
          const progress = elapsed < 10000 ? elapsed / 10000 : elapsed < 20000 ? 1 - (elapsed - 10000) / 10000 : 0;
          viewport.scrollTop = (viewport.scrollHeight - viewport.clientHeight) * progress;
          if (elapsed >= 30000) resolve();
          else if (phase.timestampsMs.length >= 10000) reject(new Error('frame-limit'));
          else requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      });
      await wait(() => gridDecoded() && queueIdle(), 'segment-grid');
      rememberDecoded();
      if (workflow) {
        report.interactions = [];
        const timed = async (name, action, ready) => {
          sampleQueue('action-before');
          const observation = {name,startedMs:performance.now(),finishedMs:0,
            timestampsMs:[],visible:document.visibilityState === 'visible',completed:false};
          let frame, observationError;
          const tick = () => {
            if (document.visibilityState !== 'visible') {
              observation.visible = false; observationError = 'hidden'; return;
            }
            if (observation.timestampsMs.length >= 5000) {observationError = 'frame-limit';return;}
            // 记录回调实际执行时间；不在动作回调中扫描DOM或强制读取布局。
            observation.timestampsMs.push(performance.now());
            frame = requestAnimationFrame(tick);
          };
          frame = requestAnimationFrame(tick);
          try {
            action();
            // 等待Svelte提交本次事件，不能用查询切换前的旧DOM误判完成。
            await pause(0); await wait(async () => {
              if (observationError) throw new Error(observationError);
              return await ready();
            }, name);
            if (document.visibilityState !== 'visible') observation.visible = false;
            if (!observation.visible) throw new Error('hidden');
            observation.completed = true;
          } finally {
            cancelAnimationFrame(frame);
            observation.finishedMs = performance.now();
            report.interactions.push(observation);
            sampleQueue('action-after');
          }
        };
        const button = action => document.querySelector(`[data-action="${action}"]`);
        const first = document.querySelector('.post-card button.preview');
        if (!first) throw new Error('grid-state');
        first.focus({preventScroll:true});
        await timed('viewer-open',() => first.click(),() => button('toggle-favorite')?.disabled === false
          && [...document.querySelectorAll('.image-viewer img')].some(decoded));
        // 仅操作本测量器新建的本地数据库；不触发源站收藏／评分。
        if (button('toggle-favorite').getAttribute('aria-pressed') !== 'false') throw new Error('favorite-state');
        await timed('favorite-add',() => button('toggle-favorite').click(),() => button('toggle-favorite')?.disabled === false
          && button('toggle-favorite').getAttribute('aria-pressed') === 'true');
        await timed('favorite-remove',() => button('toggle-favorite').click(),() => button('toggle-favorite')?.disabled === false
          && button('toggle-favorite').getAttribute('aria-pressed') === 'false');
        await timed('viewer-close',() => button('close-viewer').click(),() => !document.querySelector('.image-viewer[open]')
          && document.activeElement === first);
        if (index === 1 || index % 10 === 0) {
          const sort = document.querySelector('[data-setting="sort"]');
          await timed('query-refresh',() => {
            sort.value = sort.value === 'latest' ? 'score' : 'latest';
            sort.dispatchEvent(new Event('change',{bubbles:true}));
          },() => viewport.getAttribute('aria-busy') === 'false'
            && gridDecoded());
          total = Number(viewport.dataset.total);
          if (liveGrid ? total !== 300 : live ? total < 1 || total > 24 : total !== 1000) throw new Error('list-size');
          if (live) report.live.total = total;
          rememberDecoded();
        }
        if (coverageGoal && (decodedPosts.size < coverageGoal || pageChanges < Math.ceil(coverageGoal / 24) - 1)) {
          if (button('next-page')?.disabled !== false) throw new Error('coverage-incomplete');
          await timed('page-next',() => button('next-page').click(),() => viewport.getAttribute('aria-busy') === 'false'
            && gridDecoded());
          total = Number(viewport.dataset.total);
          if (total < 1 || total > 24) throw new Error('list-size');
          report.live.total = total;
          pageChanges++;
          rememberDecoded();
        }
        viewport.scrollIntoView({block:'end'});
        if (document.querySelector('[role="alert"]')) throw new Error('grid-state');
      }
      await wait(queueIdle, 'segment-queue');
      sampleQueue('settled');
      report.resourceStats = await invoke('preview_read_stats');
      if (imageVisibility.enabled) {
        report.imageVisibility = imageVisibility.observe([...document.querySelectorAll('.post-card img')]);
        if (report.imageVisibility.mismatches !== 0) throw new Error('image-visibility-mismatch');
      }
      if (report.imageReady) report.imageReady.current = window.__ANIMEWALLPAPER_IMAGE_READY_STATS__();
      if (domCohortEnabled) report.domCohort = window.__ANIMEWALLPAPER_DOM_COHORT__('read');
      if (imageCohortEnabled) report.imageCohort = window.__ANIMEWALLPAPER_IMAGE_COHORT__('read');
      if (nativeFramesEnabled) {
        report.nativeFrameTrace = await invoke('measurement_native_frame_trace',{operation:'finish'});
        nativeTraceActive = false;
        if (!report.nativeFrameTrace || report.nativeFrameTrace.truncated) throw new Error('native-frame-trace-incomplete');
        report.nativeFrames = await invoke('read_native_frame_history');
      }
      if (live) report.live.cacheSamples = [report.resourceStats];
      if (longTaskObserver) {observeTasks(longTaskObserver.takeRecords());longTaskObserver.disconnect();longTaskObserver = null;}
      report.passed = true;
      if (report.transportProbe) {
        report.transportProbe = (await invoke('get_transport_probe')).report;
        if (!report.transportProbe || report.transportProbe.completed === 0 || report.transportProbe.active !== 0) throw new Error('transport-accounting');
      }
      await invoke('checkpoint_performance',{index,report});
      // IPC已完成才释放本段，下一段最多仍保留10000个时间戳。
      report.phases = []; report.passed = false;
      report.interactions = undefined;
      report.queueSamples = undefined;
      report.nativeFrameTrace = undefined;
    }
    if (coverageGoal && (decodedPosts.size < coverageGoal || pageChanges < Math.ceil(coverageGoal / 24) - 1))
      throw new Error('coverage-incomplete');
    if (liveGrid && decodedPosts.size !== 300) throw new Error('live-grid-incomplete');
    if (webCacheProbeEnabled) {
      if (live || liveGrid || workflow || previewMode !== 'normal' || document.visibilityState !== 'visible') throw new Error('cache-probe-scope');
      const callStartedMs = performance.now();
      const receipt = webCacheIdleControl ? null : await invoke('clear_measurement_web_cache');
      const callReturnedMs = performance.now();
      if (!webCacheIdleControl && (receipt?.clearCompletionConfirmed !== true || receipt?.clearMethod !== 'website-data-manager-memory-disk')) throw new Error('cache-probe-unavailable');
      await pause(60000);
      if (document.visibilityState !== 'visible' || !gridDecoded() || !queueIdle()) throw new Error('cache-probe-state');
      report.webCacheProbe = {callAccepted:!webCacheIdleControl,idleControl:webCacheIdleControl,
        clearCompletionConfirmed:!webCacheIdleControl,callStartedMs,callReturnedMs,observationEndedMs:performance.now()};
      if (receipt) report.webCacheProbe.clearMethod = receipt.clearMethod;
      if (domCohortEnabled) report.webCacheProbe.domCohortAfter = window.__ANIMEWALLPAPER_DOM_COHORT__('read');
      report.resourceStats = await invoke('preview_read_stats');
    }
    report.stage = 'complete'; report.passed = viewport.scrollTop === 0;
  } catch (error) {
    report.passed = false;
    report.stage = waitingStage === 'live-grid-preparation'
      && ['network','contract','unexpected_response','access_restricted','endpoint_unavailable','response_too_large',
        'fixture_unavailable','cancelled','busy'].includes(error?.code)
      ? `live-grid-preparation-${error.code}`
      : ['ready-timeout','ui-error','preview-failed',...previewFailures.map(kind => `preview-${kind}`)].includes(error?.message)
      ? `${waitingStage}-${error.message}`
      : ['list-size','hidden','grid-state','frame-limit','favorite-state','coverage-state','coverage-incomplete','cache-configuration',
        'queue-diagnostics-unavailable','queue-sample-limit','live-grid-state','live-grid-incomplete',
        'image-visibility-scope','image-visibility-mode','image-visibility-observation','image-visibility-mismatch'].includes(error?.message)
        ? error.message : 'stability-failed';
  }
  longTaskObserver?.disconnect();
  if (nativeTraceActive) {
    try {await invoke('measurement_native_frame_trace',{operation:'finish'});} catch { /* 原失败状态保留。 */ }
  }
  if (report.imageReady) report.imageReady.current = window.__ANIMEWALLPAPER_IMAGE_READY_STATS__();
  await invoke('finish_performance',{report});
})();
