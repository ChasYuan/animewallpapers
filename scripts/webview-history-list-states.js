// ANIMEWALLPAPER_HISTORY_LIST_STATES_V1 ANIMEWALLPAPER_HISTORY_CLEAR_NOTICE_V1 ANIMEWALLPAPER_HISTORY_CLEAR_UNKNOWN_V1 ANIMEWALLPAPER_LOCAL_PAGE_FOCUS_V1：隔离SQLite／读取及提交回执故障，零网络。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const control = value => invoke('history_list_smoke_control', {control:value});
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('history-list-timeout'); await pause(30); }
  };
  let passed = false, checks = 0, stage = 'history-list-ready', diagnostic = '';
  const assert = value => { if (!value) throw new Error('history-list-assertion'); ++checks; };
  try {
    await wait(() => action('search-history') && !action('search-history').disabled);
    // 首次列表会在异步保存成功查询后写历史，先等提交回执，避免污染固定夹具。
    await wait(async () => (await invoke('get_settings')).lastSearch !== null);
    await control('seed');
    for (const kind of ['search', 'view']) {
      const search = kind === 'search';
      const names = search
        ? {open:'search-history',close:'close-history',refresh:'refresh-history',next:'next-history',previous:'previous-history',review:'review-clear-history',confirm:'confirm-clear-history',cancel:'cancel-clear-history'}
        : {open:'view-history',close:'close-view-history',refresh:'refresh-view-history',next:'next-view-history',previous:'previous-view-history',review:'review-clear-view-history',confirm:'confirm-clear-view-history',cancel:'cancel-clear-view-history'};
      const rows = () => [...document.querySelectorAll(search ? '[data-history-id]' : '[data-view-history-id]')];
      const ids = () => rows().map(row => search ? row.dataset.historyId : row.dataset.viewHistoryId).join(',');
      const status = suffix => document.querySelector(`[data-status="${kind}-history-${suffix}"]`);
      const idle = async () => { await pause(0); await wait(() => action(names.refresh) && !action(names.refresh).disabled); };
      const refresh = async () => { action(names.refresh).click(); await idle(); };
      stage = `${kind}-history-initial-failure`;
      await control('slowFailure'); action(names.open).click(); await wait(() => status('loading'));
      assert(rows().length === 0 && !status('empty')); await idle();
      assert(status('error') && !status('empty') && !status('stale') && action(names.review).disabled);
      await control('pass'); await refresh(); assert(rows().length === 20 && !action(names.next).disabled);
      let first = ids();
      const commit=async(controlName,moveFocus=false)=>{
        action(names.review).click();await wait(()=>action(names.confirm));await control(controlName);
        action(names.confirm).focus();action(names.confirm).click();if(moveFocus)action(names.close).focus();await idle();
      };
      stage = `${kind}-history-same-page-failure`;
      await control('slowFailure'); action(names.refresh).click(); await wait(() => status('loading'));
      assert(ids() === first && !status('empty')); await idle();
      assert(ids() === first && status('error') && status('stale') && action(names.review).disabled && !status('empty'));
      await control('pass'); await refresh(); assert(ids() === first && !status('error') && !status('stale'));
      stage = `${kind}-history-next-page-failure`;
      await control('failure'); action(names.next).click(); await idle();
      assert(!rows().length && status('error') && !status('stale') && !status('empty'));
      await control('pass'); await refresh(); assert(rows().length === 5 && !action(names.previous).disabled && action(names.next).disabled);
      const second = ids(); await control('failure'); await refresh();
      assert(ids() === second && status('stale'));
      await control('pass'); await refresh(); assert(ids() === second && !status('error'));
      stage = `${kind}-history-page-position`;
      await invoke('resize_layout_smoke', {width:500,height:500}); await pause(100);
      const panel = rows()[0].closest('dialog');
      panel.scrollTop = panel.scrollHeight;
      action(names.previous).focus(); action(names.previous).click(); await idle();
      assert(ids() === first);
      await pause(100);
      const firstBounds = rows()[0].getBoundingClientRect(), panelBounds = panel.getBoundingClientRect();
      assert(firstBounds.top >= panelBounds.top && firstBounds.top < panelBounds.bottom - 40);
      assert(document.activeElement === rows()[0].querySelector(`[data-action="${search ? 'apply-history' : 'reopen-history-post'}"]`));
      panel.scrollTop = panel.scrollHeight;
      action(names.next).focus(); action(names.next).click(); await idle();
      await wait(() => document.activeElement === rows()[0]?.querySelector(`[data-action="${search ? 'apply-history' : 'reopen-history-post'}"]`));
      assert(ids() === second);
      const nextBounds = rows()[0].getBoundingClientRect();
      assert(nextBounds.top >= panel.getBoundingClientRect().top && nextBounds.top < panel.getBoundingClientRect().bottom - 40);
      await control('slowFailure'); action(names.previous).focus(); action(names.previous).click();
      await wait(() => status('loading')); action(names.close).focus(); await idle(); await pause(100);
      assert(status('error') && document.activeElement === action(names.close));
      await control('pass'); await refresh(); assert(ids() === first);
      if (!search) {
        stage = 'view-history-site-failure'; await control('failure');
        const site = document.querySelector('[data-setting="view-history-site"]');
        site.value = 'konachan'; site.dispatchEvent(new Event('change', {bubbles:true})); await idle();
        assert(!rows().length && status('error') && !status('stale') && !status('empty'));
        await control('pass'); await refresh(); assert(status('empty') && action(names.review).disabled);
        site.value = 'yandere'; site.dispatchEvent(new Event('change', {bubbles:true})); await idle(); assert(ids() === first);
      }
      stage = `${kind}-history-close-late`; await control('slowFailure'); action(names.refresh).click(); await wait(() => status('loading'));
      action(names.close).click(); await wait(() => !action(names.close));
      await control('pass'); action(names.open).click(); await idle(); await pause(500);
      assert(ids() === first && !status('error') && !status('stale'));
      // ANIMEWALLPAPER_HISTORY_CLEAR_FOCUS_V1：确认撤销、成功与未知回执各自定位，主动移焦优先。
      stage=`${kind}-history-cancel-review-focus`;action(names.review).click();await wait(()=>action(names.confirm));
      action(names.cancel).focus();action(names.cancel).click();await wait(()=>!action(names.confirm));await wait(()=>document.activeElement===action(names.review));
      assert(ids()===first);
      stage=`${kind}-history-clear-success-focus`;await commit('pass');
      assert(status('empty')&&status('cleared')&&!status('clear-error'));await wait(()=>document.activeElement===status('cleared'));
      await control('seed');await refresh();first=ids();assert(rows().length===20);
      stage = `${kind}-history-clear-rejected`;
      await commit('rejectClear');
      assert(ids() === first && status('clear-error') && !action(names.confirm) && !status('cleared'));
      await wait(()=>document.activeElement===status('clear-error'));
      assert(!status('error') && !status('clear-unknown') && !action(names.review).disabled);
      stage = `${kind}-history-clear-lost-receipt`;
      await commit('loseClearReceipt');
      assert(!rows().length && status('empty') && status('clear-error') && !status('cleared') && !action(names.confirm));
      assert(!status('clear-unknown') && action(names.review).disabled);
      await wait(()=>document.activeElement===status('clear-error'));
      await control('seed'); await refresh(); assert(rows().length === 20 && !status('clear-error'));
      stage = `${kind}-history-clear-lost-readback`;
      await commit('loseClearAndRead');
      assert(!rows().length && status('error') && status('clear-error') && status('clear-unknown') && !status('empty') && !status('cleared'));
      assert(action(names.review).disabled && !action(names.confirm));
      await wait(()=>document.activeElement===status('clear-error'));
      await control('pass'); await refresh(); assert(status('empty') && !status('error') && !status('clear-error') && !status('clear-unknown'));
      await control('seed'); await refresh(); assert(rows().length === 20);
      stage = `${kind}-history-clear-reload-failure`;
      await commit('slowFailure',true);
      assert(!rows().length && status('error') && !status('stale') && !status('empty') && action(names.review).disabled);
      assert(status('cleared'));
      await pause(80);assert(document.activeElement===action(names.close));
      await control('pass'); await refresh(); assert(status('empty') && !status('error') && !status('cleared'));
      action(names.close).click(); await wait(() => !action(names.close));
    }
    // 第二次夹具为查看历史场景重建两类历史，收尾只清理由本轮生成的查询历史。
    await invoke('clear_search_history');
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'history-list-states-complete';
  } catch (error) { diagnostic = JSON.stringify({message:String(error?.message).slice(0,160)}); }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'real-history-storage-synthetic-read-faults-no-network'}});
})();
