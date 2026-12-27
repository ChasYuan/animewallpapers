const { app, BrowserWindow, protocol, session, ipcMain, Menu, net, dialog, safeStorage, screen, nativeTheme } = require('electron');
const { resolve, join, extname } = require('node:path');
const { readdirSync } = require('node:fs');
const { pathToFileURL } = require('node:url');
const { Worker, COMMANDS, trusted, verifyIdentity } = require('./worker.cjs');
const { WebpageRoles, validClearRequest } = require('./webpages.cjs');
const { DownloadActions } = require('./downloads.cjs');
const { FavoriteActions } = require('./favorites.cjs');
const { RecoveryWindows, manifest } = require('./recovery.cjs');
const { resolveSessionSecurity } = require('./session-policy.cjs');
const { SessionLifecycle } = require('./session-lifecycle.cjs');
const { AccountRecovery } = require('./account-recovery.cjs');
const { loadLayout } = require('./layout.cjs');
const { prepareProfile } = require('./profile.cjs');
const { inspectCookieEncryption } = require('./runtime-security.cjs');
const { SessionProfiles } = require('./session-profiles.cjs');
const { prepareWindowState } = require('./window-state.cjs');
const { overlayStyle, attachTitlebar } = require('./titlebar.cjs');
const customTitlebar = process.platform === 'linux' && process.env.ANIMEWALLPAPER_SYSTEM_TITLEBAR !== '1';

if (['no-sandbox', 'remote-debugging-port', 'remote-debugging-pipe', 'inspect', 'inspect-brk', 'inspect-port', 'enable-automation', 'js-flags', 'disable-web-security', 'host-resolver-rules']
  .some(flag => app.commandLine.hasSwitch(flag))) throw new Error('unsafe_runtime_switches');
app.enableSandbox();

protocol.registerSchemesAsPrivileged([
  { scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true } },
  { scheme: 'preview', privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } },
]);
const root = resolve(__dirname, '..');
const layoutStarted = Date.now();
const layout = loadLayout(root, process.env.ANIMEWALLPAPER_DESKTOP_PROFILE ?? 'release');
app.setName('animewallpapers');
// 与现有AppImage桌面文件同名，供Wayland app_id及X11 WM_CLASS匹配品牌图标。
if (process.platform === 'linux') app.setDesktopName('animewallpapers.desktop');
if (process.env.ANIMEWALLPAPER_DESKTOP_TIMINGS === '1') console.info('desktop_startup_timing', JSON.stringify({phase:'layout', milliseconds:Date.now()-layoutStarted}));
// 随包候选仍使用独立试用身份，不直接打开原正式程序的数据库。
const trial = layout.packaged
  ? join(process.env.XDG_DATA_HOME?.startsWith('/') ? process.env.XDG_DATA_HOME
    : join(app.getPath('home'), '.local', 'share'), layout.manifest.identifier) : join(root, '.tools', 'electron-d1');
const recoveryProfile = process.env.ANIMEWALLPAPER_ELECTRON_RECOVERY === undefined ? null
  : manifest({ expected: JSON.parse(process.env.ANIMEWALLPAPER_ELECTRON_RECOVERY) });
