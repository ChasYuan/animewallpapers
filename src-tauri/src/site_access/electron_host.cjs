// 原生宿主实验：无调试接口，无preload／页面业务IPC；DOM沿用既有提取脚本。
const { app, BrowserWindow, session, Menu } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { randomUUID } = require('node:crypto');
// 随包启动器关闭不可用的setuid helper，用户命名空间沙箱仍由enableSandbox强制启用。
const args = process.argv.filter(value => value !== '--disable-setuid-sandbox');
const scratch = args[2];
const local = args[3] === 'local';
if (args.includes('local')) process.stderr.write(`NATIVE_BOOT argc=${args.length} local=${local}\n`);
if (!scratch || !path.isAbsolute(scratch) || !['local', 'site'].includes(args[3])
    || ['remote-debugging-port', 'remote-debugging-pipe', 'inspect', 'inspect-brk',
      'enable-automation', 'no-sandbox'].some(flag => app.commandLine.hasSwitch(flag))) {
  if (local) process.stderr.write('NATIVE_BOOT rejected_arguments_or_switches\n');
  process.exit(1);
}
const directory = fs.lstatSync(scratch);
if (!directory.isDirectory() || directory.isSymbolicLink() || directory.uid !== process.getuid()
    || (directory.mode & 0o777) !== 0o700) process.exit(1);
