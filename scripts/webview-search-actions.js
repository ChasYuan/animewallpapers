// ANIMEWALLPAPER_SEARCH_ACTIONS_V1 ANIMEWALLPAPER_MAIN_LIST_FOCUS_V1 ANIMEWALLPAPER_MAIN_LIST_PENDING_FOCUS_V1：离线列表、真实设置IPC与合成界面事件，不访问源站。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) {
      if (performance.now() > until) throw new Error('search-actions-timeout');
      await pause(40);
    }
  };
  const field = name => document.querySelector(`[data-setting="${name}"]`);
  const button = name => document.querySelector(`[data-action="${name}"]`);
  const set = (name, value) => { const input = field(name); input.value = value; input.dispatchEvent(new Event('input', { bubbles: true })); };
  const snapshot = async () => JSON.stringify((await invoke('get_settings')).lastSearch);
  const fields = ['search', 'score-min', 'score-max', 'width-min', 'width-max', 'height-min', 'height-max', 'aspect-min', 'aspect-max'];
  const draft = ['tattoo', '-1000000000', '1000000000', '1', '100000', '1', '100000', '0.01', '100'];
  let passed = false, stage = 'search-actions-ready', checks = 0, diagnostic = '';
  const stats = () => invoke('list_smoke_state', { control: null });
  const fault = control => invoke('list_smoke_state', { control });
  const assert = condition => { if (!condition) throw new Error('search-actions-assertion'); ++checks; };
  try {
    await wait(() => document.querySelectorAll('.post-card img[data-decoded="true"]').length === 3 && !button('latest').disabled);
    assert(!document.querySelector('[data-status="search-summary"]'));
    // ANIMEWALLPAPER_FILTER_FORM_COMPOSITION_V1：数字筛选也不能以IME确认触发查询。
    button('advanced-filters').open=true;
    for(const [name,value] of [['score-min','1'],['width-min','10'],['aspect-min','0.5']]){
      stage='search-actions-filter-composition-'+name;
      const input=field(name),form=input.closest('form');input.focus();
      const before=(await stats()).started,beforeSaved=await snapshot();
      input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));set(name,value);
      form.dispatchEvent(new SubmitEvent('submit',{bubbles:true,cancelable:true}));await pause(80);
      assert((await stats()).started===before&&await snapshot()===beforeSaved&&input.value===value);
      input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:value}));
      for(const composing of [true,false]){
        const confirm=new KeyboardEvent('keydown',{key:'Enter',keyCode:229,isComposing:composing,bubbles:true,cancelable:true});
        if(input.dispatchEvent(confirm))form.dispatchEvent(new SubmitEvent('submit',{bubbles:true,cancelable:true}));
        await pause(50);assert((await stats()).started===before&&await snapshot()===beforeSaved);
      }
      set(name,'');input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',keyCode:13,isComposing:false,bubbles:true,cancelable:true}));form.requestSubmit();
      await wait(async()=>(await stats()).started===before+1&&!button('refresh-list').disabled);
      assert(!document.querySelector('main [role="alert"]'));
    }
    button('advanced-filters').open=false;
    stage = 'search-actions-apply';
    for (const [name, value] of [['rating', 'safe'], ['sort', 'score'], ['direction', 'asc']]) {
      const select = field(name); select.value = value; select.dispatchEvent(new Event('change', { bubbles: true }));
      await wait(() => !select.disabled && document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false');
    }
    button('advanced-filters').open = true;
    fields.forEach((name, index) => set(name, draft[index]));
    await wait(() => document.querySelector('[data-status="search-draft"]'));
    assert(!document.querySelector('[data-status="applied-filters"]'));
    button('apply-aspect').click();
    await wait(async () => !document.querySelector('[data-status="search-draft"]') && (await snapshot()).includes('tattoo'));
    const applied = await snapshot(), appliedSpec = JSON.parse(applied);
    assert(appliedSpec.rating === 'safe' && appliedSpec.sort === 'score' && appliedSpec.direction === 'asc');
    assert(appliedSpec.width?.min === 1 && appliedSpec.height?.max === 100000 && appliedSpec.aspectRatio?.min === 0.01 && appliedSpec.aggregateScore?.min === -1000000000);
    button('advanced-filters').open = false;
    const summary = document.querySelector('[data-status="applied-filters"]');
    assert(summary.textContent.includes('tattoo') && summary.textContent.includes('总分') && summary.textContent.includes('宽') && summary.textContent.includes('高') && summary.textContent.includes('站点比例'));
    stage = 'search-actions-invalid-restore';
    const beforeRestore = (await stats()).started;
    set('search', 'rating:explicit'); set('score-min', 'invalid'); set('width-max', '0'); set('aspect-min', 'Infinity');
    field('search').closest('form').requestSubmit();
    await wait(() => document.querySelector('main [role="alert"]'));
    assert(await snapshot() === applied && (await stats()).started === beforeRestore);
    button('restore-search-draft').click();
    await wait(() => !document.querySelector('[data-status="search-draft"]') && document.activeElement === field('search'));
    assert(fields.every((name, index) => field(name).value === draft[index]));
    assert(!document.querySelector('main [role="alert"]') && await snapshot() === applied && (await stats()).started === beforeRestore);
    await pause(400);
    assert(!document.querySelector('[data-tag-completion]'));
    stage = 'search-actions-clear';
    set('search', '-tattoo'); set('height-min', 'not-a-number');
    await wait(() => !button('restore-search-draft').disabled);
    button('clear-search-filters').click();
    await wait(async () => {
      const saved = JSON.parse(await snapshot());
      return saved.tags?.length === 0 && !saved.width && document.querySelectorAll('.post-card img[data-decoded="true"]').length === 3;
    });
    const cleared = JSON.parse(await snapshot());
    assert(!cleared.excludedTags?.length && !cleared.aggregateScore && !cleared.height && !cleared.aspectRatio && cleared.page === 1);
    assert(fields.every(name => field(name).value === '') && !document.querySelector('[data-status="search-summary"]'));
    assert(field('rating').value === 'safe' && field('sort').value === 'score' && field('direction').value === 'asc' && field('mode').value === 'offline' && field('connection').value === 'auto');
    assert(document.activeElement === field('search') && !document.querySelector('main [role="alert"]'));
    stage = 'search-actions-empty-restore';
    const emptySnapshot = await snapshot(), beforeEmptyRestore = (await stats()).started;
    set('search', 'tat'); await wait(() => document.querySelector('[data-status="search-draft"]'));
    button('restore-search-draft').click();
    await wait(() => !document.querySelector('[data-status="search-summary"]'));
    assert(await snapshot() === emptySnapshot && (await stats()).started === beforeEmptyRestore && field('search').value === '');
    stage = 'search-actions-narrow';
    await invoke('resize_layout_smoke', { width: 400, height: 400 }); await pause(250);
    set('search', '猫'.repeat(128));
    await wait(() => document.querySelector('[data-status="search-summary"]'));
    assert(document.documentElement.scrollWidth <= innerWidth + 1 && document.querySelector('.search-summary').scrollWidth <= document.querySelector('.search-summary').clientWidth + 1);
    button('restore-search-draft').click();
    await wait(() => !document.querySelector('[data-status="search-summary"]'));
    stage = 'search-actions-long-applied';
    set('search', 'a'.repeat(128) + ' -' + 'b'.repeat(128));
    field('search').closest('form').requestSubmit();
    await wait(async () => JSON.parse(await snapshot()).tags?.[0]?.length === 128 && !document.querySelector('[data-status="search-draft"]'));
    const longSummary = document.querySelector('[data-status="applied-filters"]');
    assert(longSummary.textContent.includes('a'.repeat(128)) && document.documentElement.scrollWidth <= innerWidth + 1 && longSummary.scrollWidth <= longSummary.clientWidth + 1);
    button('clear-search-filters').click();
    await wait(async () => JSON.parse(await snapshot()).tags?.length === 0 && !document.querySelector('[data-status="search-summary"]'));
    stage = 'search-actions-cancel-request';
    const beforeCancel = await snapshot(), beforeCancelled = (await stats()).cancelled;
    set('search', 'slow_cancel'); field('search').closest('form').requestSubmit();
    await wait(() => button('stop-list'));
    await pause(80);
    button('stop-list').focus();button('stop-list').click();
    await wait(async () => (await stats()).cancelled > beforeCancelled && document.querySelector('[data-status="list-stopped"]'));
    assert(await snapshot() === beforeCancel && !button('stop-list') && !button('refresh-list').disabled && button('next-page').disabled);
    assert(!document.querySelector('[data-status="empty-list"]') && !document.querySelector('main [role="alert"]'));
    await wait(()=>document.activeElement===document.querySelector('[data-status="list-stopped"]'));
    stage='search-actions-stop-active-focus';
    button('refresh-list').focus();button('refresh-list').click();await wait(()=>button('stop-list'));
    await wait(()=>document.activeElement===button('stop-list'));assert(document.activeElement===button('stop-list'));
    await fault('delayCancel');button('stop-list').focus();button('stop-list').click();field('search').focus();await pause(300);
    assert(document.activeElement===field('search') && document.querySelector('[data-status="list-stopped"]'));
    stage = 'search-actions-stale-cancel';
    button('refresh-list').click(); await wait(() => button('stop-list'));
    await fault('delayCancel'); button('stop-list').click();
    set('search', 'tattoo'); field('search').closest('form').requestSubmit();
    await wait(async () => JSON.parse(await snapshot()).tags?.[0] === 'tattoo' && !document.querySelector('[data-status="list-stopped"]'));
    await pause(300);
    assert(!document.querySelector('main [role="alert"]') && document.querySelectorAll('.post-card').length === 2);
    stage = 'search-actions-stale-success';
    const lastSuccess = await snapshot(), beforeReady = (await stats()).ready;
    await fault('delayReply'); set('search', 'seifuku'); field('search').closest('form').requestSubmit();
    await wait(async () => button('stop-list') && (await stats()).ready > beforeReady);
    button('stop-list').click();
    await pause(500);
    assert(await snapshot() === lastSuccess && document.querySelector('[data-status="list-stopped"]') && document.querySelectorAll('.post-card').length === 0);
    stage = 'search-actions-cancel-failure';
    set('search', 'slow_cancel'); field('search').closest('form').requestSubmit();
    await wait(() => button('stop-list'));
    await fault('rejectCancel'); button('stop-list').click();
    await wait(() => document.querySelector('main [role="alert"]'));
    assert(document.querySelector('[data-status="list-stopped"]') && await snapshot() === lastSuccess);
    await wait(()=>document.activeElement===document.querySelector('[data-status="list-error"]'));
    button('clear-search-filters').click();
    await wait(async () => JSON.parse(await snapshot()).tags?.length === 0 && !document.querySelector('[data-status="list-stopped"]') && !document.querySelector('main [role="alert"]'));
    stage='search-actions-refresh-focus';
    button('refresh-list').focus();button('refresh-list').click();
    await wait(()=>document.activeElement===document.querySelector('[data-grid-index="0"]'));
    stage='search-actions-refresh-active-focus';
    await fault('delayReply');button('refresh-list').focus();button('refresh-list').click();field('search').focus();
    await wait(()=>!button('refresh-list').disabled);await pause(100);
    assert(document.activeElement===field('search'));
    stage='search-actions-refresh-modal';
    await fault('delayReply');button('refresh-list').focus();button('refresh-list').click();button('settings').click();
    const close=document.querySelector('.settings-panel .panel-heading button');close.focus();
    await wait(()=>!button('refresh-list').disabled);await pause(100);
    assert(document.activeElement===close && document.querySelector('.settings-panel').open);
    document.querySelector('.settings-panel').close();
    stage='search-actions-empty-refresh-focus';
    set('search','no_such_tag');field('search').closest('form').requestSubmit();
    await wait(()=>document.querySelector('[data-status="empty-list"]')&&!button('refresh-list').disabled);
    button('refresh-list').focus();button('refresh-list').click();
    await wait(()=>document.activeElement===document.querySelector('[data-status="empty-list"]'));
    assert(document.querySelector('.grid-viewport').dataset.total==='0');
    // ANIMEWALLPAPER_APPLY_SEARCH_FOCUS_V1：历史和规则应用后可直接用键盘查看结果。
    stage='search-actions-history-apply-focus';
    const history=await invoke('get_search_history',{query:{before:null,limit:20}});
    const previous=history.items.find(item=>item.spec.tags?.join(',')==='tattoo'&&!item.spec.width&&!item.spec.aggregateScore);
    assert(previous);
    button('search-history').focus();button('search-history').click();
    await wait(()=>document.querySelector(`[data-history-id="${previous.id}"] [data-action="apply-history"]`));
    const historyApply=document.querySelector(`[data-history-id="${previous.id}"] [data-action="apply-history"]`);
    historyApply.focus();historyApply.click();
    await wait(()=>!document.querySelector('[data-action="close-history"]')&&field('search').value==='tattoo'&&!button('refresh-list').disabled);
    await wait(()=>document.activeElement===document.querySelector('[data-grid-index="0"]'));
    stage='search-actions-saved-apply-focus';
    button('saved-searches').focus();button('saved-searches').click();await wait(()=>!button('create-saved').disabled);
    const nameField=field('saved-name');nameField.value='键盘应用规则';nameField.dispatchEvent(new Event('input',{bubbles:true}));
    button('create-saved').focus();button('create-saved').click();
    await wait(()=>document.querySelector('[data-saved-id] [data-action="apply-saved"]:not(:disabled)'));
    const savedApply=document.querySelector('[data-saved-id] [data-action="apply-saved"]');savedApply.focus();savedApply.click();
    await wait(()=>!document.querySelector('.saved-panel').open&&!button('refresh-list').disabled);
    await wait(()=>document.activeElement===document.querySelector('[data-grid-index="0"]'));
    assert(field('search').value==='tattoo');
    button('saved-searches').click();await wait(()=>document.querySelector('.saved-panel').open);
    button('delete-saved').click();await wait(()=>document.querySelector('[data-status="saved-empty"]')&&!button('reload-saved').disabled);
    button('close-saved').click();await wait(()=>!document.querySelector('.saved-panel').open);
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'search-actions-complete';
  } catch (error) {
    if (['search-actions-timeout', 'search-actions-assertion'].includes(error?.message)) stage += '-' + error.message;
    diagnostic = JSON.stringify({ name: error?.name, message: String(error?.message).slice(0, 200),
      stats: await stats(), input: field('search')?.value, stopped: !!document.querySelector('[data-status="list-stopped"]'),
      stopButton: !!button('stop-list'), alerts: [...document.querySelectorAll('main [role="alert"]')].map(node => node.textContent.slice(0, 150)) });
  }
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: 'offline-real-settings-synthetic-input', listRequests: await stats() } });
})();
