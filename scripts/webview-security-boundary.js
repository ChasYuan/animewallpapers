// ANIMEWALLPAPER_REMOTE_IPC_BOUNDARY_V1：本地正对照＋回环远程页面真实ACL拒绝，零真实账号。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke, pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 20000;
    while (!await condition()) { if (performance.now() > until) throw new Error('security-boundary-timeout'); await pause(40); }
  };
  const state = () => invoke('remote_ipc_probe_state');
  let passed = false, stage = 'security-boundary-main-control', checks = 0, diagnostic = '';
  const assert = value => { if (!value) throw new Error('security-boundary-assertion'); ++checks; };
  try {
    await wait(() => document.querySelector('.grid-viewport')?.getAttribute('aria-busy') === 'false');
    await wait(() => document.querySelector('.post-card img[data-decoded="true"]'));
    const image = document.querySelector('.post-card img[data-decoded="true"]'), preview = image.src;
    await invoke('get_settings');
    const before = await state(); assert(before.settingsCalls > 0 && !before.windowPresent && before.result === 'pending');
    stage = 'security-boundary-same-window-control';
    await invoke('start_remote_ipc_probe', {preview});
    await wait(async () => (await state()).result !== 'pending');
    const remote = await state();
    assert(remote.served && remote.localControl && remote.result === 'deniedByAcl'
      && remote.settingsCalls === before.settingsCalls + 1 && remote.windowPresent);
    stage = 'security-boundary-preview-protocol-denial';
    assert(remote.previewResult === 'error' && image.isConnected && image.src === preview && image.naturalWidth > 0);
    stage = 'security-boundary-local-remains-authorized';
    await invoke('get_settings'); assert((await state()).settingsCalls === before.settingsCalls + 2);
    stage = 'security-boundary-close';
    await invoke('close_remote_ipc_probe'); await wait(async () => !(await state()).windowPresent);
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'security-boundary-complete';
    const end = await state();
    diagnostic = JSON.stringify({previewResult:remote.previewResult,protocolDenials:remote.protocolDenials,
      localControl:remote.localControl,remoteIpc:remote.result,settingsDelta:end.settingsCalls-before.settingsCalls});
  } catch (error) {
    diagnostic = JSON.stringify({message:String(error?.message).slice(0,120),state:await state()});
  } finally {
    await invoke('close_remote_ipc_probe').catch(() => {});
  }
  await invoke('finish_smoke', {report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'actual-loopback-remote-acl-denial-main-positive-control'}});
})();
