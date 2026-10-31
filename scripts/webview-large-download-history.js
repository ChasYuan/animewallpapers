// ANIMEWALLPAPER_LARGE_DOWNLOAD_HISTORY_V1：仅本次生成的两张16MiB JPEG，不访问源站。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const button = name => document.querySelector(`[data-action="${name}"]`);
  const wait = async condition => {
    const until = performance.now() + 15000;
    while (!await condition()) {
      if (performance.now() > until) throw new Error('large_history_timeout');
      await new Promise(resolve => setTimeout(resolve, 50));
    }
  };
  const assert = value => { if (!value) throw new Error('large_history_assertion'); };
  const rows = async () => (await invoke('get_download_tasks', {before:null})).items;
  let passed = false, stage = 'large-history-ready';
  try {
    await wait(() => button('downloads') && !button('downloads').disabled);
    await wait(async () => !(await invoke('get_download_recovery')).running);
    const before = await rows();
    assert(before.length === 2 && before.every(task => task.variant === 'original' && task.format === 'jpeg'
      && task.expectedBytes === 16*1024*1024 && task.state === 'completed' && !task.needsVerification));
    button('downloads').click();
    const review = async () => {
      await wait(() => button('review-download-history') && !button('review-download-history').disabled);
      button('review-download-history').click();
      await wait(() => document.querySelectorAll('[data-history-review-id]').length === 2);
      assert(!document.querySelector('.download-panel [role="alert"]'));
      assert(button('choose-download-directory').disabled);
      assert([...document.querySelectorAll('[data-action="verify-download"]')].every(node => node.disabled));
      const ids = [...document.querySelectorAll('[data-history-review-id]')].map(node => Number(node.dataset.historyReviewId));
      assert(ids.every(id => before.some(task => task.taskId === id)));
    };
    stage = 'large-history-cancel';
    await review(); button('cancel-clear-download-history').click();
    await wait(() => !document.querySelector('[data-status="download-history-review"]'));
    assert((await rows()).length === 2);
    stage = 'large-history-clear';
    await review(); button('confirm-clear-download-history').click();
    await wait(async () => (await rows()).length === 0 && !document.querySelector('[data-status="download-history-review"]'));
    assert(!document.querySelector('.download-panel [role="alert"]'));
    assert(document.querySelector('[data-status="download-opened"]')?.textContent.includes('条数：2'));
    assert((await invoke('get_download_activity')).length === 0);
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'large-history-complete';
  } catch (_) { passed = false; }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:2,decoded:0,stage,alert:'',connection:'generated-large-jpeg-history-ui'}});
})();
