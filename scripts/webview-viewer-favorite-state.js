// ANIMEWALLPAPER_VIEWER_FAVORITE_STATE_V1：真实本地收藏／合成读取失败与提交后回执丢失。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const control = value => invoke('favorite_list_smoke_control', {control:value});
  const wait = async condition => {
    const until = performance.now() + 10000;
    while (!await condition()) { if (performance.now() > until) throw new Error('favorite-state-timeout'); await pause(20); }
  };
  const error = () => document.querySelector('.image-viewer [role="alert"]');
  const pressed = () => action('toggle-favorite').getAttribute('aria-pressed');
  const current = () => Number(document.querySelector('.viewer-bottom strong')?.textContent.match(/#(\d+)/)?.[1]);
  const page = () => invoke('get_local_favorites', {query:{site:'yandere',rating:'all',tag:null,before:null,limit:24}});
  const idle = async () => { await pause(30); await wait(() => action('toggle-favorite') && !action('toggle-favorite').disabled); };
  let passed = false, checks = 0, stage = 'viewer-favorite-initial-read', diagnostic = '';
  const assert = (value, label) => { if (!value) throw new Error(label); ++checks; };
  try {
    await wait(() => document.querySelectorAll('.post-card').length === 3 && document.querySelector('[data-grid-index="0"] img[data-decoded="true"]'));
    const ids = [...document.querySelectorAll('.post-card')].map(row => Number(row.dataset.postId));
    await control('failure'); document.querySelector('[data-grid-index="0"]').click(); await wait(error);
    assert(action('toggle-favorite').disabled && action('retry-favorite-state'), 'favorite-initial-no-retry');
    await control('pass'); action('retry-favorite-state').click(); await idle();
    assert(pressed() === 'false' && !error(), 'favorite-retry-not-restored');
    stage = 'viewer-favorite-add-lost-receipt';
    await control('rejectWriteReceipt'); action('toggle-favorite').click(); await wait(error);
    assert(action('toggle-favorite').disabled && action('retry-favorite-state'), 'favorite-write-unknown-enabled');
    assert((await page()).items.some(row => row.postId === ids[0]), 'favorite-real-add-missing');
    stage = 'viewer-favorite-late-read';
    await control('slowRead'); action('retry-favorite-state').click(); await pause(30);
    document.querySelector('.image-next').click();
    await wait(() => current() === ids[1]); await idle(); await pause(450);
    assert(pressed() === 'false' && !error() && current() === ids[1], 'favorite-old-read-replaced-next');
    await control('pass'); document.querySelector('.image-previous').click(); await idle();
    assert(current() === ids[0] && pressed() === 'true', 'favorite-add-readback-missing');
    stage = 'viewer-favorite-remove-lost-receipt';
    await control('rejectWriteReceipt'); action('toggle-favorite').click(); await wait(error);
    assert(action('toggle-favorite').disabled && (await page()).items.length === 0, 'favorite-remove-unknown');
    action('retry-favorite-state').click(); await idle();
    assert(pressed() === 'false' && !error(), 'favorite-remove-readback-missing');
    stage = 'viewer-favorite-close-late';
    action('close-viewer').click(); await wait(() => !action('close-viewer'));
    await control('slowFailure'); document.querySelector('[data-grid-index="0"]').click();
    await wait(() => action('close-viewer')); action('close-viewer').click(); await wait(() => !action('close-viewer'));
    await control('pass'); document.querySelector('[data-grid-index="1"]').click(); await idle(); await pause(450);
    assert(current() === ids[1] && pressed() === 'false' && !error(), 'favorite-closed-read-replaced-new');
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible', 'favorite-network-or-hidden');
    passed = true; stage = 'viewer-favorite-state-complete';
  } catch (error) { diagnostic = JSON.stringify({message:String(error?.message).slice(0,160)}); }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'real-local-favorites-synthetic-read-and-committed-receipt-faults'}});
})();
