// 仅 smoke-test 特性构建会注入：验证真实 WebView 中的 IPC、DOM 与资源解码。
(async () => {
  const requestedMode = '__SMOKE_MODE__';
  const thousand = ['grid', 'display-save', 'display-restore'].includes(requestedMode);
  const settingsTest = requestedMode.startsWith('settings-');
  const isDecoded = (image) => image.dataset.decoded === 'true' && image.complete && image.naturalWidth > 0;
  let maxPublishBatch = 0;
  const batches = new MutationObserver((records) => {
    const published = records.filter((record) => record.target.dataset.decoded === 'true').length;
    maxPublishBatch = Math.max(maxPublishBatch, published);
  });
  batches.observe(document, { subtree: true, attributes: true, attributeFilter: ['data-decoded'] });
  const mode = ['live', 'webpage', 'search-api', 'search-webpage'].includes(requestedMode) ? 'live' : 'offline';
  const waitFor = async (condition) => {
    const deadline = Date.now() + 25000;
    while (Date.now() < deadline) {
      if (condition()) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('冒烟测试超时');
  };
  const checkPriorities = async () => {
    const deadline = Date.now() + 3000;
    while (Date.now() < deadline) {
      const images = [...document.querySelectorAll('.post-card img')];
      let matches = images.length >= 3;
      for (const image of images) {
        if (!image.getAttribute('src')) { matches = false; continue; }
        const resource = decodeURIComponent(new URL(image.src).pathname.slice(1));
        const actual = await window.__TAURI_INTERNALS__.invoke('preview_lease_priority', { resource });
        if (actual !== image.dataset.priority) matches = false;
      }
      if (matches) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('预览优先级未更新');
  };
  let passed = false;
  let posts = 0;
  let decoded = 0;
  let firstPreview = '';
  let stage = 'offline-list';
  try {
    await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage });
    await waitFor(() => thousand
      ? document.querySelector('.grid-viewport')?.dataset.total === '1000' && document.querySelectorAll('.post-card').length > 0
      : document.querySelectorAll('.post-card').length === 3);
    stage = 'offline-images';
    await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
    firstPreview = document.querySelector('img').src;
    await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage: 'decoded' });
    if (requestedMode.startsWith('display-')) {
      stage = requestedMode;
      const viewport = document.querySelector('.grid-viewport');
      const preferences = () => window.__TAURI_INTERNALS__.invoke('get_settings');
      const select = async (name, value) => {
        const control = document.querySelector(`[data-setting="${name}"]`);
        await waitFor(() => !control.disabled);
        control.value = value;
        control.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => !control.disabled);
      };
      document.querySelector('[data-action="settings"]').click();
      if (requestedMode === 'display-save') {
        const before = await preferences();
        if (!before.display.showInfo || before.display.theme !== 'system' || before.display.density !== 'standard') throw new Error('新库显示默认值错误');
        await select('density', 'compact');
        await waitFor(() => viewport.dataset.stride === '220');
        document.querySelector('.settings-panel').close();
        viewport.scrollTop = 20 * 220 + 55;
        await waitFor(() => Number(viewport.dataset.start) > 0);
        const anchor = Math.floor(viewport.scrollTop / 220) * Number(viewport.dataset.columns) + 1;
        document.querySelector('[data-action="settings"]').click();
        await select('density', 'spacious');
        await waitFor(() => viewport.dataset.stride === '340' && document.querySelector(`[data-post-id="${anchor}"]`));
        const rowStart = Math.floor(viewport.scrollTop / 340) * Number(viewport.dataset.columns) + 1;
        if (anchor < rowStart || anchor >= rowStart + Number(viewport.dataset.columns) || Math.abs(viewport.scrollTop % 340 - 85) > 2) throw new Error('密度切换丢失锚点或行内比例');
        await select('theme', 'light');
        if (getComputedStyle(document.documentElement).colorScheme !== 'light') throw new Error('浅色未生效');
        await select('theme', 'system');
        if (getComputedStyle(document.documentElement).colorScheme !== (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')) throw new Error('系统主题未生效');
        await select('theme', 'dark');
        const toggle = document.querySelector('[data-setting="show-info"]');
        toggle.click();
        await waitFor(() => !document.querySelector('.post-card .info') && !toggle.disabled);
        const after = await preferences();
        if (after.rating !== before.rating) throw new Error('显示设置改变分级');
      }
      const saved = await preferences();
      if (saved.display.showInfo || saved.display.theme !== 'dark' || saved.display.density !== 'spacious'
        || viewport.dataset.stride !== '340' || document.querySelector('.post-card .info')
        || getComputedStyle(document.documentElement).colorScheme !== 'dark') throw new Error('显示设置未保存或未恢复');
      document.querySelector('.settings-panel').close();
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"]') && [...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if (requestedMode === 'cache-clear') {
      stage = 'cache-clear';
      await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage });
      const before = await window.__TAURI_INTERNALS__.invoke('get_settings');
      const oldResource = decodeURIComponent(new URL(firstPreview).pathname.slice(1));
      document.querySelector('[data-action="settings"]').click();
      const button = document.querySelector('[data-action="clear-previews"]');
      if (button.disabled) throw new Error('清理入口不可用');
      button.click();
      await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage: 'cache-clear-clicked' });
      await waitFor(() => !button.disabled && document.querySelector('img')?.src !== firstPreview && document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
      const after = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (after.rating !== before.rating) throw new Error('清理改变了分级设置');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: oldResource })) throw new Error('清理后旧租约仍有效');
    }
    if (requestedMode === 'query') {
      stage = 'query-input';
      const base = { site: 'yandere', rating: 'safe', page: 1, limit: 24 };
      const before = document.querySelector('img').src;
      for (const [condition, code] of [
        [{ tags: ['rating:explicit'] }, 'invalid_input'],
        [{ width: { min: 200, max: 100 } }, 'invalid_input'],
        [{ tags: ['landscape', 'scenic', 'tattoo'] }, 'query_unverified'],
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
      const selector = document.querySelector('[data-setting="rating"]');
      if (requestedMode === 'settings-save') {
        if (selector.value !== 'all') throw new Error('新库默认分级错误');
        selector.value = 'safe';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
        await waitFor(() => !selector.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      }
      const settings = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (settings.rating !== 'safe' || selector.value !== 'safe') throw new Error('分级未保存或未恢复');
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
    }
    if (mode === 'live') {
      stage = 'live-list';
      document.querySelector('[data-action="settings"]').click();
      const selector = (name) => document.querySelector(`[data-setting="${name}"]`);
      if (requestedMode === 'webpage' || requestedMode === 'search-webpage') {
        selector('connection').value = 'webpage';
        selector('connection').dispatchEvent(new Event('change', { bubbles: true }));
      }
      selector('rating').value = 'safe';
      selector('rating').dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => !selector('rating').disabled && document.querySelectorAll('.post-card').length === 3 && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      selector('mode').value = 'live';
      selector('mode').dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => document.querySelectorAll('.post-card').length > 3);
      stage = 'live-images';
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].slice(0, 3).every(isDecoded));
      document.querySelector('.settings-panel').close();
    }
    if (requestedMode.startsWith('search-')) {
      const viewport = document.querySelector('.grid-viewport');
      const input = document.querySelector('[data-setting="search"]');
      const submit = async (value, condition) => {
        input.value = value;
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && condition());
      };
      stage = 'search-invalid';
      const token = document.querySelector('.post-card img').src;
      await submit('rating:explicit', () => document.querySelector('[role="alert"]'));
      if (document.querySelector('.post-card img').src !== token) throw new Error('无效输入替换了原列表');
      stage = 'search-filter';
      if (mode === 'offline') {
        await submit('tattoo -genshin_impact', () => viewport.dataset.total === '1' && document.querySelector('[data-post-id="1270237"]'));
        const card = document.querySelector('.post-card .preview');
        card.click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        document.querySelector('.image-viewer [aria-label="检索标签：tattoo"]').click();
        await waitFor(() => !document.querySelector('.image-viewer') && viewport.dataset.total === '2' && viewport.getAttribute('aria-busy') === 'false');
      } else {
        await submit('landscape genshin_impact', () => Number(viewport.dataset.total) > 0 && document.querySelector('.post-card'));
        document.querySelector('.post-card .preview').click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        if (!document.querySelector('.image-viewer [aria-label="检索标签：landscape"]') || !document.querySelector('.image-viewer [aria-label="检索标签：genshin_impact"]')) throw new Error('组合标签元数据不符');
        document.querySelector('[data-action="close-viewer"]').click();
        await submit('landscape -genshin_impact', () => Number(viewport.dataset.total) > 0 && document.querySelector('.post-card'));
        document.querySelector('.post-card .preview').click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        if (document.querySelector('.image-viewer [aria-label="检索标签：genshin_impact"]')) throw new Error('排除标签仍出现');
        document.querySelector('[data-action="close-viewer"]').click();
      }
      stage = 'search-empty';
      await submit('animewallpaper_contract_nonexistent_20261011', () => viewport.dataset.total === '0' && !document.querySelector('.post-card'));
      if (document.querySelector('[role="alert"]')) throw new Error('有效空结果显示错误');
      stage = 'search-reset';
      await submit('', () => viewport.dataset.total === (mode === 'offline' ? '3' : '24'));
      await waitFor(() => document.querySelectorAll('.post-card img').length >= 3 && [...document.querySelectorAll('.post-card img')].slice(0, 3).every(isDecoded));
    }
    if (requestedMode === 'ui') {
      stage = 'ui-viewer';
      const viewport = document.querySelector('.grid-viewport');
      const initialScroll = viewport.scrollTop;
      const card = document.querySelector('.post-card .preview');
      card.focus(); card.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      const viewer = document.querySelector('.image-viewer');
      const token = viewer.querySelector('img').src;
      viewer.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
      await waitFor(() => viewer.querySelector('img')?.src !== token && isDecoded(viewer.querySelector('img')));
      if (!viewer.querySelector('.viewer-bottom').textContent.includes('2 / 3')) throw new Error('前后图索引错误');
      const lease = decodeURIComponent(new URL(viewer.querySelector('img').src).pathname.slice(1));
      viewer.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
      if (viewport.scrollTop !== initialScroll || document.activeElement !== card) throw new Error('返回未恢复锚点与焦点');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: lease })) throw new Error('查看资源未释放');
      stage = 'ui-settings';
      document.querySelector('[data-action="settings"]').click();
      const panel = document.querySelector('.settings-panel');
      if (!panel.open) throw new Error('设置未打开');
      const toggle = document.querySelector('[data-setting="show-info"]');
      toggle.click();
      await waitFor(() => !document.querySelector('.post-card .info'));
      await waitFor(() => !toggle.disabled);
      toggle.click();
      await waitFor(() => document.querySelector('.post-card .info'));
      panel.close();
      const bounds = document.querySelector('.post-card').getBoundingClientRect();
      const info = document.querySelector('.post-card .info').getBoundingClientRect();
      if (Math.abs(bounds.bottom - info.bottom) > 2) throw new Error('信息条未叠加在卡片底部');
      if ([...document.querySelectorAll('.home-entry button, button.home-entry')].some((button) => !button.disabled)) throw new Error('未验证入口可用');
    }
    if (requestedMode === 'grid') {
      const viewport = document.querySelector('.grid-viewport');
      const firstResource = decodeURIComponent(new URL(firstPreview).pathname.slice(1));
      if (!await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: firstResource })) {
        throw new Error('挂载预览未持有租约');
      }
      const bounded = () => {
        const columns = Number(viewport.dataset.columns);
        return document.querySelectorAll('.post-card').length <= (Math.ceil(viewport.clientHeight / 274) + 3) * columns;
      };
      stage = 'grid-priority';
      await checkPriorities();
      if (!document.querySelector('img[data-priority="visible"]') || !document.querySelector('img[data-priority="prefetch"]')) {
        throw new Error('网格未区分可见与预取');
      }
      viewport.scrollTop = 274 + 23;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.dataset.priority === 'prefetch');
      if (document.querySelector('[data-post-id="1"] img').src !== firstPreview) throw new Error('优先级更新重建了资源');
      await checkPriorities();
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.dataset.priority === 'visible');
      await checkPriorities();
      stage = 'grid-bottom';
      viewport.scrollTop = viewport.scrollHeight;
      await waitFor(() => document.querySelector('[data-post-id="1000"]') && !document.querySelector('[data-post-id="1"]') && bounded());
      stage = 'grid-released-preview';
      // WebKit 可能复用已解码图片，用测试专用 IPC 检查 Rust 租约注册表。
      const releaseDeadline = Date.now() + 3000;
      while (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: firstResource })) {
        if (Date.now() >= releaseDeadline) throw new Error('离屏资源未撤销');
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      stage = 'grid-remount-preview';
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.src !== firstPreview
        && document.querySelector('[data-post-id="1"] img')?.naturalWidth > 0);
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
      const anchorScroll = viewport.scrollTop;
      const anchorCard = document.querySelector('.post-card .preview');
      anchorCard.focus(); anchorCard.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      document.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
      if (viewport.scrollTop !== anchorScroll || document.activeElement !== anchorCard) throw new Error('深处查看返回丢失锚点或焦点');
      const token = document.querySelector('img')?.src;
      document.querySelector('.toolbar button').click();
      await waitFor(() => viewport.dataset.total === '1000' && viewport.scrollTop === 0 && document.querySelector('[data-post-id="1"]') && document.querySelector('img')?.src !== token);
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
      stage = 'grid-decode-batches';
      if (maxPublishBatch === 0 || maxPublishBatch > 2) throw new Error('预览显示未分批');
      if (!bounded()) throw new Error('网格挂载量越界');
    }
    posts = document.querySelectorAll('.post-card').length;
    decoded = [...document.querySelectorAll('img')].filter(isDecoded).length;
    const connection = document.querySelector('.connection-status')?.getAttribute('data-connection');
    passed = !document.querySelector('[role="alert"]') && decoded >= 3
      && document.querySelector('.grid-viewport')?.dataset.total === (thousand ? '1000' : mode === 'live' ? '24' : '3')
      && connection === (requestedMode === 'webpage' || requestedMode === 'search-webpage' ? 'webpage' : mode === 'live' ? 'api' : 'offline');
    stage = 'complete';
  } catch { /* 失败报告不输出页面内容或远端响应。 */ }
  posts = document.querySelectorAll('.post-card').length;
  batches.disconnect();
  decoded = [...document.querySelectorAll('img')].filter(isDecoded).length;
  const alert = document.querySelector('[role="alert"]')?.textContent?.slice(0, 160) || '';
  const connection = document.querySelector('.connection-status')?.getAttribute('data-connection') || '';
  await window.__TAURI_INTERNALS__.invoke('finish_smoke', { report: { passed, mode, posts, decoded, stage, alert, connection } });
})();
