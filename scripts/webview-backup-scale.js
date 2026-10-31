// ANIMEWALLPAPER_BACKUP_SCALE_UI_V1：仅本批生成JPEG的容量／恢复验证。
(async () => {
  const count = __BACKUP_SCALE_COUNT__, totalBytes = count * 16 * 1024 * 1024;
  const invoke = window.__TAURI_INTERNALS__.invoke, framesMs = [], operations = [];
  const button = name => document.querySelector(`[data-action="${name}"]`);
  const assert = value => { if (!value) throw new Error('backup-scale-assertion'); };
  const wait = async fn => {
    const until = performance.now() + 30000;
    while (!await fn()) { if (performance.now() > until) throw new Error('backup-scale-timeout'); await new Promise(r => setTimeout(r, 50)); }
  };
  let frame, passed = false, stage = 'backup-scale-ready';
  const tick = at => { if (framesMs.length < 8192) framesMs.push(at); frame = requestAnimationFrame(tick); };
  const measure = async (name, action, complete) => {
    const target = button(action); assert(target && !target.disabled);
    target.scrollIntoView({block:'center'});
    const startedMs = performance.now(); target.click();
    await new Promise(resolve => queueMicrotask(resolve));
    assert(button('refresh-snapshots').disabled);
    await wait(complete);
    operations.push({name,startedMs,finishedMs:performance.now()});
    assert(!document.querySelector('.snapshot-panel [role="alert"]'));
  };
  try {
    await wait(() => button('settings') && !button('settings').disabled);
    assert(document.visibilityState === 'visible');
    await wait(async () => {
      const page = await invoke('get_download_tasks', {before:null});
      return page.items.length === count && page.items.every(x => x.state === 'completed' && !x.needsVerification);
    });
    const before = JSON.stringify(await invoke('get_download_tasks', {before:null}));
    button('settings').click(); await wait(() => button('database-snapshots'));
    button('database-snapshots').click(); await wait(() => button('create-snapshot') && !button('create-snapshot').disabled);
    button('create-snapshot').click();
    await wait(() => document.querySelectorAll('[data-snapshot-id]').length === 1 && !button('backup-snapshot-previews').disabled);
    frame = requestAnimationFrame(tick);
    await new Promise(resolve => requestAnimationFrame(resolve));
    stage = 'backup-scale-create';
    await measure('backup','backup-snapshot-previews', () => document.querySelector('[data-snapshot-backup]') && !button('refresh-snapshots').disabled);
    const included = () => document.querySelector('[data-snapshot-backup] [data-count="included"]');
    assert(included()?.textContent === String(count));
    assert(document.querySelector('[data-snapshot-backup]').textContent.includes(`${totalBytes} B`));
    stage = 'backup-scale-verify';
    await measure('verify-backup','verify-snapshot-previews', () => !button('refresh-snapshots').disabled);
    stage = 'backup-scale-rehearse';
    await measure('restore','rehearse-snapshot-previews', () => document.querySelector('[data-snapshot-restored]') && !button('refresh-snapshots').disabled);
    assert(document.querySelector('[data-snapshot-restored] [data-count="restored"]')?.textContent === String(count));
    stage = 'backup-scale-profile';
    await measure('restore','create-recovery-profile', () => document.querySelector('[data-recovery-profile]') && !button('refresh-snapshots').disabled);
    const profiles = await invoke('get_recovery_profiles');
    assert(profiles.items.length === 1 && profiles.items[0].restoredCount === count && profiles.items[0].imageBytes === totalBytes
      && profiles.items[0].omittedCount === 0 && profiles.incompleteCount === 0 && profiles.unreadableCount === 0);
    stage = 'backup-scale-profile-verify';
    await measure('verify-backup','verify-recovery-profile', () => document.querySelector('[data-recovery-verified="true"]') && !button('refresh-snapshots').disabled);
    assert(JSON.stringify(await invoke('get_download_tasks', {before:null})) === before);
    await new Promise(resolve => requestAnimationFrame(resolve));
    assert(document.visibilityState === 'visible');
    stage = 'backup-scale-complete'; passed = true;
  } catch (error) {
    if (['backup-scale-assertion','backup-scale-timeout'].includes(error?.message)) stage += '-' + error.message;
  }
  cancelAnimationFrame(frame);
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:count,decoded:0,stage,alert:'',connection:'generated-jpeg-capacity',
    snapshots:{framesMs,operations,width:innerWidth,height:innerHeight,dpr:devicePixelRatio}}});
})();
