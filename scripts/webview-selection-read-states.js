// ANIMEWALLPAPER_SELECTION_READ_STATES_V1：真实恢复状态／一次性读取故障，不提交选择。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const status = name => document.querySelector(`[data-status="selection-${name}"]`);
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 10000;
    while (!await condition()) { if (performance.now() > until) throw new Error('selection-read-timeout'); await pause(30); }
  };
  let passed = false, checks = 0, stage = 'selection-read-initial-failure', diagnostic = '';
  const assert = (value, label) => { if (!value) throw new Error(label); ++checks; };
  const refresh = async () => {
    action('refresh-recovery-selection').click(); await pause(30);
    await wait(() => !action('refresh-recovery-selection').disabled);
  };
  const open = async () => {
    action('settings').click(); action('database-snapshots').click();
    await wait(() => action('refresh-snapshots') && !action('refresh-snapshots').disabled);
  };
  try {
    await wait(() => action('latest') && !action('latest').disabled);
    const original = await invoke('get_recovery_selection');
    assert(original.supported && original.nextKnown && original.nextProfileId === null, 'initial-real-status');
    await invoke('fail_selection_read_smoke'); await open(); await wait(() => status('error'));
    assert(action('refresh-recovery-selection') && !action('refresh-recovery-selection').disabled, 'initial-failure-no-retry');
    assert(!action('review-original-selection') && !status('current') && !status('next'), 'initial-failure-unconfirmed-state');
    await refresh(); assert(!status('error') && status('current') && status('next'), 'initial-retry-not-restored');
    stage = 'selection-read-refresh-failure';
    await invoke('fail_selection_read_smoke'); await refresh();
    assert(status('error') && status('next').textContent.includes('无法读取'), 'refresh-failure-kept-old-choice');
    assert(action('review-original-selection').disabled, 'refresh-failure-allows-review');
    await refresh(); assert(!status('error') && status('next').textContent.includes('原数据目录'), 'refresh-retry-not-restored');
    stage = 'selection-read-close-reopen';
    action('close-snapshots').click(); await wait(() => !action('close-snapshots'));
    await open(); await wait(() => action('refresh-recovery-selection') && !action('refresh-recovery-selection').disabled);
    assert(!status('error') && status('next').textContent.includes('原数据目录'), 'reopen-state');
    assert(JSON.stringify(await invoke('get_recovery_selection')) === JSON.stringify(original), 'selection-mutated');
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible', 'network-or-hidden');
    passed = true; stage = 'selection-read-states-complete';
  } catch (error) { diagnostic = JSON.stringify({message:String(error?.message).slice(0,160)}); }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'real-recovery-status-synthetic-read-failure-no-selection-write'}});
})();
