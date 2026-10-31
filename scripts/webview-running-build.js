// ANIMEWALLPAPER_RUNNING_BUILD_V1：外部验证器先替换启动路径，再由真实IPC读取运行文件摘要。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke, pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('running-build-timeout'); await pause(40); }
  };
  let passed = false, checks = 0, stage = 'running-build-ready', identity = null, diagnostic = '';
  const assert = condition => { if (!condition) throw new Error('running-build-assertion'); ++checks; };
  try {
    await wait(() => document.querySelector('.post-card img[data-decoded="true"]'));
    await invoke('smoke_stage', { stage });
    await wait(() => invoke('running_build_smoke_ready'));
    stage = 'running-build-help';
    document.querySelector('.app-header button[aria-label="帮助"]').click();
    await wait(() => document.querySelector('[data-running-build]'));
    identity = await invoke('get_running_build');
    assert(/^[a-f0-9]{64}$/.test(identity.sha256) && Number.isSafeInteger(identity.bytes) && identity.bytes > 0);
    assert(document.querySelector('[data-running-build]').dataset.runningBuild === identity.sha256 && document.querySelector('[data-program-version]').textContent === identity.version);
    assert(identity.version === document.querySelector('[data-app-version]').dataset.appVersion && !document.querySelector('.help-panel [role="alert"]'));
    document.querySelector('.program-identity summary').click();
    assert(document.querySelector('[data-program-sha256]').textContent === identity.sha256);
    stage = 'running-build-narrow';
    await invoke('resize_layout_smoke', { width: 400, height: 400 }); await pause(250);
    const panel = document.querySelector('.help-panel'), code = document.querySelector('[data-program-sha256]');
    assert(panel.scrollWidth <= panel.clientWidth + 1 && code.scrollWidth <= code.clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth + 1);
    panel.querySelector('.panel-heading button').click();
    await wait(() => !panel.open);
    document.querySelector('.app-header button[aria-label="帮助"]').click();
    await wait(() => panel.open);
    assert(document.querySelector('[data-running-build]').dataset.runningBuild === identity.sha256 && !document.querySelector('[data-status="build-identity-loading"]'));
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'running-build-complete';
  } catch (error) {
    if (['running-build-timeout', 'running-build-assertion'].includes(error?.message)) stage += '-' + error.message;
    diagnostic = JSON.stringify({ name: error?.name, message: String(error?.message).slice(0, 160),
      shown: !!document.querySelector('[data-running-build]'), errors: [...document.querySelectorAll('.help-panel [role="alert"]')].map(node => node.textContent.slice(0, 120)) });
  }
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: identity ? 'sha256:' + identity.sha256 : '' } });
})();
