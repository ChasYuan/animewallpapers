// ANIMEWALLPAPER_EXPORT_DIRECTORY_STATE_V1：隔离目录真实切换，提交后合成丢失回执，不操作选择器。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const path = () => document.querySelector('[data-setting="favorite-export-directory"]')?.value;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const control = value => invoke('export_directory_smoke_control', {control:value});
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('export-state-timeout'); await pause(30); }
  };
  let passed = false, checks = 0, stage = 'export-directory-lost-receipt', diagnostic = '';
  const assert = (value, label) => { if (!value) throw new Error(label); ++checks; };
  const focused=async selector=>{await wait(()=>document.activeElement===document.querySelector(selector));assert(true,'export-missing-focus');};
  const open = async () => { action('local-favorites').click(); await wait(() => action('export-favorites') && !action('export-favorites').disabled); };
  const close = async () => { action('close-favorites').click(); await wait(() => !action('close-favorites')); };
  try {
    await wait(() => action('local-favorites') && !action('local-favorites').disabled);
    const original = await invoke('get_favorite_export_directory');
    await control('seed'); await open();
    assert(path().endsWith('/export-directory-fixture'), 'initial-external-path');
    const before = (await control('status')).writes;
    await control('failWriteReceipt'); action('default-favorite-export-directory').click();
    await wait(() => document.querySelector('.favorite-export [role="alert"]') && !action('choose-favorite-export-directory').disabled);
    await focused('[data-status="favorite-export-directory-error"]');
    const current = await invoke('get_favorite_export_directory');
    assert(!current.external && path() === current.directory, 'lost-receipt-kept-old-export-path');
    assert((await control('status')).writes === before + 1, 'write-automatically-retried');
    action('export-favorites').click();
    await wait(() => document.querySelector('[data-status="favorite-export-result"]') && !action('export-favorites').disabled);
    await focused('[data-status="favorite-export-result"]');
    assert(document.querySelector('[data-setting="favorite-export-path"]').value.startsWith(original.directory + '/local-favorites-v1-'), 'export-uses-wrong-directory');
    stage = 'export-file-lost-receipt'; const submitted = (await control('status')).exports;
    await control('failExportReceipt'); action('export-favorites').click();
    await wait(() => document.querySelector('.favorite-export [role="alert"]') && !action('export-favorites').disabled);
    await focused('[data-status="favorite-export-directory-error"]');
    assert(!document.querySelector('[data-status="favorite-export-result"]') && !document.querySelector('[data-setting="favorite-export-path"]'), 'failed-export-kept-old-success');
    assert((await control('status')).exports === submitted + 1, 'export-automatically-retried');
    await close();
    stage = 'export-directory-initial-read-failure'; await control('failRead'); action('local-favorites').click();
    await wait(() => document.querySelector('.favorite-export [role="alert"]'));
    assert(action('reload-favorite-export-directory') && !action('reload-favorite-export-directory').disabled, 'missing-read-retry');
    assert(action('export-favorites').disabled, 'unknown-path-allows-export');
    action('reload-favorite-export-directory').click(); await wait(() => !action('export-favorites').disabled);
    await focused('[data-setting="favorite-export-directory"]');
    assert(path() === original.directory, 'read-retry-not-restored'); await close();
    stage = 'export-directory-lost-readback'; await control('seed'); await open();
    await control('failWriteReceipt'); await control('failRead'); action('default-favorite-export-directory').click();
    await wait(() => document.querySelector('[data-status="favorite-export-directory-error"]') && action('reload-favorite-export-directory') && !action('reload-favorite-export-directory').disabled);
    assert(action('export-favorites').disabled && path() !== original.directory && !path().endsWith('/export-directory-fixture'), 'unknown-readback-kept-path');
    action('reload-favorite-export-directory').click(); await wait(() => !action('export-favorites').disabled);
    assert(path() === original.directory && !(await invoke('get_favorite_export_directory')).external, 'unknown-retry-not-restored'); await close();
    stage = 'export-directory-old-reply'; await control('seed'); await control('holdRead'); action('local-favorites').click();
    await wait(async () => (await control('status')).started && action('default-favorite-export-directory') && !action('default-favorite-export-directory').disabled);
    action('default-favorite-export-directory').click(); await wait(() => !action('export-favorites').disabled && path() === original.directory);
    await control('releaseRead'); await wait(async () => (await control('status')).finished); await pause(100);
    assert(path() === original.directory && !document.querySelector('.favorite-export [role="alert"]'), 'late-read-replaced-path'); await close();
    stage = 'export-directory-close-late'; await control('seed'); await control('holdRead'); action('local-favorites').click();
    await wait(async () => (await control('status')).started); await close();
    await invoke('use_default_favorite_export_directory'); await open();
    await control('releaseRead'); await wait(async () => (await control('status')).finished); await pause(100);
    assert(path() === original.directory, 'closed-read-replaced-path');
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible', 'network-or-hidden');
    passed = true; stage = 'export-directory-state-complete';
  } catch (error) { diagnostic = JSON.stringify({message:String(error?.message).slice(0,160),path:path()}); }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'real-export-directory-synthetic-receipt-faults'}});
})();