const cancelFd = fs.openSync(path.join(scratch, 'cancel-id'), fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW);
const cancelMeta = fs.fstatSync(cancelFd);
if (!cancelMeta.isFile() || cancelMeta.size !== 8 || cancelMeta.uid !== process.getuid()) process.exit(1);
app.setPath('userData', path.join(scratch, 'profile'));
app.setPath('sessionData', path.join(scratch, 'session'));
app.setPath('crashDumps', path.join(scratch, 'crash'));
app.enableSandbox();
const source = fs.readFileSync(path.join(__dirname, 'webpage_snapshot.js'), 'utf8');
const LIMIT = 2 * 1024 * 1024;
let win;
let generation = 0;
let documentGeneration = 0;
let busy = false;
let stopped = false;
let sequence = 0;
let acknowledged = 0;
let paused = false;
function pause() {
  paused = true;
  win.webContents.stop();
}
function cancellation() {
  const value = Buffer.alloc(8);
  if (fs.readSync(cancelFd, value, 0, 8, 0) !== 8) throw new Error('cancel_slot');
  return os.endianness() === 'LE' ? value.readBigUInt64LE() : value.readBigUInt64BE();
}
function acknowledge() {
  const id = cancellation();
  if (id > BigInt(acknowledged) && id <= BigInt(sequence)) {
    acknowledged = Number(id);
    // 迟到的旧取消只补回执，不能暂停已经开始的新一轮搜索。
    if (id === BigInt(sequence)) pause();
    frame({ id: acknowledged, bytes: 0, error: 'cancelled' });
  }
}
function allowed(raw, detail = false) {
  if (local) return raw === 'about:blank';
  try {
    const u = new URL(raw);
    return u.origin === 'https://konachan.com' && !u.username && !u.password
      && (u.pathname === '/post' || u.pathname.startsWith('/cdn-cgi/')
        || (detail && /^\/post\/show\/[1-9][0-9]*$/.test(u.pathname)));
  } catch { return false; }
}
function sameTarget(raw, target) {
  try {
    const a = new URL(raw), b = new URL(target);
    a.searchParams.sort();
    b.searchParams.sort();
    return a.href === b.href;
  } catch { return false; }
}
function frame(header, body = Buffer.alloc(0)) {
  const json = Buffer.from(JSON.stringify(header));
  const prefix = Buffer.alloc(4);
  prefix.writeUInt32BE(json.length);
  process.stdout.write(Buffer.concat([prefix, json, body]));
}
async function snapshot() {
  const before = generation;
  const url = win.webContents.getURL();
  if (!allowed(url)) return null;
  const value = await win.webContents.executeJavaScriptInIsolatedWorld(1001, [{ code: source }], false);
  if (stopped || generation !== before || win.webContents.getURL() !== url) return null;
  if (typeof value !== 'string' || Buffer.byteLength(value) > LIMIT) throw new Error('snapshot_limit');
  const result = JSON.parse(value);
  if (!result || typeof result.html !== 'string' || result.html.length > 500000
      || !['ready', 'challenge', 'layout', 'limit'].includes(result.kind)
      || Object.keys(result).sort().join(',') !== 'html,kind') throw new Error('snapshot_contract');
  return result;
}
async function read(request) {
  if (busy || request.id !== sequence + 1 || request.id > 4096
      || typeof request.url !== 'string' || request.url.length > 4096
      || !allowed(request.url) || (!local && new URL(request.url).pathname !== '/post')
      || Object.keys(request).sort().join(',') !== 'id,url') return app.exit(1);
  busy = true;
  sequence = request.id;
  paused = false;
  let deadline;
  try {
    let finished = false;
    let challengePresented = false;
    let challengeDocuments = 0;
    let lastChallengeGeneration = -1;
    let loadFailure = null;
    // 导航后允许用户亲自验证；不合成输入、不重载挑战。
    void win.loadURL(request.url).catch(error => {
      if (!busy || sequence !== request.id || paused) return;
      // Chromium -3为取消／重定向；-379为HTTP错误页，须继续识别其DOM是否挑战。
      if (error?.errno !== -3 && error?.errno !== -379) loadFailure = 'network';
    });
    const start = Date.now();
    while (!stopped && Date.now() - start < 300000 && !finished) {
      if (cancellation() >= BigInt(request.id)) {
        acknowledge();
        finished = true;
        break;
      }
      if (loadFailure) {
        pause();
        frame({ id: request.id, bytes: 0, error: loadFailure });
        finished = true;
        break;
      }
      if (!win.webContents.isLoadingMainFrame() && sameTarget(win.webContents.getURL(), request.url)) {
        const result = await snapshot();
        if (cancellation() >= BigInt(request.id)) {
          acknowledge();
          finished = true;
          break;
        }
        if (loadFailure) continue;
        if (result && result.kind === 'ready') {
          const body = Buffer.from(result.html);
          if (body.length > LIMIT) throw new Error('snapshot_limit');
          // 保留同一网页与内存会话，仅收起窗口；需要人工验证时在下方恢复。
          win.hide();
          frame({ id: request.id, bytes: body.length, error: null }, body);
          finished = true;
        } else if (result && result.kind !== 'challenge') {
          pause();
          frame({ id: request.id, bytes: 0, error: result.kind === 'limit' ? 'file_limit' : 'html' });
          finished = true;
        } else if (result?.kind === 'challenge') {
          // 同一文档的多次DOM观测不计为新挑战；只有确认的新主文档才累计。
          if (lastChallengeGeneration !== documentGeneration) {
            lastChallengeGeneration = documentGeneration;
            challengeDocuments++;
          }
          if (challengeDocuments >= 3) {
            pause();
            frame({ id: request.id, bytes: 0, error: 'challenge' });
            finished = true;
          } else if (!challengePresented) {
            challengePresented = true;
            win.show();
            win.focus();
          }
        }
      }
      if (!finished) await new Promise(resolve => { deadline = setTimeout(resolve, 500); });
    }
    if (!finished && !stopped) {
      if (process.env?.ANIMEWALLPAPER_KONACHAN_TRACE === '1') {
        process.stderr.write(`NATIVE_WAIT_STATE ${JSON.stringify({
          loading: win.webContents.isLoadingMainFrame(),
          allowed: allowed(win.webContents.getURL()),
          target_matches: sameTarget(win.webContents.getURL(), request.url),
          challenge_documents: challengeDocuments,
        })}\n`);
      }
      pause();
      frame({ id: request.id, bytes: 0, error: challengeDocuments ? 'challenge' : 'load_timeout' });
    }
  } catch {
    if (!stopped) frame({ id: request.id, bytes: 0, error: 'protocol' });
  } finally {
    clearTimeout(deadline);
    busy = false;
  }
}
app.whenReady().then(() => {
  Menu.setApplicationMenu(null);
  const isolated = session.fromPartition(`konachan-native-${randomUUID()}`, { cache: false });
  isolated.setPermissionCheckHandler(() => false);
  isolated.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
  isolated.on('will-download', event => event.preventDefault());
  // 只在暂停后阻断本会话的新请求；正常读取不修改URL、请求头或凭据。
  isolated.webRequest.onBeforeRequest({ urls: ['<all_urls>'] }, (details, callback) => {
    callback({ cancel: paused || (local && details.url.startsWith('https://konachan.com/')) });
  });
  win = new BrowserWindow({ title: 'Konachan · 访问验证', width: 1000, height: 760, show: false,
    webPreferences: { session: isolated, nodeIntegration: false, nodeIntegrationInWorker: false,
      nodeIntegrationInSubFrames: false, contextIsolation: true, sandbox: true,
      webSecurity: true, devTools: false, backgroundThrottling: false } });
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.on('page-title-updated', event => event.preventDefault());
  for (const name of ['will-navigate', 'will-redirect']) win.webContents.on(name, (event, legacyUrl) => {
    if (paused || !allowed(event.url || legacyUrl, true)) event.preventDefault();
  });
  win.webContents.on('did-start-navigation', event => {
    if (event.isMainFrame) {
      generation++;
      if (!event.isSameDocument) documentGeneration++;
    }
  });
  win.webContents.on('will-prevent-unload', event => event.preventDefault());
  win.webContents.on('render-process-gone', () => app.exit(1));
  win.on('closed', () => { stopped = true; app.quit(); });
  if (local) {
    const initialWindowVisible = win.isVisible();
    // 本地夹具验证原生隔离世界；只在本地模式注册，不访问源站。
    void win.loadURL('about:blank').then(async () => {
      const renderer = win.webContents.getOSProcessId();
      const status = fs.readFileSync(`/proc/${renderer}/status`, 'utf8');
      const sandbox = {
        renderer_sandbox: win.webContents.getLastWebPreferences().sandbox === true,
        no_new_privileges: /^NoNewPrivs:\s+1$/m.test(status),
        seccomp_filter: /^Seccomp:\s+2$/m.test(status),
        separate_user_namespace: fs.readlinkSync(`/proc/${renderer}/ns/user`) !== fs.readlinkSync('/proc/self/ns/user'),
      };
      process.stderr.write(`NATIVE_SANDBOX_PROOF ${JSON.stringify(sandbox)}\n`);
      if (!Object.values(sandbox).every(Boolean)) return app.exit(1);
      const fixture = fs.readFileSync(path.join(__dirname, '../../fixtures/konachan-native-synthetic.html'), 'utf8');
      await win.webContents.executeJavaScript(`document.documentElement.innerHTML = ${JSON.stringify(fixture)}; document.querySelector = () => { throw new Error('page-world'); }; true;`);
      // 本地模式专用：用原生接口确认隐藏后的真实计时／RAF，不注入官网。
      await win.webContents.executeJavaScriptInIsolatedWorld(1001, [{ code: `
        globalThis.__nativeClockProbe = { timers: 0, frames: 0, running: true };
        const p = globalThis.__nativeClockProbe;
        p.timer = setInterval(() => p.timers++, 40);
        const tick = () => { if (p.running) { p.frames++; requestAnimationFrame(tick); } };
        requestAnimationFrame(tick); true;
      ` }]);
      const clock = async () => JSON.parse(await win.webContents.executeJavaScriptInIsolatedWorld(1001, [{
        code: `JSON.stringify({visibility: document.visibilityState, timers: globalThis.__nativeClockProbe.timers, frames: globalThis.__nativeClockProbe.frames})`,
      }]));
      await new Promise(resolve => setTimeout(resolve, 350));
      const beforeHide = await clock();
      win.hide();
      await new Promise(resolve => setTimeout(resolve, 350));
      const hidden = await clock();
      const hiddenWindow = !win.isVisible();
      win.show();
      await new Promise(resolve => setTimeout(resolve, 150));
      const restored = await clock();
      const proof = { initial_window_visible: initialWindowVisible,
        hidden_window: hiddenWindow, hidden_visibility: hidden.visibility,
        hidden_timers: hidden.timers - beforeHide.timers, hidden_frames: hidden.frames - beforeHide.frames,
        restored_window: win.isVisible(), restored_visibility: restored.visibility };
      process.stderr.write(`NATIVE_VISIBILITY_PROOF ${JSON.stringify(proof)}\n`);
      await win.webContents.executeJavaScriptInIsolatedWorld(1001, [{ code: `
        globalThis.__nativeClockProbe.running = false; clearInterval(globalThis.__nativeClockProbe.timer); true;
      ` }]);
      if (proof.initial_window_visible || !proof.hidden_window || proof.hidden_visibility !== 'visible' || proof.hidden_timers < 1
          || proof.hidden_frames < 1 || !proof.restored_window || proof.restored_visibility !== 'visible') {
        return app.exit(1);
      }
      const result = await snapshot();
      if (result?.kind !== 'ready') {
        process.stderr.write(`NATIVE_LOCAL_SNAPSHOT ${result?.kind || 'stale'}\n`);
        return app.exit(1);
      }
      const body = Buffer.from(result.html);
      frame({ id: 1, bytes: body.length, error: null }, body);
      setTimeout(() => app.quit(), 250);
    }).catch(error => {
      process.stderr.write(`NATIVE_LOCAL_SNAPSHOT_FAILED ${error?.name || 'Error'} ${String(error?.message).slice(0, 300)}\n`);
      app.exit(1);
    });
  } else {
    let pending = Buffer.alloc(0);
    process.stdin.on('data', chunk => {
      if (pending.length + chunk.length > 8196) return app.exit(1);
      pending = Buffer.concat([pending, chunk]);
      while (pending.length >= 4) {
        const bytes = pending.readUInt32BE();
        if (!bytes || bytes > 8192) return app.exit(1);
        if (pending.length < bytes + 4) break;
        let request;
        try { request = JSON.parse(pending.subarray(4, bytes + 4).toString('utf8')); }
        catch { return app.exit(1); }
        pending = pending.subarray(bytes + 4);
        void read(request);
      }
    });
    process.stdin.on('end', () => app.quit());
    process.stdin.resume();
    const idleCancel = setInterval(() => {
      if (!busy && !stopped) {
        try { acknowledge(); } catch { app.exit(1); }
      }
    }, 100);
    idleCancel.unref();
  }
}).catch(error => {
  if (local) process.stderr.write(`NATIVE_LOCAL_FAILED ${error?.name || 'Error'}\n`);
  app.exit(1);
});
app.on('window-all-closed', () => app.quit());
process.on('SIGTERM', () => { stopped = true; app.exit(); });
