// 仅 smoke-test Release 注入。rAF 是回调节奏，不能当作合成器实际呈现帧。
(async () => {
  const report = {
    passed: false, stage: 'ready', readyMs: 0, phases: [],
    maxMounted: 0, maxDecoded: 0, viewportWidth: 0, viewportHeight: 0,
    devicePixelRatio: window.devicePixelRatio,
  };
  const decoded = (image) => image.dataset.decoded === 'true' && image.complete && image.naturalWidth > 0;
  const waitFor = async (condition) => {
    const deadline = performance.now() + 25000;
    while (!condition()) {
      if (performance.now() > deadline) throw new Error('ready-timeout');
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  };
  try {
    await waitFor(() => document.querySelector('.grid-viewport')?.dataset.total === '1000'
      && document.querySelectorAll('.post-card img').length >= 3
      && [...document.querySelectorAll('.post-card img')].every(decoded));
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
    report.readyMs = performance.now();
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
    report.stage = 'idle';
    await measure('idle', 2000);
    report.stage = 'scroll-down';
    await measure('scroll-down', 6000, (progress) => progress);
    report.stage = 'scroll-up';
    await measure('scroll-up', 6000, (progress) => 1 - progress);
    report.stage = 'settle';
    await measure('settle', 2000);
    await waitFor(() => [...document.querySelectorAll('.post-card img')].every(decoded));
    report.passed = bounded && viewport.scrollTop === 0 && viewport.dataset.total === '1000'
      && !document.querySelector('[role="alert"]');
    report.stage = 'complete';
  } catch (error) {
    if (['viewport-not-visible', 'filters-state', 'filters-layout', 'ready-timeout', 'settings-timeout', 'download-timeout', 'download-start-timeout', 'image-unavailable', 'hidden', 'frame-limit'].includes(error?.message)) report.stage += '-' + error.message;
  }
  await window.__TAURI_INTERNALS__.invoke('finish_performance', { report });
})();
