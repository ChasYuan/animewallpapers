// 原生宿主的协议／取消／导航边界；模拟Electron，不访问网站或桌面。
import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
import { mkdtempSync, chmodSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { setTimeout as wait } from 'node:timers/promises';

const host = fileURLToPath(new URL('../src-tauri/src/site_access/electron_host.cjs', import.meta.url));
const source = readFileSync(host, 'utf8');
const require = createRequire(import.meta.url);
async function probe(t, flags = [], argvFlags = []) {
  const root = mkdtempSync(join(tmpdir(), 'konachan-host-test-'));
  chmodSync(root, 0o700);
  writeFileSync(join(root, 'cancel-id'), Buffer.alloc(8), { mode: 0o600 });
  const intervals = [], timers = [];
  const proc = new EventEmitter();
  const diagnostics = [];
  proc.env = {};
  proc.argv = ['electron', ...argvFlags, host, root, 'site'];
  proc.getuid = () => process.getuid();
  proc.exit = code => { proc.exitCode = code; throw new Error('boot_exit'); };
  proc.stdin = new PassThrough();
  proc.stderr = { write(value) { diagnostics.push(value); } };
  let output = Buffer.alloc(0);
  proc.stdout = { write(data) { output = Buffer.concat([output, data]); } };
  const app = new EventEmitter();
  app.commandLine = { hasSwitch: flag => flags.includes(flag) };
  app.setPath = () => {};
  app.enableSandbox = () => { app.sandbox = true; };
  app.whenReady = () => Promise.resolve();
  app.quit = () => { proc.exitCode = 0; };
  app.exit = code => { proc.exitCode = code; };
  const state = { app, proc, mode: 'ready', navigations: [], executions: [], stops: 0,
    visible: true, hides: 0, shows: 0, diagnostics };
  class BrowserWindow extends EventEmitter {
    constructor(options) {
      super();
      state.preferences = options.webPreferences;
      state.visible = options.show !== false;
      const wc = new EventEmitter();
      this.webContents = wc;
      state.wc = wc;
      wc.url = '';
      wc.getURL = () => wc.url;
      wc.isLoadingMainFrame = () => state.loading ?? false;
      wc.stop = () => { state.stops++; };
      wc.setWindowOpenHandler = fn => { state.windowOpen = fn; };
      wc.executeJavaScriptInIsolatedWorld = async (world, scripts, gesture) => {
        state.executions.push({ world, scripts, gesture });
        if (state.mode === 'pending') return new Promise(resolve => { state.resolve = resolve; });
        return JSON.stringify({ kind: state.mode, html: state.mode === 'ready' ? '<li id="p1"></li>' : '' });
      };
    }
    loadURL(url) {
      this.webContents.url = url;
      this.webContents.emit('did-start-navigation', { isMainFrame: true });
      state.navigations.push(url);
      if (state.deferLoad) return new Promise((_resolve, reject) => { state.rejectLoad = reject; });
      if (state.loadError) return Promise.reject(state.loadError);
      return Promise.resolve();
    }
    hide() { state.visible = false; state.hides++; }
    show() { state.visible = true; state.shows++; }
    focus() {}
  }
  const session = new EventEmitter();
  session.setPermissionCheckHandler = fn => { state.permission = fn; };
  session.setPermissionRequestHandler = fn => { state.permissionRequest = fn; };
  session.webRequest = { onBeforeRequest(_filter, fn) { state.beforeRequest = fn; } };
  const electron = { app, BrowserWindow, Menu: { setApplicationMenu() {} }, session: {
    fromPartition(partition) { state.partition = partition; return session; },
  } };
  const context = { require: name => name === 'electron' ? electron : require(name),
    process: proc, __dirname: dirname(host), Buffer, URL,
    Date: class extends Date { static now() { return state.now ?? Date.now(); } },
    setTimeout(fn, ms) { const timer = setTimeout(fn, Math.min(ms, 10)); timers.push(timer); return timer; },
    clearTimeout,
    setInterval(fn, ms) { const timer = setInterval(fn, Math.min(ms, 10)); intervals.push(timer); return timer; } };
  t.after(() => {
    intervals.forEach(clearInterval);
    timers.forEach(clearTimeout);
    rmSync(root, { recursive: true, force: true });
  });
  try { vm.runInNewContext(source, context); } catch (error) { if (error.message !== 'boot_exit') throw error; }
  await wait(1);
  state.send = (request, partial = false) => {
    const json = Buffer.from(JSON.stringify(request));
    const prefix = Buffer.alloc(4); prefix.writeUInt32BE(json.length);
    if (partial) { proc.stdin.write(prefix.subarray(0, 2)); proc.stdin.write(Buffer.concat([prefix.subarray(2), json])); }
    else proc.stdin.write(Buffer.concat([prefix, json]));
  };
  state.frames = () => {
    const frames = []; let offset = 0;
    while (offset + 4 <= output.length) {
      const length = output.readUInt32BE(offset); offset += 4;
      const header = JSON.parse(output.subarray(offset, offset + length)); offset += length;
      const body = output.subarray(offset, offset + header.bytes); offset += header.bytes;
      frames.push({ ...header, body: body.toString() });
    }
    return frames;
  };
  state.cancel = id => { const bytes = Buffer.alloc(8); bytes.writeBigUInt64LE(BigInt(id)); writeFileSync(join(root, 'cancel-id'), bytes); };
  return state;
}

test('随包的disable-setuid-sandbox开关不改变会话参数且渲染沙箱仍开启', async t => {
  const p = await probe(t, ['disable-setuid-sandbox'], ['--disable-setuid-sandbox']);
  p.send({ id: 1, url: 'https://konachan.com/post?page=1&limit=24' });
  await wait(20);
  assert.equal(p.frames()[0].id, 1);
  assert.equal(p.app.sandbox, true);
  assert.equal(p.preferences.sandbox, true);
  assert.equal(p.preferences.nodeIntegration, false);
});

test('原生接口返回有界关联帧，沙箱与无页面IPC配置保持开启', async t => {
  const p = await probe(t);
  p.send({ id: 1, url: 'https://konachan.com/post?page=1&limit=24' }, true);
  await wait(20);
  assert.equal(p.frames()[0].id, 1);
  assert.equal(p.frames()[0].body, '<li id="p1"></li>');
  assert.equal(p.app.sandbox, true);
  assert.equal(p.preferences.nodeIntegration, false);
  assert.equal(p.preferences.sandbox, true);
  assert.equal(p.preferences.contextIsolation, true);
  assert.equal(p.preferences.devTools, false);
  assert.equal(p.preferences.preload, undefined);
  assert.ok(!p.partition.startsWith('persist:'));
  assert.equal(p.permission(), false);
  assert.equal(p.windowOpen().action, 'deny');
  assert.equal(p.executions[0].world, 1001);
  assert.equal(p.executions[0].gesture, false);
  assert.equal(p.visible, false);
  assert.equal(p.proc.exitCode, undefined);
});

test('挑战等待可取消，下一页沿用宿主且取消回执不重复', async t => {
  const p = await probe(t);
  p.mode = 'challenge';
  p.send({ id: 1, url: 'https://konachan.com/post?page=1' });
  await wait(20);
  assert.equal(p.frames().length, 0);
  p.cancel(1);
  await wait(30);
  assert.equal(p.frames().length, 1);
  assert.equal(p.frames()[0].error, 'cancelled');
  p.mode = 'ready';
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  await wait(20);
  assert.equal(p.frames().length, 2);
  assert.equal(p.frames()[1].id, 2);
  assert.equal(p.frames()[1].error, null);
});

test('读取途中导航后丢弃旧快照', async t => {
  const p = await probe(t);
  p.mode = 'pending';
  p.send({ id: 1, url: 'https://konachan.com/post?page=1' });
  await wait(5);
  p.wc.url = 'https://konachan.com/post?page=2';
  p.wc.emit('did-start-navigation', { isMainFrame: true });
  p.resolve(JSON.stringify({ kind: 'ready', html: 'stale' }));
  await wait(5);
  p.cancel(1);
  await wait(30);
  assert.equal(p.frames().length, 1);
  assert.equal(p.frames()[0].error, 'cancelled');
});

test('远端URL、重复代次和超大命令拒绝导航', async t => {
  for (const request of [{ id: 1, url: 'https://evil.test/post' },
    { id: 2, url: 'https://konachan.com/post' }, { id: 1, url: 'https://user:secret@konachan.com/post' }]) {
    const p = await probe(t);
    p.send(request);
    await wait(1);
    assert.equal(p.proc.exitCode, 1);
    assert.equal(p.navigations.length, 0);
  }
  const p = await probe(t);
  const prefix = Buffer.alloc(4); prefix.writeUInt32BE(8193);
  p.proc.stdin.write(prefix);
  assert.equal(p.proc.exitCode, 1);
});

test('调试／自动化／无沙箱标志在初始化前拒绝', async t => {
  for (const flag of ['remote-debugging-pipe', 'remote-debugging-port', 'no-sandbox', 'enable-automation']) {
    const p = await probe(t, [flag]);
    assert.equal(p.proc.exitCode, 1);
    assert.equal(p.wc, undefined);
  }
});

test('正常回复后的迟到取消只补一个确认，下一请求不串帧', async t => {
  const p = await probe(t);
  p.send({ id: 1, url: 'https://konachan.com/post?page=1' });
  await wait(20);
  p.cancel(1);
  await wait(30);
  assert.equal(p.frames().length, 2);
  assert.equal(p.frames()[0].error, null);
  assert.equal(p.frames()[1].error, 'cancelled');
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  await wait(20);
  assert.equal(p.frames().length, 3);
  assert.equal(p.frames()[2].id, 2);
});

test('提取超限和结构错误不会返回正常空结果', async t => {
  for (const [kind, error] of [['limit', 'file_limit'], ['layout', 'html'], ['unknown', 'protocol']]) {
    const p = await probe(t);
    p.mode = kind;
    p.send({ id: 1, url: 'https://konachan.com/post' });
    await wait(20);
    assert.equal(p.frames()[0].error, error);
    assert.equal(p.frames()[0].bytes, 0);
  }
});

test('同一挑战文档反复观测不算循环，三个不同主文档才暂停', async t => {
  const p = await probe(t);
  p.mode = 'challenge';
  p.send({ id: 1, url: 'https://konachan.com/post' });
  await wait(35);
  assert.equal(p.frames().length, 0);
  for (let i = 0; i < 2; i++) {
    p.wc.emit('did-start-navigation', { isMainFrame: true });
    await wait(20);
  }
  assert.equal(p.frames().length, 1);
  assert.equal(p.frames()[0].error, 'challenge');
  let cancelled;
  p.beforeRequest({ url: 'https://challenges.cloudflare.com/test' }, result => { cancelled = result.cancel; });
  assert.equal(cancelled, true);
  let blocked = false;
  p.wc.emit('will-navigate', { url: 'https://konachan.com/post', preventDefault() { blocked = true; } });
  assert.equal(blocked, true);
  await wait(20);
  assert.equal(p.navigations.length, 1);
  p.mode = 'ready';
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  await wait(20);
  assert.equal(p.frames()[1].id, 2);
  assert.equal(p.frames()[1].error, null);
  p.beforeRequest({ url: 'https://konachan.com/post' }, result => { cancelled = result.cancel; });
  assert.equal(cancelled, false);
  assert.equal(p.proc.exitCode, undefined);
});

test('未观察到挑战的等待超时分类为load_timeout，重试复用宿主', async t => {
  const p = await probe(t);
  p.proc.env.ANIMEWALLPAPER_KONACHAN_TRACE = '1';
  p.loading = true;
  p.now = 0;
  p.send({ id: 1, url: 'https://konachan.com/post' });
  p.now = 300001;
  await wait(25);
  assert.equal(p.frames()[0].error, 'load_timeout');
  assert.deepEqual(JSON.parse(p.diagnostics[0].replace('NATIVE_WAIT_STATE ', '')),
    {loading:true,allowed:true,target_matches:true,challenge_documents:0});
  assert.ok(!p.diagnostics.join('').includes('https://'));
  p.loading = false;
  p.send({ id: 2, url: 'https://konachan.com/post' });
  await wait(20);
  assert.equal(p.frames()[1].error, null);
});

test('单页挑战等待到期暂停，不把它当作新会话', async t => {
  const p = await probe(t);
  p.mode = 'challenge';
  p.now = 0;
  p.send({ id: 1, url: 'https://konachan.com/post' });
  await wait(15);
  p.now = 300001;
  await wait(20);
  assert.equal(p.frames()[0].error, 'challenge');
  assert.equal(p.proc.exitCode, undefined);
});

test('主加载网络失败及时暂停，不把失败前的DOM当成功', async t => {
  const p = await probe(t);
  p.loadError = { errno: -105 };
  p.send({ id: 1, url: 'https://konachan.com/post' });
  await wait(20);
  assert.equal(p.frames().length, 1);
  assert.equal(p.frames()[0].error, 'network');
  assert.equal(p.frames()[0].bytes, 0);
  p.loadError = null;
  p.send({ id: 2, url: 'https://konachan.com/post' });
  await wait(20);
  assert.equal(p.frames()[1].error, null);
});

test('HTTP错误页和取消不冒充网络失败，子框架导航不累计主文档挑战', async t => {
  for (const errno of [-3, -379]) {
    const p = await probe(t);
    p.loadError = { errno };
    p.mode = 'challenge';
    p.send({ id: 1, url: 'https://konachan.com/post' });
    await wait(15);
    for (let i = 0; i < 3; i++) p.wc.emit('did-start-navigation', { isMainFrame: false });
    for (let i = 0; i < 3; i++) p.wc.emit('did-start-navigation', { isMainFrame: true, isSameDocument: true });
    await wait(20);
    assert.equal(p.frames().length, 0);
    p.cancel(1);
    await wait(20);
    assert.equal(p.frames()[0].error, 'cancelled');
  }
});

test('旧请求迟到的加载失败不能暂停后续搜索', async t => {
  const p = await probe(t);
  p.mode = 'challenge'; p.deferLoad = true;
  p.send({ id: 1, url: 'https://konachan.com/post' });
  await wait(15);
  const rejectOld = p.rejectLoad;
  p.cancel(1);
  await wait(20);
  p.deferLoad = false; p.mode = 'ready';
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  rejectOld({ errno: -105 });
  await wait(20);
  assert.deepEqual(p.frames().map(row => row.error), ['cancelled', null]);
});

test('旧取消跨过新请求时只确认旧代次，不暂停新页面', async t => {
  const p = await probe(t);
  p.send({ id: 1, url: 'https://konachan.com/post?page=1' });
  await wait(20);
  p.cancel(1);
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  await wait(25);
  assert.deepEqual(p.frames().map(row => [row.id, row.error]), [[1, null], [2, null], [1, 'cancelled']]);
  let cancelled;
  p.beforeRequest({ url: 'https://konachan.com/post' }, result => { cancelled = result.cancel; });
  assert.equal(cancelled, false);
});

test('成功收起后仍复用网页，挑战恢复可见，通过后再次收起', async t => {
  const p = await probe(t);
  const contents = p.wc, partition = p.partition;
  p.send({ id: 1, url: 'https://konachan.com/post?page=1' });
  await wait(20);
  assert.equal(p.visible, false);
  assert.equal(p.hides, 1);
  p.mode = 'challenge';
  p.send({ id: 2, url: 'https://konachan.com/post?page=2' });
  await wait(20);
  assert.equal(p.visible, true);
  assert.equal(p.shows, 1);
  assert.equal(p.frames().length, 1);
  p.mode = 'ready';
  await wait(20);
  assert.equal(p.visible, false);
  assert.equal(p.hides, 2);
  assert.equal(p.frames()[1].id, 2);
  assert.equal(p.wc, contents);
  assert.equal(p.partition, partition);
  assert.equal(p.proc.exitCode, undefined);
});

test('初始窗口不显示，首次挑战显示，验证通过后收起', async t => {
  const p = await probe(t);
  assert.equal(p.visible, false);
  assert.equal(p.shows, 0);
  p.mode = 'challenge';
  p.send({ id: 1, url: 'https://konachan.com/post' });
  await wait(20);
  assert.equal(p.visible, true);
  assert.equal(p.shows, 1);
  assert.equal(p.frames().length, 0);
  p.mode = 'ready';
  await wait(20);
  assert.equal(p.visible, false);
  assert.equal(p.frames()[0].error, null);
  assert.equal(p.proc.exitCode, undefined);
});
