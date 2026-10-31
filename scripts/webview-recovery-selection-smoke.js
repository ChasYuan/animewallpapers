(async () => {
  const mode = __SELECTION_MODE__, invoke = window.__TAURI_INTERNALS__.invoke;
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const assert = (value, label) => { if (!value) throw new Error(label); };
  const wait = async fn => {
    const end = Date.now() + 30000;
    while (Date.now() < end) {
      if (await fn()) return;
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    throw new Error('timeout');
  };
  const openPanel = async () => {
    if (button('startup-recovery')) button('startup-recovery').click();
    else { button('settings').click(); await wait(() => button('database-snapshots')); button('database-snapshots').click(); }
    await wait(() => button('refresh-snapshots') && !button('refresh-snapshots').disabled && button('refresh-recovery-selection') && !button('refresh-recovery-selection').disabled);
    await invoke('resize_layout_smoke', { width: 400, height: 500 });
    await wait(() => window.innerWidth <= 410);
    const panel = document.querySelector('.snapshot-panel');
    assert(panel.scrollWidth <= panel.clientWidth + 1, 'panel-horizontal-overflow');
  };
  const choose = async (id, cancelOnce = false, discard = false, empty = false, fault = null) => {
    const before = await invoke('get_recovery_selection');
    const target = () => discard ? button('review-pending-selection') : id === null ? button('review-original-selection') : document.querySelector(`[data-selection-profile="${id}"]`);
    await wait(() => target() && !target().disabled);
    target().click();
    await wait(() => button('confirm-recovery-selection') && !button('confirm-recovery-selection').disabled);
    const expectedKind = discard ? 'pending' : !before.blocked && before.currentProfileId === id ? 'current' : empty ? 'empty' : 'existing';
    assert(document.querySelector('[data-status="selection-review"]').dataset.reviewKind === expectedKind, 'review-intent');
    if (expectedKind === 'existing') {
      const counts = [...document.querySelectorAll('[data-status="selection-summary"] [data-selection-count]')];
      assert(counts.length === 7 && counts.every(element => Number.isSafeInteger(Number(element.textContent)) && Number(element.textContent) >= 0), 'current-summary');
      assert(Number(document.querySelector('[data-selection-count="downloadRecords"]').textContent) === 1, 'download-summary');
      if (mode === 'recovery-selection-repair') {
        const profile = (await invoke('get_recovery_profiles')).items.find(profile => profile.id === id);
        assert(Number(document.querySelector('[data-selection-count="searchHistory"]').textContent) > profile.summary.searchHistory, 'creation-summary-reused');
      }
    } else assert(!document.querySelector('[data-status="selection-summary"]'), 'unexpected-summary');
    if (expectedKind === 'empty') assert(document.querySelector('[data-status="selection-empty"]') && button('confirm-recovery-selection').textContent.includes('新建空数据库'), 'empty-not-explicit');
    button('confirm-recovery-selection').scrollIntoView({ block: 'nearest' });
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const panel = document.querySelector('.snapshot-panel'), control = button('confirm-recovery-selection').getBoundingClientRect(), bounds = panel.getBoundingClientRect();
    assert(panel.scrollWidth <= panel.clientWidth + 1 && control.left >= bounds.left && control.right <= bounds.right && control.top >= bounds.top && control.bottom <= bounds.bottom, 'confirmation-unreachable');
    if (cancelOnce) {
      button('cancel-recovery-selection').click();
      await wait(() => !document.querySelector('[data-status="selection-review"]') && !button('refresh-recovery-selection').disabled);
      target().click();
      await wait(() => button('confirm-recovery-selection') && !button('confirm-recovery-selection').disabled);
    }
    button('confirm-recovery-selection').click();
    await wait(() => document.querySelector(fault ? '[data-status="selection-error"]' : '[data-status="selection-result"]') && !button('refresh-recovery-selection').disabled);
    if (fault) {
      const error = document.querySelector('[data-status="selection-error"]').textContent;
      const result = document.querySelector('[data-status="selection-result"]');
      if (fault === 'saved-readback') {
        assert(error.includes('确认已收到成功回执') && error.includes('刷新失败'), 'saved-readback-confused');
        assert(result && result.textContent.includes('已保存'), 'saved-receipt-lost');
      } else {
        assert(error.includes('提交结果未知') && !error.includes('已有选择保留'), 'lost-receipt-not-unknown');
        assert(!result || !result.textContent.includes('已保存'), 'unknown-false-success');
      }
      if (fault === 'lost-receipt') {
        assert(result && result.textContent.includes('重新读取'), 'automatic-readback-missing');
        assert(document.querySelector('[data-status="selection-next"]').textContent.includes(id), 'readback-not-visible');
      } else {
        assert(document.querySelector('[data-status="selection-next"]').textContent.includes('无法读取'), 'stale-next-choice');
        assert([...document.querySelectorAll('[data-action="review-recovery-selection"], [data-action="review-original-selection"]')].every(control => control.disabled), 'readback-failure-allows-submit');
      }
      assert(!document.querySelector('[data-status="selection-review"]'), 'unknown-review-retained');
      button('refresh-recovery-selection').click();
      await wait(() => !button('refresh-recovery-selection').disabled && !document.querySelector('[data-status="selection-error"]'));
      assert(document.querySelector('[data-status="selection-next"]').textContent.includes(id), 'manual-readback-lost-choice');
    } else assert(!document.querySelector('[data-status="selection-error"]'), 'selection-error');
    const status = await invoke('get_recovery_selection');
    if (discard) assert(!status.pending, 'pending-not-cleared');
    else assert(status.nextKnown && status.nextProfileId === id, 'next-choice');
  };
  let stage = mode, passed = false;
  try {
    const blocked = ['recovery-selection-reject', 'recovery-selection-repair'].includes(mode);
    if (mode === 'recovery-selection-empty-start') {
      await wait(() => button('settings') && button('latest') && !button('latest').disabled);
      assert((await invoke('get_settings')).rating === 'all', 'empty-defaults');
      assert((await invoke('get_download_tasks', { before: null })).items.length === 0, 'empty-downloads');
      assert((await invoke('get_recovery_profiles')).items.length === 1, 'empty-registry');
      assert((await invoke('get_database_snapshots')).items.length === 1, 'empty-kept-snapshot');
    } else if (blocked) {
      await wait(() => button('startup-recovery'));
      assert(!button('latest'), 'business-ui-opened');
      let refused = false;
      try { await invoke('get_settings'); } catch { refused = true; }
      assert(refused, 'business-storage-opened');
      const status = await invoke('get_recovery_selection');
      assert(status.blocked && status.selectionError, 'missing-blocked-status');
      await openPanel();
      assert(document.visibilityState === 'visible', 'hidden');
      assert((await invoke('get_database_snapshots')).items.length === 1, 'blocked-snapshots');
      assert((await invoke('get_recovery_profiles')).items.length === 1, 'blocked-profiles');
      if (mode === 'recovery-selection-repair') {
        await choose((await invoke('get_recovery_profiles')).items[0].id, true);
        assert((await invoke('get_recovery_selection')).blocked, 'early-repair-open');
      }
    } else {
      await wait(() => button('settings') && button('latest') && !button('latest').disabled);
      assert(document.visibilityState === 'visible', 'hidden');
      const expectedRating = ['recovery-selection-reopen', 'recovery-selection-repaired-open', 'recovery-selection-empty'].includes(mode) ? 'explicit' : 'safe';
      assert((await invoke('get_settings')).rating === expectedRating, 'rating');
      await wait(async () => {
        const rows = (await invoke('get_download_tasks', { before: null })).items;
        return rows.length === 1 && rows[0].state === 'completed' && !rows[0].needsVerification;
      });
      const profiles = await invoke('get_recovery_profiles');
      if (['recovery-selection-create', 'recovery-selection-lost-receipt', 'recovery-selection-lost-readback', 'recovery-selection-saved-readback'].includes(mode)) {
        assert(profiles.items.length === 0, 'initial-profiles');
        await openPanel();
        const snapshots = await invoke('get_database_snapshots');
        assert(snapshots.items.length === 1, 'source-snapshot');
        document.querySelector(`[data-snapshot-id="${snapshots.items[0].id}"] [data-action="create-recovery-profile"]`).click();
        await wait(() => document.querySelector('[data-recovery-profile]') && !button('refresh-snapshots').disabled);
        const copy = (await invoke('get_recovery_profiles')).items;
        assert(copy.length === 1 && copy[0].restoredCount === 1, 'copy');
        await wait(() => document.querySelector(`[data-selection-profile="${copy[0].id}"]`) && !document.querySelector(`[data-selection-profile="${copy[0].id}"]`).disabled);
        document.querySelector(`[data-selection-profile="${copy[0].id}"]`).click();
        button('close-snapshots').click();
        await wait(() => !document.querySelector('.snapshot-panel'));
        await new Promise(resolve => setTimeout(resolve, 150));
        assert((await invoke('get_recovery_selection')).nextProfileId === null, 'closed-review-committed');
        await openPanel();
        assert(!document.querySelector('[data-status="selection-review"]'), 'closed-review-returned');
        await choose(copy[0].id, true, false, false, mode === 'recovery-selection-create' ? null : mode.slice('recovery-selection-'.length));
        assert((await invoke('get_recovery_selection')).currentProfileId === null, 'early-switch');
        if (mode === 'recovery-selection-create') {
          await choose(null);
          await choose(copy[0].id);
        }
      } else {
        assert(profiles.items.length === 1, 'fixed-registry');
        if (mode === 'recovery-selection-open') {
          assert((await invoke('get_database_snapshots')).items.length === 0, 'snapshot-root');
          button('downloads').click();
          await wait(() => document.querySelector('[data-download-state="completed"]'));
          button('close-downloads').click();
          button('settings').click();
          await wait(() => document.querySelector('[data-setting="rating"]'));
          const rating = document.querySelector('[data-setting="rating"]');
          rating.value = 'explicit';
          rating.dispatchEvent(new Event('change', { bubbles: true }));
          await wait(async () => (await invoke('get_settings')).rating === 'explicit');
          document.querySelector('.settings-panel').close();
          await wait(() => !button('latest').disabled);
          await invoke('save_search', { generation: Date.now() * 1000, spec: { site: 'yandere', rating: 'explicit', page: 1, limit: 24, tags: ['recovery_selection_current_summary_probe'] } });
          await invoke('create_database_snapshot');
          assert(await invoke('export_local_favorites'), 'active-export');
        } else if (['recovery-selection-reopen', 'recovery-selection-repaired-open'].includes(mode)) {
          assert((await invoke('get_database_snapshots')).items.length === 1, 'snapshot-persisted');
          await openPanel();
          await choose(null);
          if (mode === 'recovery-selection-reopen') {
            await choose(profiles.items[0].id);
            await choose(null);
          }
          assert((await invoke('get_settings')).rating === 'explicit', 'early-return');
        } else if (mode === 'recovery-selection-empty') {
          await openPanel();
          await choose(null, true, false, true);
        } else if (mode === 'recovery-selection-pending') {
          assert((await invoke('get_recovery_selection')).pending, 'missing-pending');
          await openPanel();
          await choose(null, true, true);
        } else assert((await invoke('get_database_snapshots')).items.length === 1, 'original-snapshots');
      }
    }
    passed = true;
    stage = mode + '-complete';
  } catch (error) {
    stage += '-' + String(error?.code || error?.message || 'failure').slice(0, 48);
  }
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: 0, decoded: 0, stage, alert: '', connection: 'explicit-selection-review-and-controlled-startup' } });
})();
