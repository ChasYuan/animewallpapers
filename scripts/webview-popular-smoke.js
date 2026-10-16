// 仅测试构建：真实热门UI／IPC／预览与独立目录重启恢复，不使用账号或写源站。
(async () => {
  const requested = '__POPULAR_MODE__';
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = condition => { if (!condition) throw new Error('popular_ui_assertion'); };
  const wait = async condition => {
    const until = Date.now() + 25000;
    while (Date.now() < until) { if (condition()) return; await pause(50); }
    throw new Error('popular_ui_timeout');
  };
  const select = (name, value) => {
    const input = document.querySelector(`[data-setting="${name}"]`);
    assert(input && !input.disabled); input.value = value; input.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const input = (name, value) => {
    const field = document.querySelector(`[data-setting="${name}"]`);
    assert(field && !field.disabled); field.value = value; field.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const ready = () => !!document.querySelector('[data-status="popular-end"]') && !document.querySelector('main [role="alert"]');
  const decodedImage = () => [...document.querySelectorAll('.post-card img')].find(image => image.dataset.decoded === 'true' && image.naturalWidth > 0);
  const popularCases = [];
  const settle = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  let passed = false, stage = 'popular-start', posts = 0, decoded = 0;
  try {
    await wait(() => button('latest') && !button('latest').disabled);
    assert(document.visibilityState === 'visible');
    await new Promise(resolve => requestAnimationFrame(resolve));
    if (['popular-restore','popular-matrix-restore'].includes(requested)) {
      const restoredPeriod = requested === 'popular-matrix-restore' ? 'day' : 'week';
      stage = 'popular-restore-offline';
      assert(document.querySelector('[data-setting="popular-period"]').value === restoredPeriod);
      assert(document.querySelector('[data-setting="popular-date"]').value === '2026-10-10');
      assert(document.querySelector('[data-setting="rating"]').value === 'safe');
      assert(document.querySelector('[data-status="discovery"]').textContent.includes(requested === 'popular-matrix-restore' ? '2026-10-10' : '2026-10-05～2026-10-11'));
      const settings = await invoke('get_settings');
      assert(settings.homeSearch.discovery.period === restoredPeriod && settings.homeSearch.rating === 'safe');
      assert(settings.lastSearch.discovery.period === restoredPeriod);
      button('settings').click(); select('mode', 'live');
      document.querySelector('.settings-panel').close();
      await wait(ready);
    } else if (requested === 'popular-matrix') {
      stage = 'popular-matrix-setup';
      await wait(() => document.querySelectorAll('.post-card').length === 3);
      assert(typeof window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__ === 'function');
      await window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__('placeholder');
      await wait(() => document.querySelectorAll('.post-card img').length === 0);
      await invoke('resize_layout_smoke', {width:400,height:700});
      await wait(() => innerWidth <= 410);
      button('popular').click(); await pause(0); await wait(ready);
      assert(document.querySelector('[data-status="discovery"]').nextElementSibling.textContent.includes('精确起止无法独立核验'));
      for (const period of ['recent','day','month','week']) {
        stage = `popular-matrix-${period}`;
        if (document.querySelector('[data-setting="popular-period"]').value !== period) {
          select('popular-period',period); await pause(0); await wait(ready);
        }
        if (period === 'day') {
          input('popular-date','2026-10-10');
          document.querySelector('[data-setting="popular-date"]').closest('form').requestSubmit();
          await pause(0); await wait(ready);
        }
        for (const rating of ['all','questionable','explicit','safe']) {
          stage = `popular-matrix-${period}-${rating}`;
          await invoke('smoke_stage',{stage});
          if (document.querySelector('[data-setting="rating"]').value !== rating) {
            select('rating',rating); await pause(0); await wait(ready);
          }
          await wait(() => !document.querySelector('[data-setting="rating"]').disabled);
          assert(button('next-page').disabled && document.querySelector('[data-setting="search"]').disabled);
          assert(document.querySelector('.connection-status').dataset.connection === 'api');
          assert(document.querySelectorAll('.post-card img').length === 0);
          const viewport = document.querySelector('.grid-viewport'), total = Number(viewport.dataset.total), visited = new Set();
          viewport.scrollIntoView({block:'nearest'}); await settle();
          const bounds = viewport.getBoundingClientRect();
          assert(bounds.width > 0 && bounds.height > 0 && bounds.top < innerHeight && bounds.bottom > 0);
          assert(Number.isSafeInteger(total) && total >= 0 && total <= 40 && viewport.clientHeight > 0);
          if (rating === 'all') assert(total > 0);
          const expected = {safe:'Safe',questionable:'Questionable',explicit:'Explicit'}[rating];
          const inspect = () => {
            for (const card of viewport.querySelectorAll('.post-card')) {
              assert(/^\d{1,20}$/.test(card.dataset.postId));
              const metadata = card.querySelector('.secondary-info');
              assert(metadata && (!expected || metadata.textContent.includes(`· ${expected} ·`)));
              visited.add(card.dataset.postId);
            }
          };
          for (let step = 0; step < 200; ++step) {
            viewport.scrollTop = step * Math.max(1, Math.floor(viewport.clientHeight * .8));
            await settle(); inspect();
            if (viewport.scrollTop + viewport.clientHeight >= viewport.scrollHeight - 1) break;
            assert(step < 199);
          }
          assert(visited.size === total);
          const main = document.querySelector('main');
          const horizontalOverflow = document.documentElement.scrollWidth > document.documentElement.clientWidth + 1 || main.scrollWidth > main.clientWidth + 1;
          assert(!horizontalOverflow);
          popularCases.push({period,rating,posts:total,visited:visited.size,width:innerWidth,dpr:devicePixelRatio,horizontalOverflow});
          viewport.scrollTop = 0; await settle();
        }
      }
      assert(popularCases.length === 16);
      stage = 'popular-matrix-safe-view';
      assert(popularCases.some(row => row.period === 'day' && row.rating === 'safe' && row.posts > 0));
      select('popular-period','day'); await pause(0); await wait(ready);
      await window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__('normal');
      await wait(decodedImage);
      decodedImage().closest('.post-card').querySelector('button.preview').click();
      await wait(() => document.querySelector('.image-viewer img')?.naturalWidth > 0);
      decoded++; button('close-viewer').click(); await wait(() => !document.querySelector('.image-viewer'));
      assert(document.querySelector('[data-setting="popular-period"]').value === 'day' && button('next-page').disabled);
      stage = 'popular-matrix-home';
      button('saved-searches').click(); await wait(() => button('create-saved') && !button('create-saved').disabled);
      input('saved-name','热门分级窄窗验证'); button('create-saved').click();
      await wait(() => button('home-saved') && !button('home-saved').disabled);
      button('home-saved').click(); await wait(() => button('home-saved').getAttribute('aria-pressed') === 'true' && !button('home-saved').disabled);
      button('close-saved').click();
      const settings = await invoke('get_settings');
      assert(settings.homeSearch.discovery.period === 'day' && settings.homeSearch.rating === 'safe');
    } else {
      await wait(() => document.querySelectorAll('.post-card').length === 3);
      stage = 'popular-recent'; button('popular').click(); await wait(ready);
      assert(document.querySelector('.grid-viewport').dataset.total === '40');
      assert(button('next-page').disabled && document.querySelector('[data-setting="search"]').disabled);
      stage = 'popular-day'; select('popular-period', 'day'); await pause(0);
      input('popular-date', '2026-10-10');
      document.querySelector('[data-setting="popular-date"]').closest('form').requestSubmit();
      await wait(() => ready() && document.querySelector('[data-status="discovery"]').textContent.includes('2026-10-10'));
      assert(document.querySelector('.grid-viewport').dataset.total === '38');
      stage = 'popular-safe'; select('rating', 'safe'); await pause(0); await wait(ready);
      await wait(decodedImage);
      assert([...document.querySelectorAll('.post-card')].every(card => card.querySelector('.secondary-info')?.textContent.includes('Safe')));
      stage = 'popular-view-return';
      decodedImage().closest('.post-card').querySelector('button.preview').click(); await wait(() => document.querySelector('.image-viewer img')?.naturalWidth > 0);
      decoded++;
      button('close-viewer').click();
      await wait(() => !document.querySelector('.image-viewer'));
      assert(document.querySelector('[data-setting="popular-period"]').value === 'day' && button('next-page').disabled);
      stage = 'popular-rapid-period';
      select('popular-period', 'month'); await pause(0); select('popular-period', 'week'); await pause(0); await wait(ready);
      assert(document.querySelector('[data-status="discovery"]').textContent.includes('2026-10-05～2026-10-11'));
      assert(button('next-page').disabled);
      stage = 'popular-home-save';
      button('saved-searches').click();
      await wait(() => button('create-saved') && !button('create-saved').disabled);
      input('saved-name', '热门重启测试'); button('create-saved').click();
      await wait(() => button('home-saved') && !button('home-saved').disabled);
      button('home-saved').click(); await wait(() => button('home-saved').getAttribute('aria-pressed') === 'true' && !button('home-saved').disabled);
      button('close-saved').click();
      const settings = await invoke('get_settings');
      assert(settings.homeSearch.discovery.period === 'week' && settings.lastSearch.discovery.period === 'week');
    }
    await wait(decodedImage); decoded++;
    posts = Number(document.querySelector('.grid-viewport').dataset.total);
    assert(posts > 0 && posts <= 40 && button('next-page').disabled && document.visibilityState === 'visible');
    stage = requested + '-complete'; passed = true;
  } catch (error) {
    if (['popular_ui_assertion','popular_ui_timeout'].includes(error?.message)) stage += '-' + error.message;
    else stage += error?.code === 'invalid_input' ? '-invalid-input' : '-unexpected';
  }
  await invoke('finish_smoke', {report:{passed,mode:'live',posts,decoded,stage,alert:'',connection:'api-visible-dom',...(requested === 'popular-matrix' ? {popularCases} : {})}});
})();
