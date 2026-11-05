// A1本机对照：只使用临时profile与合成Cookie，不访问源站或读取已有凭据。
const {app, BrowserWindow, session} = require('electron');
const {createServer} = require('node:http');
const {mkdtempSync, rmSync} = require('node:fs');
const {tmpdir} = require('node:os');
const {join} = require('node:path');
const {SessionProfiles} = require('../desktop/session-profiles.cjs');
const chips = process.argv.includes('--chips');
const download = process.argv.includes('--chips-download');
if (download && !chips) throw new Error('chips_required');

if (['no-sandbox','remote-debugging-port','remote-debugging-pipe','inspect','inspect-brk','enable-automation']
  .some(flag => app.commandLine.hasSwitch(flag))) throw new Error('unsafe_runtime_switches');
app.enableSandbox();
const directory = mkdtempSync(join(tmpdir(), 'animewallpaper-transport-local-'));
app.setPath('userData', directory);
app.setPath('sessionData', join(directory, 'session'));
const windows = [], observations = new Map();
let server, finished = false;
function finish(code) {
  if (finished) return;
  finished = true;
  for (const win of windows) if (!win.isDestroyed()) win.destroy();
  server?.closeAllConnections();
  server?.close();
  rmSync(directory, {recursive:true, force:true});
  app.exit(code);
}
app.on('will-quit', () => rmSync(directory, {recursive:true, force:true}));
// 外部正常退出时也只清理本次创建的临时目录；强杀可能遗留目录。
process.on('exit', () => rmSync(directory, {recursive:true, force:true}));
setTimeout(() => { console.error('local_transport_deadline'); finish(1); }, 30_000).unref();
app.whenReady().then(async () => {
  server = createServer((request, response) => {
    const path = request.url;
    if (!/^\/(bootstrap|read|download)\/(konachan|yandere|default)$/.test(path)
      && !['/redirect','/redirect-target'].includes(path)) {
      response.writeHead(404); response.end(); return;
    }
    if (path === '/redirect') {
      response.writeHead(302, {Location:'/redirect-target'}); response.end(); return;
    }
    observations.set(path, {
      // 仅本次合成值参与比较，真实Cookie与头不会输出或落盘。
      cookie:request.headers.cookie ?? '', ua:request.headers['user-agent'] ?? '',
    });
    response.setHeader('Cache-Control', 'no-store');
    response.setHeader('Content-Security-Policy', "default-src 'none'; frame-ancestors 'none'");
    if (path.startsWith('/bootstrap/')) {
      const owner = path.split('/')[2];
      response.setHeader('Set-Cookie', [
        `transport_lax=${owner}; Path=/; HttpOnly; SameSite=Lax`,
        `transport_strict=${owner}; Path=/; HttpOnly; SameSite=Strict`,
        ...(chips ? [
          `transport_secure=${owner}; Path=/; HttpOnly; SameSite=None; Secure`,
          `transport_partitioned=${owner}; Path=/; HttpOnly; SameSite=None; Secure; Partitioned`,
        ] : []),
      ]);
      response.setHeader('Content-Type', 'text/html'); response.end('<!doctype html><title>本机会话对照</title>');
    } else {
      if (path.startsWith('/download/')) response.setHeader('Content-Disposition', 'attachment; filename="synthetic.json"');
      response.setHeader('Content-Length', '2');
      response.setHeader('Content-Type', 'application/json'); response.end('[]');
    }
  });
  await new Promise((resolve, reject) => {
    server.once('error', reject); server.listen(0, '127.0.0.1', resolve);
  });
  const origin = `http://127.0.0.1:${server.address().port}`;
  const profiles = new SessionProfiles({session, security:{mode:'memory'}});
  const sessions = {konachan:profiles.get('konachan'), yandere:profiles.get('yandere'), default:session.defaultSession};
  for (const [site, isolated] of Object.entries(sessions)) {
    // 诊断替换仅本次Session的网络钩子，收紧为固定loopback；生产网络策略不变。
    isolated.webRequest.onBeforeRequest({urls:['<all_urls>']}, (details, callback) => {
      let permitted = false;
      try { permitted = new URL(details.url).origin === origin; } catch { /* 拒绝未知目标。 */ }
      callback({cancel:!permitted});
    });
    isolated.setPermissionCheckHandler(() => false);
    isolated.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
    const win = new BrowserWindow({show:false, webPreferences:{session:isolated, sandbox:true,
      contextIsolation:true, nodeIntegration:false, devTools:false}});
    windows.push(win);
    win.webContents.setWindowOpenHandler(() => ({action:'deny'}));
    for (const event of ['will-navigate','will-redirect','will-attach-webview'])
      win.webContents.on(event, event => event.preventDefault());
    await win.loadURL(`${origin}/bootstrap/${site}`);
    // 第二次原生导航检查Cookie实际发送；不读取Cookie存储或页面脚本。
    if (chips) await win.loadURL(`${origin}/bootstrap/${site}`);
  }
  const checks = {}, partitioned = {};
  for (const [site, isolated] of Object.entries(sessions)) {
    const response = await isolated.fetch(`${origin}/read/${site}`, {method:'GET', credentials:'include',
      redirect:'error', cache:'no-store', headers:{Accept:'application/json'}, signal:AbortSignal.timeout(5000)});
    if (!response.ok || await response.text() !== '[]') throw new Error('local_response');
    const observed = observations.get(`/read/${site}`);
    const cookies = observed.cookie.split(';').map(value => value.trim()).sort();
    checks[site] = {
      lax: cookies.includes(`transport_lax=${site}`),
      strict: cookies.includes(`transport_strict=${site}`),
      isolated: cookies.every(value => [`transport_lax=${site}`, `transport_strict=${site}`,
        ...(chips ? [`transport_secure=${site}`, `transport_partitioned=${site}`] : [])].includes(value)),
      sameUserAgent: observed.ua.length > 0 && observed.ua === observations.get(`/bootstrap/${site}`).ua,
    };
    if (chips) {
      const browserCookies = observations.get(`/bootstrap/${site}`).cookie.split(';').map(value => value.trim());
      partitioned[site] = {
        browser:browserCookies.includes(`transport_partitioned=${site}`),
        fetch:cookies.includes(`transport_partitioned=${site}`),
        secureControlBrowser:browserCookies.includes(`transport_secure=${site}`),
        secureControlFetch:cookies.includes(`transport_secure=${site}`),
      };
      if (download) {
        // 原生产configureSession仍阻止落盘；只比较服务器收到的请求Cookie。
        await new Promise((resolve, reject) => {
          const timeout = setTimeout(() => { isolated.removeListener('will-download', done); reject(new Error('download_timeout')); }, 5000);
          function done(event) { event.preventDefault(); clearTimeout(timeout); resolve(); }
          isolated.once('will-download', done);
          windows[Object.keys(sessions).indexOf(site)].webContents.downloadURL(`${origin}/download/${site}`);
        });
        const downloadCookies = observations.get(`/download/${site}`)?.cookie.split(';').map(value => value.trim()) ?? [];
        partitioned[site].download = downloadCookies.includes(`transport_partitioned=${site}`);
        partitioned[site].secureControlDownload = downloadCookies.includes(`transport_secure=${site}`);
      }
    }
  }
  let redirectRejected = false;
  try {
    const response = await sessions.konachan.fetch(`${origin}/redirect`,
      {credentials:'include', redirect:'error', signal:AbortSignal.timeout(5000)});
    await response.body?.cancel();
  } catch { redirectRejected = true; }
  const result = {probe:'local_session_transport', electron:process.versions.electron,
    sameSession:windows[0].webContents.session === profiles.get('konachan'), checks,
    ...(chips ? {partitioned} : {}),
    redirectRejected, redirectFollowed:observations.has('/redirect-target'), sourceRequests:0};
  console.log(JSON.stringify(result));
  // 差异属于实验结果，失败退出，不能把“诊断运行完成”记成传输一致。
  finish(result.sameSession && Object.values(checks).every(value => Object.values(value).every(Boolean))
    && redirectRejected && !result.redirectFollowed ? 0 : 2);
}).catch(() => { console.error('local_transport_unavailable'); finish(1); });
