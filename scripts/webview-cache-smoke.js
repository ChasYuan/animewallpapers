// 独立真实 JPEG 缓存验证：不等待 rAF，不作为可见渲染或浏览流畅度验收。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const cold = '__CACHE_MODE__' === 'preview-cache-cold';
  const samples = [];
  let stage = 'cache-ready', passed = false, posts = 0, decoded = 0, originalRating;
  const assert = condition => { if (!condition) throw new Error('cache_assertion'); };
  const stats = () => invoke('preview_read_stats');
  try {
    const deadline = Date.now() + 25000;
    while ((!document.querySelector('.post-card img')?.src || document.querySelectorAll('.post-card').length !== 3) && Date.now() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    assert(document.querySelectorAll('.post-card').length === 3);
    const source = document.querySelector('.post-card img').src;
    const base = source.slice(0, source.lastIndexOf('/') + 1);
    originalRating = (await invoke('get_settings')).rating;
    await invoke('save_rating', { rating: 'safe' });
    if (cold) {
      await invoke('clear_preview_cache');
      // 清缓存会撤销代次；用独立离线列表重新建立有效代次，不写查询历史。
      await invoke('list_posts', { spec: { site: 'yandere', rating: 'safe', limit: 3, page: 1 }, mode: 'offline', generation: Date.now() * 1000, connection: 'auto' });
    }
    for (const phase of [cold ? 'cold' : 'disk', 'memory']) {
      for (const postId of [1270237, 1262252]) {
        stage = `cache-${phase}`;
        await invoke('smoke_stage', { stage });
        const result = await invoke('reopen_saved_post', { key: { site: 'yandere', postId }, mode: 'live', connection: 'api' });
        assert(result.post.postId === postId && result.connection === 'api');
        const before = await stats();
        const resource = await invoke('acquire_preview', { token: result.post.previewToken, priority: 'visible' });
        const image = new Image();
        const start = performance.now();
        try {
          // 每次使用新租约 URL，避免 WebView 图片缓存让 Rust 读取路径未被执行。
          image.src = base + encodeURIComponent(resource);
          document.body.append(image);
          await image.decode();
          const decodeMs = performance.now() - start;
          assert(image.naturalWidth > 0 && image.naturalHeight > 0);
          const after = await stats();
          const delta = Object.fromEntries(Object.keys(before).map(key => [key, after[key] - before[key]]));
          assert(delta.networkAttempts === (phase === 'cold' ? 1 : 0));
          assert(delta.memoryHits === (phase === 'memory' ? 1 : 0));
          assert(delta.diskHits === (phase === 'disk' ? 1 : 0));
          assert(phase === 'cold' ? delta.networkBytes > 0 : delta.networkBytes === 0);
          samples.push({ phase, decodeMs, width: image.naturalWidth, height: image.naturalHeight, ...delta });
          decoded++;
        } finally {
          image.remove();
          await invoke('release_preview', { resource });
          assert(!(await invoke('preview_lease_active', { resource })));
        }
        posts++;
        await invoke('cancel_saved_post');
      }
    }
    stage = cold ? 'cache-cold-complete' : 'cache-warm-complete';
    passed = true;
  } catch (error) {
    // 固定错误白名单，避免把远端内容或完整异常写进报告。
    if (['network', 'contract', 'cancelled', 'invalid_image', 'post_unavailable', 'preview_cache'].includes(error?.code)) stage += '-' + error.code;
  } finally {
    try {
      await invoke('cancel_saved_post');
      if (originalRating !== undefined) await invoke('save_rating', { rating: originalRating });
    } catch { passed = false; stage = 'cache-cleanup-failed'; }
  }
  await invoke('finish_smoke', { report: { passed, mode: 'live', posts, decoded, stage, alert: '', connection: 'cache-only', cache: { samples } } });
})();
