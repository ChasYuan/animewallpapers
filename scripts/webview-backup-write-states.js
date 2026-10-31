// ANIMEWALLPAPER_BACKUP_WRITE_STATES_V1：真实隔离备份提交，合成回执／读回失败。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async test => { const until = performance.now() + 12000; while (!await test()) { if (performance.now() > until) throw Error('backup-write-timeout'); await pause(40); } };
  const button = name => document.querySelector(`[data-action="${name}"]`);
  const count = name => document.querySelectorAll(`[data-${name}]`).length;
  const control = value => invoke('backup_write_smoke_control', { control: value });
  const settled = () => button('refresh-snapshots') && !button('refresh-snapshots').disabled;
  let stage = 'backup-write-ready', checks = 0, passed = false, diagnostic = '';
  const assert = value => { if (!value) throw Error('backup-write-assertion'); ++checks; };
  const focused = async selector => { await wait(() => document.activeElement === document.querySelector(selector)); assert(true); };
  const refresh = async () => { button('refresh-snapshots').click(); await pause(0); await wait(settled); };
  try {
    await wait(() => button('settings') && !button('settings').disabled);
    button('settings').click(); button('database-snapshots').click(); await wait(settled);
    stage = 'backup-write-seed'; button('create-snapshot').click();
    await wait(() => settled() && count('snapshot-id') === 1);
    await focused('[data-status="snapshot-result"]');
    stage = 'backup-write-lost-snapshot'; await control('loseSnapshotAndRead'); button('create-snapshot').click();
    await wait(() => settled() && document.querySelector('[data-status="snapshot-list-error"]'));
    await focused('[data-status="snapshot-operation-error"]');
    assert(count('snapshot-id') === 1 && !document.querySelector('[data-status="snapshot-list-empty"]'));
    assert(button('create-snapshot').disabled);
    button('create-snapshot').click(); await pause(100);
    assert((await control(null)).snapshotCreates === 2);
    assert(!button('verify-snapshot').disabled && !button('create-database-recovery-profile').disabled);
    stage = 'backup-write-readback-snapshots'; await control('pass'); await refresh();
    assert(count('snapshot-id') === 2 && !button('create-snapshot').disabled);
    assert(!document.querySelector('[data-status="snapshot-list-error"]'));
    stage = 'backup-operation-summary-focus';
    await invoke('resize_layout_smoke', {width:400,height:500});
    const panel=document.querySelector('.snapshot-panel');
    panel.scrollTop=panel.scrollHeight;
    button('verify-snapshot').focus();button('verify-snapshot').click();
    await wait(() => settled() && document.querySelector('[data-status="snapshot-summary"]'));
    await focused('[data-status="snapshot-summary"]');
    const bounds=panel.getBoundingClientRect(),summary=document.querySelector('[data-status="snapshot-summary"]').getBoundingClientRect();
    assert(summary.top>=bounds.top && summary.top<bounds.bottom && panel.scrollWidth<=panel.clientWidth+1);
    stage = 'backup-operation-user-focus';
    button('verify-snapshot').focus();button('verify-snapshot').click();button('close-snapshots').focus();
    await wait(() => settled() && document.querySelector('[data-status="snapshot-summary"]'));await pause(100);
    assert(document.activeElement===button('close-snapshots'));
    for(const [action,status] of [['rehearse-snapshot','snapshot-rehearsal'],['backup-snapshot-previews','snapshot-preview-backup'],['verify-snapshot-previews','snapshot-preview-backup'],['rehearse-snapshot-previews','snapshot-preview-restore']]) {
      stage='backup-operation-'+action;
      button(action).focus();button(action).click();
      await wait(() => settled() && document.querySelector(`[data-status="${status}"]`));
      await focused(`[data-status="${status}"]`);
    }
    stage = 'backup-write-lost-profile'; await control('loseProfileAndRead'); button('create-database-recovery-profile').click();
    await wait(() => settled() && document.querySelector('[data-status="snapshot-profiles-error"]'));
    await focused('[data-status="snapshot-operation-error"]');
    assert(count('recovery-profile') === 0 && count('snapshot-id') === 2);
    assert([...document.querySelectorAll('[data-action="create-recovery-profile"], [data-action="create-database-recovery-profile"]')].every(node => node.disabled));
    button('create-database-recovery-profile').click(); await pause(100);
    assert((await control(null)).profileCreates === 1);
    assert(!button('create-snapshot').disabled && !button('verify-snapshot').disabled);
    stage = 'backup-write-close-reopen'; button('close-snapshots').click();
    await wait(() => !document.querySelector('.snapshot-panel'));
    button('database-snapshots').click(); await wait(settled);
    assert(document.querySelector('[data-status="snapshot-profiles-error"]') && button('create-database-recovery-profile').disabled);
    stage = 'backup-write-readback-profiles'; await control('pass'); await refresh();
    assert(count('recovery-profile') === 1 && !button('create-database-recovery-profile').disabled);
    button('verify-recovery-profile').click(); await wait(() => settled() && document.querySelector('[data-recovery-verified="true"]'));
    await focused('[data-recovery-verified="true"]');
    assert(count('recovery-profile') === 1 && !document.querySelector('.snapshot-panel [role="alert"]'));
    // ANIMEWALLPAPER_RECOVERY_PROFILE_BASELINE_V1：旧基线／旧ID协议都不能打开副本。
    stage = 'backup-profile-baseline';
    const {path:ignoredProfilePath,...expectedProfile}=(await invoke('get_recovery_profiles')).items[0];
    for(const command of ['verify_recovery_profile','launch_recovery_profile']) {
      let missingRejected=false;
      try {await invoke(command,{id:expectedProfile.id});}catch{missingRejected=true;}
      assert(missingRejected);
      for(const changed of [{createdAt:expectedProfile.createdAt+1},{sourceId:'snapshot-1-1'},{sourceSha256:'c'.repeat(64)}]) {
        let code='';
        try {await invoke(command,{expected:{...expectedProfile,...changed}});}catch(cause){code=cause?.code;}
        assert(code==='recovery_profile_changed');
      }
    }
    const confirmedProfile=await invoke('verify_recovery_profile',{expected:expectedProfile});
    assert(confirmedProfile.id===expectedProfile.id&&confirmedProfile.databaseSha256===expectedProfile.databaseSha256);
    const stats = await control(null);
    assert(stats.snapshotCreates === 2 && stats.profileCreates === 1);
    // ANIMEWALLPAPER_SNAPSHOT_BASELINE_V1：七个快照消费者均拒绝旧基线；不生成新备份。
    stage='backup-snapshot-baseline';
    const selectedSnapshot=(await invoke('get_database_snapshots')).items[0];
    const expectedSnapshot={formatVersion:selectedSnapshot.formatVersion,id:selectedSnapshot.id,createdAt:selectedSnapshot.createdAt,
      schemaVersion:selectedSnapshot.schemaVersion,bytes:selectedSnapshot.bytes,sha256:selectedSnapshot.sha256};
    for(const command of ['verify_database_snapshot','rehearse_database_snapshot','create_snapshot_preview_backup','verify_snapshot_preview_backup',
      'rehearse_snapshot_preview_backup','create_recovery_profile','create_database_recovery_profile']) {
      let missingRejected=false;
      try {await invoke(command,{id:selectedSnapshot.id});}catch{missingRejected=true;}
      assert(missingRejected);
      let code='';
      try {await invoke(command,{expected:{...expectedSnapshot,createdAt:expectedSnapshot.createdAt+1}});}catch(cause){code=cause?.code;}
      assert(code==='snapshot_changed');
    }
    assert((await invoke('get_database_snapshots')).items.length===2 && (await invoke('get_recovery_profiles')).items.length===1);
    stage='backup-operation-close-late';
    button('verify-snapshot').click();button('close-snapshots').click();
    await wait(() => !document.querySelector('.snapshot-panel'));
    button('database-snapshots').click();await wait(settled);await pause(100);
    assert(!document.querySelector('[data-status="snapshot-result"]') && !document.querySelector('[data-status="snapshot-summary"]') && !document.querySelector('[data-status="snapshot-operation-error"]'));
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    diagnostic = JSON.stringify(stats); passed = true; stage = 'backup-write-states-complete';
  } catch (cause) { diagnostic = JSON.stringify({ message: String(cause?.message).slice(0, 120), snapshots: count('snapshot-id'), profiles: count('recovery-profile'), createDisabled: button('create-snapshot')?.disabled }); }
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: 'actual-isolated-backups-synthetic-receipt-read-failures' } });
})();
