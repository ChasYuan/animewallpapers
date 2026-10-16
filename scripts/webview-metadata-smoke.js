// 独立验证真实 Rust→IPC 与图片解码，不作为可见网格／查看页交互验收。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  let stage = 'metadata-ready', passed = false, posts = 0, decoded = 0, originalRating;
  const assert = condition => { if (!condition) throw new Error('metadata_assertion'); };
  const unavailable = async operation => {
    try { await operation(); } catch (error) { if (error?.code === 'post_unavailable') return; throw error; }
    throw new Error('metadata_assertion');
  };
  try {
    const deadline = Date.now() + 25000;
    while (document.querySelectorAll('.post-card').length !== 3 && Date.now() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    assert(document.querySelectorAll('.post-card').length === 3);
    const firstPreview = document.querySelector('.post-card img').src;
    const resourceBase = firstPreview.slice(0, firstPreview.lastIndexOf('/') + 1);
    originalRating = (await invoke('get_settings')).rating;
    await invoke('save_rating', { rating: 'safe' });
    for (const preference of ['api', 'webpage', 'auto']) {
      for (const postId of [1270237, 1262252]) {
        stage = `metadata-post-${preference}-${postId}`;
        await invoke('smoke_stage', { stage });
        const result = await invoke('reopen_saved_post', { key: { site: 'yandere', postId }, mode: 'live', connection: preference });
        const post = result.post;
        assert(post.postId === postId && result.connection === (preference === 'webpage' ? 'webpage' : 'api') && result.fallbackReason === null);
        if (postId === 1262252) {
          assert(post.uploader === 'moonian' && post.tagTypes.tatekawa_mako === 'artist' && post.tagTypes.palette_qualia === 'circle' && !post.tagTypes.moonian);
        } else {
          const rows = post.imageVariants;
          assert(post.sourceUrl?.startsWith('https://') && post.tagTypes.tattoo === 'general');
          assert(rows.length === 4 && rows[0].width === 300 && rows[0].height === 169 && rows[1].sizeBytes === 366779 && rows[2].sizeBytes === 2128553 && rows[3].sizeBytes === 9946406 && rows[3].format === 'png');
        }
        const resource = await invoke('acquire_preview', { token: post.previewToken, priority: 'visible' });
        const image = new Image();
        try {
          image.src = resourceBase + encodeURIComponent(resource);
          document.body.append(image);
          await image.decode();
          assert(image.naturalWidth > 0 && image.naturalHeight > 0);
          decoded++;
        } finally {
          image.remove();
          await invoke('release_preview', { resource });
        }
        posts++;
        await invoke('cancel_saved_post');
      }
      stage = `metadata-missing-${preference}`;
      await unavailable(() => invoke('reopen_saved_post', { key: { site: 'yandere', postId: 9007199254740991 }, mode: 'live', connection: preference }));
    }
    await invoke('save_rating', { rating: 'explicit' });
    for (const preference of ['api', 'webpage', 'auto']) {
      stage = `metadata-rating-${preference}`;
      await unavailable(() => invoke('reopen_saved_post', { key: { site: 'yandere', postId: 1270237 }, mode: 'live', connection: preference }));
    }
    let generation = Date.now() * 1000;
    for (const preference of ['api', 'webpage', 'auto']) {
      for (const prefix of ['tat', 'fortune×', 'zzzz_contract_no_tag']) {
        stage = `metadata-tags-${preference}-${prefix}`;
        await invoke('smoke_stage', { stage });
        const page = await invoke('suggest_tags', { query: { site: 'yandere', mode: 'live', connection: preference, prefix, generation: ++generation } });
        assert(page.connection === (preference === 'webpage' ? 'webpage' : 'api') && page.fallbackReason === null && page.items.length <= 8);
        assert(page.items.every((item, index) => item.name.startsWith(prefix) && item.postCount != null && (!index || page.items[index - 1].postCount >= item.postCount)));
        if (prefix === 'tat') assert(page.items[0]?.name === 'tattoo' && page.items.some(item => item.name === 'tatekawa_mako' && item.tagType === 1));
        if (prefix === 'fortune×') assert(page.items[0]?.name === 'fortune×world');
        if (prefix === 'zzzz_contract_no_tag') assert(page.items.length === 0);
      }
    }
    stage = 'metadata-live-complete';
    passed = true;
  } catch (error) {
    const codes = ['network', 'contract', 'tag_contract', 'challenge', 'login_required', 'access_restricted', 'unexpected_response', 'resource_denied', 'invalid_image', 'post_unavailable', 'cancelled'];
    if (codes.includes(error?.code)) stage += '-' + error.code;
  } finally {
    try {
      await invoke('cancel_saved_post');
      if (originalRating !== undefined) await invoke('save_rating', { rating: originalRating });
    } catch { passed = false; stage = 'metadata-cleanup-failed'; }
  }
  await invoke('finish_smoke', { report: { passed, mode: 'live', posts, decoded, stage, alert: '', connection: 'metadata-only' } });
})();
