// ANIMEWALLPAPER_QUERY_SAVE_ORDER_V1：只暂挂首次保存，列表、查询缓存与历史走真实离线业务。
(async () => {
  const outcome = '__QUERY_SAVE_CASE__', invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('query-save-timeout'); await pause(40); }
  };
  const state = (release = false) => invoke('query_save_smoke_state', { release });
  const settings = () => invoke('get_settings');
  let passed = false, checks = 0, stage = 'query-save-initial-held', diagnostic = '';
  const assert = condition => { if (!condition) throw new Error('query-save-assertion'); ++checks; };
  try {
    await wait(async () => (await state()).waiting && document.querySelectorAll('.post-card').length === 3);
    assert((await settings()).lastSearch === null);
    stage = 'query-save-new-' + outcome;
    if (outcome === 'success') {
      const input = document.querySelector('[data-setting="search"]'); input.value = 'tattoo'; input.setSelectionRange(6, 6); input.dispatchEvent(new Event('input', { bubbles: true }));
      input.closest('form').requestSubmit();
      await wait(async () => (await settings()).lastSearch?.tags?.[0] === 'tattoo' && (await state()).completed === 1);
      assert(document.querySelectorAll('.post-card').length === 2);
    } else {
      const site = document.querySelector('[data-setting="site"]'); site.value = 'konachan'; site.dispatchEvent(new Event('change', { bubbles: true }));
      await wait(() => document.querySelector('main [role="alert"]'));
      assert((await state()).completed === 0 && (await settings()).lastSearch === null);
    }
    stage = 'query-save-old-released';
    await state(true);
    await wait(async () => !(await state()).waiting && (await state()).completed === (outcome === 'success' ? 2 : 1));
    const cached = (await settings()).lastSearch;
    const history = await invoke('get_search_history', { query: { before: null, limit: 20 } });
    assert(cached?.site === 'yandere' && (outcome === 'success' ? cached.tags?.[0] === 'tattoo' : cached.tags?.length === 0));
    assert(history.items.length === 1 && (outcome === 'success' ? history.items[0].spec.tags?.[0] === 'tattoo' : history.items[0].spec.tags?.length === 0));
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'query-save-order-' + outcome + '-complete';
  } catch (error) {
    if (['query-save-timeout', 'query-save-assertion'].includes(error?.message)) stage += '-' + error.message;
    diagnostic = JSON.stringify({ name: error?.name, message: String(error?.message).slice(0, 160),
      state: await state(), observedTags: (await settings()).lastSearch?.tags, cards: document.querySelectorAll('.post-card').length });
  }
  const calls = await state();
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: `query-save-${outcome}-attempts-${calls.attempts}-completed-${calls.completed}` } });
})();
