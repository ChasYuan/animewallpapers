// 旧K宿主与统一桌面复用的网页边界；不为远端页面安装preload或业务IPC。
const ORIGINS = Object.freeze({ yandere: 'https://yande.re', konachan: 'https://konachan.com' });
const API_AUTHORIZATION_URL = 'https://konachan.com/post.json?page=1&limit=1';
const configured = new WeakMap();
function allowed(raw, site, local = false, detail = false) {
  if (local) return raw === 'about:blank';
  try {
    const u = new URL(raw);
    return u.origin === ORIGINS[site] && !u.username && !u.password
      && (u.pathname === '/post' || u.pathname === '/tag' || u.pathname === '/user' || u.pathname.startsWith('/cdn-cgi/')
        || ['/user/home', '/user/login', '/user/authenticate'].includes(u.pathname)
        || (detail && /^\/post\/show\/[1-9][0-9]*$/.test(u.pathname)));
  } catch { return false; }
}
function configureSession(isolated, {site, partition, local = false, paused, onDownload}) {
  if (!Object.hasOwn(ORIGINS, site) || !partition || partition.startsWith('persist:')) throw new Error('invalid_role');
  if (onDownload !== undefined && typeof onDownload !== 'function') throw new Error('invalid_role');
  let control = configured.get(isolated);
  if (control && (control.partition !== partition || control.site !== site || control.local !== local)) throw new Error('session_isolation');
  if (!control) {
    control = { partition, site, local, paused };
    configured.set(isolated, control);
    isolated.setPermissionCheckHandler(() => false);
    isolated.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
    isolated.on('will-download', (event, item, contents) => {
      // 默认拒绝；仅宿主内部的显式策略可接收匹配的原生API响应，页面不能授权。
      try { if (!control.paused() && control.onDownload?.(item, contents) === true) return; }
      catch { /* 策略失败仍拒绝，不进入系统保存对话框。 */ }
      event.preventDefault();
    });
    isolated.webRequest.onBeforeRequest({ urls: ['<all_urls>'] }, (details, callback) => {
      let unrelatedFrame = false;
      // 实际慢读取日志中的独立广告iframe；它不是站点业务、媒体或验证控件。
      // 只限制已确认的host／path／资源类型，不扩成第三方或挑战页面通用拦截。
      if (details.resourceType === 'subFrame') {
        try {
          const url = new URL(details.url);
          unrelatedFrame = url.origin === 'https://delivery.2d.net.co' && url.pathname === '/www/delivery/afr.php';
        } catch { /* URL异常仍由原导航／浏览器策略处理。 */ }
      }
      callback({ cancel: control.paused() || unrelatedFrame || (local && details.url.startsWith(ORIGINS[site] + '/')) });
    });
  }
  control.paused = paused;
  control.onDownload = onDownload;
}
function createBrowser({ BrowserWindow, session, sessionForSite, site, partition, local = false, paused, apiAuthorization = false,
  onNavigation, onGone, onClosed }) {
  if (!Object.hasOwn(ORIGINS, site) || !partition || partition.startsWith('persist:')) throw new Error('invalid_role');
  if (typeof apiAuthorization !== 'boolean' || apiAuthorization && (site !== 'konachan' || local)) throw new Error('invalid_role');
  const isolated = sessionForSite ? sessionForSite(site) : session.fromPartition(partition, { cache: false });
  configureSession(isolated, {site,partition,local,paused});
  const win = new BrowserWindow({ title: `${site === 'yandere' ? 'yande.re' : 'Konachan'} · 访问验证`, width: 1000, height: 760, show: false,
    webPreferences: { session: isolated, nodeIntegration: false, nodeIntegrationInWorker: false,
      nodeIntegrationInSubFrames: false, contextIsolation: true, sandbox: true,
      webSecurity: true, devTools: false, backgroundThrottling: false } });
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.on('page-title-updated', event => event.preventDefault());
  for (const name of ['will-navigate', 'will-redirect']) win.webContents.on(name, (event, legacyUrl) => {
    const target = event.url || legacyUrl;
    if (paused() || !(allowed(target, site, local, true)
      || apiAuthorization && target === API_AUTHORIZATION_URL)) event.preventDefault();
  });
  win.webContents.on('will-attach-webview', event => event.preventDefault());
  win.webContents.on('did-start-navigation', onNavigation);
  win.webContents.on('will-prevent-unload', event => event.preventDefault());
  win.webContents.on('render-process-gone', onGone);
  win.on('closed', onClosed);
  return win;
}
module.exports = { ORIGINS, API_AUTHORIZATION_URL, allowed, configureSession, createBrowser };
