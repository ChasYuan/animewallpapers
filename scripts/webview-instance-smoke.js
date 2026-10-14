// 只供独立数据目录的进程生命周期验证；不退出，等待采样器控制本次进程。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const until = performance.now() + 25000;
  while (performance.now() < until) {
    const viewport = document.querySelector('.grid-viewport');
    if (document.visibilityState === 'visible' && viewport?.clientHeight >= 100
      && viewport.getAttribute('aria-busy') === 'false'
      && [...document.querySelectorAll('.post-card img')].some(image => image.dataset.decoded === 'true')
      && !(await invoke('get_download_recovery')).running) {
      await invoke('smoke_stage', {stage:'instance-ready'});
      return;
    }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  await invoke('smoke_stage', {stage:'instance-failed'});
})();
