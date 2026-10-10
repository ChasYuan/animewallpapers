// 仅 smoke-test 特性构建会注入：验证真实 WebView 中的 IPC、DOM 与资源解码。
(async () => {
  const requestedMode = '__SMOKE_MODE__';
  const settingsTest = requestedMode.startsWith('settings-');
  const mode = requestedMode === 'webpage' ? 'live' : requestedMode === 'grid' || requestedMode === 'query' || settingsTest ? 'offline' : requestedMode;
  const waitFor = async (condition) => {
    const deadline = Date.now() + 25000;
    while (Date.now() < deadline) {
      if (condition()) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('冒烟测试超时');
  };
  let passed = false;
  let posts = 0;
  let decoded = 0;
  let stage = 'offline-list';
  try {
    await waitFor(() => requestedMode === 'grid'
      ? document.querySelector('.grid-viewport')?.dataset.total === '1000' && document.querySelectorAll('.post-card').length > 0
      : document.querySelectorAll('.post-card').length === 3);
    stage = 'offline-images';
    await waitFor(() => [...document.querySelectorAll('img')].every((image) => image.complete && image.naturalWidth > 0));
    if (requestedMode === 'query') {
      stage = 'query-input';
      const base = { site: 'yandere', rating: 'safe', page: 1, limit: 24 };
      const before = document.querySelector('img').src;
      for (const [condition, code] of [
        [{ tags: ['rating:explicit'] }, 'invalid_input'],
        [{ width: { min: 200, max: 100 } }, 'invalid_input'],
        [{ tags: ['landscape'] }, 'query_unverified'],
        [{ sort: 'score' }, 'query_unverified'],
      ]) {
        let rejected = false;
        try {
          await window.__TAURI_INTERNALS__.invoke('list_posts', {
            spec: { ...base, ...condition }, mode: 'live', generation: Date.now() * 1000 + 1000000,
          });
        } catch (error) { rejected = error?.code === code; }
        if (!rejected) throw new Error('查询校验错误');
      }
      if (document.querySelector('img').src !== before) throw new Error('无效查询改变了列表');
    }
    if (settingsTest) {
      stage = requestedMode;
      const selector = document.querySelectorAll('select')[2];
      if (requestedMode === 'settings-save') {
        if (selector.value !== 'all') throw new Error('新库默认分级错误');
        selector.value = 'safe';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
        await waitFor(() => !selector.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      }
      const settings = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (settings.rating !== 'safe' || selector.value !== 'safe') throw new Error('分级未保存或未恢复');
      await waitFor(() => [...document.querySelectorAll('img')].every((image) => image.complete && image.naturalWidth > 0));
    }
    if (mode === 'live') {
      stage = 'live-list';
      const selects = document.querySelectorAll('select');
      if (requestedMode === 'webpage') {
        selects[3].value = 'webpage';
        selects[3].dispatchEvent(new Event('change', { bubbles: true }));
      }
      selects[2].value = 'safe';
      selects[2].dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => !selects[2].disabled && document.querySelectorAll('.post-card').length === 3 && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      selects[1].value = 'live';
      selects[1].dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => document.querySelectorAll('.post-card').length > 3);
      stage = 'live-images';
      await waitFor(() => [...document.querySelectorAll('img')].slice(0, 3).every((image) => image.complete && image.naturalWidth > 0));
    }
    if (requestedMode === 'grid') {
      const viewport = document.querySelector('.grid-viewport');
      const bounded = () => {
        const columns = Number(viewport.dataset.columns);
        return document.querySelectorAll('.post-card').length <= (Math.ceil(viewport.clientHeight / 274) + 3) * columns;
      };
      stage = 'grid-bottom';
      viewport.scrollTop = viewport.scrollHeight;
      await waitFor(() => document.querySelector('[data-post-id="1000"]') && !document.querySelector('[data-post-id="1"]') && bounded());
      stage = 'grid-resize';
      const originalColumns = Number(viewport.dataset.columns);
      viewport.scrollTop = 20 * 274 + 23;
      await waitFor(() => Number(viewport.dataset.start) > 0);
      const anchor = Math.floor(viewport.scrollTop / 274) * Number(viewport.dataset.columns) + 1;
      viewport.style.width = '390px';
      await waitFor(() => Number(viewport.dataset.columns) <= 2 && document.querySelector(`[data-post-id="${anchor}"]`) && bounded());
      viewport.style.width = '';
      await waitFor(() => Number(viewport.dataset.columns) === originalColumns && bounded());
      stage = 'grid-replace';
      const token = document.querySelector('img')?.src;
      document.querySelector('.toolbar button').click();
      await waitFor(() => viewport.dataset.total === '1000' && viewport.scrollTop === 0 && document.querySelector('[data-post-id="1"]') && document.querySelector('img')?.src !== token);
      await waitFor(() => [...document.querySelectorAll('img')].slice(0, 3).every((image) => image.complete && image.naturalWidth > 0));
      if (!bounded()) throw new Error('网格挂载量越界');
    }
    posts = document.querySelectorAll('.post-card').length;
    decoded = [...document.querySelectorAll('img')].filter((image) => image.complete && image.naturalWidth > 0).length;
    const connection = document.querySelector('.connection-status')?.getAttribute('data-connection');
    passed = !document.querySelector('[role="alert"]') && decoded >= 3
      && document.querySelector('.grid-viewport')?.dataset.total === (requestedMode === 'grid' ? '1000' : mode === 'live' ? '24' : '3')
      && connection === (requestedMode === 'webpage' ? 'webpage' : mode === 'live' ? 'api' : 'offline');
    stage = 'complete';
  } catch { /* 失败报告不输出页面内容或远端响应。 */ }
  posts = document.querySelectorAll('.post-card').length;
  decoded = [...document.querySelectorAll('img')].filter((image) => image.complete && image.naturalWidth > 0).length;
  const alert = document.querySelector('[role="alert"]')?.textContent?.slice(0, 160) || '';
  const connection = document.querySelector('.connection-status')?.getAttribute('data-connection') || '';
  await window.__TAURI_INTERNALS__.invoke('finish_smoke', { report: { passed, mode, posts, decoded, stage, alert, connection } });
})();
