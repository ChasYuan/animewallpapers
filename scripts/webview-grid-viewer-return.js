// ANIMEWALLPAPER_GRID_VIEWER_RETURN_V3：离线三图，换列复用卡片后的返回焦点／主动移焦保护。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const viewport = () => document.querySelector('.grid-viewport');
  const card = index => document.querySelector(`[data-grid-index="${index}"]`);
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('grid-return-timeout'); await pause(30); }
  };
  let passed = false, checks = 0, decoded = 0, stage = 'grid-return-ready', diagnostic = '';
  const assert = value => { if (!value) throw new Error('grid-return-assertion'); ++checks; };
  const open = async index => {
    const postId = Number(card(index).closest('[data-post-id]').dataset.postId);
    card(index).focus(); card(index).click();
    await wait(() => document.querySelector('.image-viewer img[data-decoded="true"]'));
    ++decoded;
    await wait(async () => (await invoke('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:20}})).items[0]?.post.postId === postId);
    await pause(0);
  };
  try {
    await wait(() => card(2) && !action('refresh-list').disabled);
    await invoke('resize_layout_smoke',{width:1400,height:850}); await pause(200);
    assert(Number(viewport().dataset.columns) >= 2);
    const opener = card(1); await open(1);
    stage = 'grid-return-opener-retained';
    await invoke('resize_layout_smoke',{width:400,height:700});
    await wait(() => Number(viewport().dataset.columns) === 1);
    assert(opener.isConnected && opener === card(1));
    action('close-viewer').click(); await wait(() => !document.querySelector('.image-viewer'));
    await pause(100); stage = 'grid-return-focus';
    assert(document.activeElement === card(1));
    card(1).dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true,cancelable:true}));
    await wait(() => document.activeElement === card(2)); assert(document.activeElement === card(2));
    stage = 'grid-return-user-focus'; await open(2);
    action('close-viewer').click();
    const search = document.querySelector('[data-setting="search"]'); search.focus();
    await wait(() => !document.querySelector('.image-viewer')); await pause(100);
    assert(document.activeElement === search);
    stage = 'grid-return-user-card'; await open(1);
    action('close-viewer').click(); const chosen = card(2); chosen.focus();
    await wait(() => !document.querySelector('.image-viewer')); await pause(100);
    assert(document.activeElement === chosen);
    assert(document.documentElement.scrollWidth <= innerWidth + 1);
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'grid-viewer-return-complete';
  } catch (error) {
    diagnostic = JSON.stringify({message:String(error?.message).slice(0,160),active:document.activeElement?.tagName,index:document.activeElement?.dataset?.gridIndex,columns:viewport()?.dataset.columns});
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded,stage,alert:diagnostic,connection:'offline-real-grid-viewer-resize-focus'}});
})();