delete process.env.ANIMEWALLPAPER_ELECTRON_RECOVERY;
const profileDirectory = prepareProfile(trial, recoveryProfile?.id ?? null);
const profile = profileDirectory.path;
app.setPath('userData', profile);
app.setPath('sessionData', profile);
let worker, window, activeWebpages = null, stopping = false, readyToQuit = false, flushOnQuit = null;
let recoveryReady = false;
if (recoveryProfile) process.on('disconnect', () => { if (!recoveryReady) app.quit(); });
if (!app.requestSingleInstanceLock()) app.quit();
else {
  app.on('second-instance', () => {
    if (!window || window.isDestroyed()) return;
    if (window.isMinimized()) window.restore();
    window.show();
    window.focus();
  });
  app.whenReady().then(async () => {
  if (stopping) return;
  Menu.setApplicationMenu(null);
  profileDirectory.verify();
  const lifecycle = await SessionLifecycle.open(join(profile, 'webpage-session-state'));
  if (stopping) return;
  let cookieEncryption, securityCheck;
  const resolveSecurity = () => securityCheck ??= (async () => {
    cookieEncryption ??= inspectCookieEncryption();
    const encryption = await cookieEncryption;
    if (encryption === 'unknown') cookieEncryption = null;
    const status = await resolveSessionSecurity(safeStorage, encryption);
    // 瞬时超时或密钥环暂锁不永久锁死本次运行，允许显式重查或下次切站重试。
    if (status.mode !== 'persistent' && ['storage_unavailable', 'runtime_unverified'].includes(status.reason)) {
      securityCheck = null;
    }
    return status;
  })();
  profileDirectory.verify();
  const profiles = new SessionProfiles({
    session,
    profile: profileDirectory,
    recovery: !!recoveryProfile,
    resolveSecurity,
    defaultPersistentSites: ['konachan'],
  });
  flushOnQuit = () => profiles.flushOpened('konachan');
  const webpages = new WebpageRoles({ BrowserWindow, session,
    lifecycle, profiles, isolatedApi:true,
    onApiReady: site => { if (!stopping && window && !window.isDestroyed()) window.webContents.send('desktop:site-api-ready', site); },
    apiVotes: process.env.ANIMEWALLPAPER_K_API_WRITE === '1',
    timings: process.env.ANIMEWALLPAPER_DESKTOP_TIMINGS === '1' });
  activeWebpages = webpages;
  worker = new Worker(layout.worker, join(trial, 'data'), { webpages: {
    // 双站仅保留撤销本站浏览器绑定；业务统一进入已核验API。
    read: request => validClearRequest(request) ? webpages.read(request) : Promise.resolve({kind:'protocol',html:''}),
    api: webpages.api,
    cancel: request => webpages.cancel(request),
    close: () => webpages.close(),
  }, recoveryProfile, sessionApi:true, freeze:!layout.packaged });
  worker.on('exit', () => { if (!stopping) app.quit(); });
  const identityStarted = Date.now();
  const identity = await verifyIdentity(worker, {
    version: layout.manifest.version, sha256: layout.workerSha, bytes: layout.workerBytes,
  });
  if (stopping) return;
  if (process.env.ANIMEWALLPAPER_DESKTOP_TIMINGS === '1') console.info('desktop_startup_timing', JSON.stringify({phase:'worker_ready', milliseconds:Date.now()-identityStarted}));
  const accounts = new AccountRecovery({ worker, lifecycle,
    prepare: (...args) => webpages.prepareAccount(...args),
    invalidate: (...args) => webpages.invalidateAccount(...args),
    flush: site => profiles.flush(site),
    // profile保护及实际运行时未验，不接受环境变量／界面参数解锁持久恢复。
    eligible: () => false });
  // 业务库成功打开后才创建可见窗口；启动失败不能报告副本已打开。
  if (recoveryProfile) await worker.request('get_settings');
  const local = session.fromPartition('desktop-d1');
  local.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
  local.setPermissionCheckHandler(() => false);
  local.on('will-download', event => event.preventDefault());
  const dist = layout.ui;
  // 只服务构建时已存在的普通资源；URL 不能成为任意文件路径。
  const assets = new Map([['/index.html', join(dist, 'index.html')]]);
  for (const name of readdirSync(join(dist, 'assets'))) {
    if (/^[\w.-]+$/.test(name)) assets.set(`/assets/${name}`, join(dist, 'assets', name));
  }
  local.protocol.handle('app', async request => {
    const url = new URL(request.url), file = assets.get(url.pathname);
    if (request.method !== 'GET' || url.host !== 'ui' || url.search || !file) return new Response(null, { status: 403 });
    const response = await net.fetch(pathToFileURL(file).toString());
    const headers = new Headers(response.headers);
    headers.set('Content-Security-Policy', "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' preview:; connect-src 'self' preview:; font-src 'self'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'");
    headers.set('X-Content-Type-Options', 'nosniff');
    if (extname(file) === '.js') headers.set('Content-Type', 'text/javascript');
    return new Response(response.body, { headers });
  });
  let active = 0;
  local.protocol.handle('preview', async request => {
    const url = new URL(request.url);
    if (request.method !== 'GET' || url.host !== 'image' || url.search || url.hash
      || !/^\/[a-zA-Z0-9~-]{1,160}$/.test(url.pathname) || active >= 4) return new Response(null, { status: 403 });
    if (request.signal.aborted) return new Response(null, { status: 499 });
    active++;
    let stream = null, finished = false, opening = true, cleanup, bodyController;
    const timer = setTimeout(() => close(), 65_000);
    timer.unref();
    const finish = error => {
      if (!finished) {
        finished = true;
        clearTimeout(timer);
        request.signal.removeEventListener('abort', close);
        if (error) bodyController?.error(error);
      }
      // 迟到打开及关闭回执尚未完成时仍占额度，避免连续取消挤满Rust图片流。
      if (!opening) cleanup ??= Promise.resolve().then(() => stream === null ? undefined
        : worker.request('close_preview', { stream })).catch(() => {}).finally(() => { active--; });
      return cleanup;
    };
    const close = () => finish(new Error('preview_cancelled_or_timed_out'));
    request.signal.addEventListener('abort', close, { once: true });
    try {
      const opened = await worker.request('open_preview', { resource: url.pathname.slice(1) });
      stream = opened.result.stream;
      opening = false;
      if (finished || request.signal.aborted) { close(); return new Response(null, { status: 499 }); }
      const body = new ReadableStream({
        start(controller) { bodyController = controller; },
        async pull(controller) {
          try {
            const chunk = await worker.request('read_preview', { stream });
            if (finished) return;
            controller.enqueue(chunk.body);
            if (chunk.result.done) { stream = null; controller.close(); finish(); }
          } catch (error) { finish(error); }
        }, cancel: () => finish(),
      }, { highWaterMark: 0 });
      return new Response(body, { headers: { 'Content-Type': opened.result.mime,
        'Content-Length': String(opened.result.size), 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' } });
    } catch { opening = false; close(); return new Response(null, { status: request.signal.aborted ? 499 : 403 }); }
  });
  const windowState = prepareWindowState({ screen, profile: profileDirectory,
    wayland: process.env.XDG_SESSION_TYPE === 'wayland' || !!process.env.WAYLAND_DISPLAY });
  window = new BrowserWindow({ ...windowState.options, icon: layout.icon, title: recoveryProfile
    ? `animewallpapers ${layout.manifest.version} · 恢复副本 ${recoveryProfile.id}` : `animewallpapers ${layout.manifest.version}`,
    ...(customTitlebar ? { titleBarStyle: 'hidden', titleBarOverlay: overlayStyle('system', nativeTheme.shouldUseDarkColors) } : {}),
    webPreferences: { session: local, preload: join(__dirname, 'preload.cjs'), nodeIntegration: false,
      contextIsolation: true, sandbox: true, webSecurity: true, webviewTag: false,
      additionalArguments: [...(recoveryProfile ? ['--animewallpaper-recovery-window'] : []),
        ...(customTitlebar ? ['--animewallpaper-custom-titlebar'] : [])] } });
  const setWindowTheme = customTitlebar ? attachTitlebar(window, nativeTheme) : null;
  windowState.attach(window);
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  window.webContents.on('will-navigate', event => event.preventDefault());
  window.webContents.on('will-attach-webview', event => event.preventDefault());
  window.webContents.on('render-process-gone', () => app.quit());
  if (recoveryProfile) window.webContents.on('page-title-updated', event => event.preventDefault());
  window.on('closed', () => app.quit());
  const downloads = new DownloadActions({ worker, dialog, window, current: () => !stopping && !window.isDestroyed() });
  const favorites = new FavoriteActions({ worker, dialog, window, current: () => !stopping && !window.isDestroyed(),
    fallback: (...args) => downloads.request(...args) });
  const recovery = new RecoveryWindows({ executable: process.execPath, entry: __filename,
    runtimeArgs: app.commandLine.hasSwitch('disable-setuid-sandbox') ? ['--disable-setuid-sandbox'] : [],
    current: () => !stopping && !window.isDestroyed() });
  ipcMain.handle('desktop:invoke', async (event, command, args) => {
    if (!trusted(event, window) || !(COMMANDS.has(command) || ['set_window_theme', 'prepare_site_api', 'get_webpage_account_recovery', 'get_webpage_session_security', 'close_webpage_window', 'launch_recovery_profile', 'choose_download_directory', 'choose_favorite_export_directory', 'preview_favorite_import', 'import_local_favorites'].includes(command))) return { error: { code: 'access_denied', message: '桌面请求被拒绝' } };
    if (recoveryProfile && command === 'launch_recovery_profile') return { error: {
      code: 'recovery_profile_platform', message: '请从原窗口打开其他恢复副本。' } };
    try {
      if (command === 'set_window_theme') return setWindowTheme ? { result: setWindowTheme(args) }
        : { error: { code: 'migration_pending', message: '当前使用系统标题栏' } };
      if (command === 'get_webpage_account_recovery') return { result: accounts.status(args) };
      if (command === 'get_webpage_session_security') {
        if (args !== undefined && (args === null || typeof args !== 'object' || Array.isArray(args) || Object.keys(args).length))
          return { error: {code:'invalid_input',message:'登录保存检查不接受参数'} };
        return { result: await resolveSecurity() };
      }
      if (command === 'prepare_site_api') {
        if (args && !Array.isArray(args) && args.site === 'konachan') await profiles.ensure('konachan');
        return { result: webpages.prepareApi(args) };
      }
      return { result: command === 'close_webpage_window' ? webpages.closeWindow(args)
      : command === 'launch_recovery_profile' ? await recovery.launch(args, () => trusted(event, window))
      : ['connect_account_read', 'restore_account_login', 'disconnect_account_read', 'cancel_account_read'].includes(command)
        ? (await accounts.request(command, args)).result
      : await favorites.request(command, args, () => trusted(event, window)) }; }
    catch (error) {
      const structured = error && typeof error === 'object' && !(error instanceof Error)
        && typeof error.code === 'string' && typeof error.message === 'string';
      return { error: structured ? { code: error.code, message: error.message }
        : { code: typeof error?.code === 'string' && /^[a-z0-9_]+$/.test(error.code) ? error.code : 'desktop_unavailable',
          message: '桌面业务操作失败，请稍后重试' } };
    }
  });
  await window.loadURL('app://ui/index.html');

  if (recoveryProfile && process.connected) {
    recoveryReady = true;
    process.send({ v: 1, event: 'recovery_ready', id: recoveryProfile.id }, error => { if (error) app.quit(); });
  }
}).catch(error => { console.error('桌面启动失败：', error.message); app.quit(); });
}
app.on('window-all-closed', () => app.quit());
app.on('before-quit', event => {
  if (!worker) { stopping = true; return; }
  if (readyToQuit) return;
  event.preventDefault();
  if (stopping) return;
  stopping = true;
  ipcMain.removeHandler('desktop:invoke');
  // 先同步停止并销毁隐藏网页窗口，再执行 Cookie 刷盘与 worker 优雅退出，避免漏刷关窗前的最后 Cookie 变更。
  try { activeWebpages?.close(); } catch {}
  const flushing = (() => { try { return Promise.resolve(flushOnQuit?.()).catch(() => {}); } catch { return Promise.resolve(); } })();
  void Promise.allSettled([flushing, worker.stop()]).finally(() => { readyToQuit = true; app.quit(); });
});
