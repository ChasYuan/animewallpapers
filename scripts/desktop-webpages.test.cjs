const { test } = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { setTimeout: delay } = require('node:timers/promises');
const { WebpageRoles, validClearRequest } = require('../desktop/webpages.cjs');
const { SessionProfiles } = require('../desktop/session-profiles.cjs');
const { SessionLifecycle } = require('../desktop/session-lifecycle.cjs');
const fs = require('node:fs/promises');
const { join } = require('node:path');
const { tmpdir } = require('node:os');
const clearTarget = (rid, site='konachan', generation=1) => ({rid,site,generation,
  url:`https://${site==='konachan'?'konachan.com':'yande.re'}/user/logout`});
test('仅固定清理请求通过，站点／代次／请求号／用途／字段严格校验',()=>{
  for(const site of ['yandere','konachan'])assert.equal(validClearRequest(clearTarget(1,site)),true);
  const request=clearTarget(1);
  for(const bad of [null,{}, {...request,generation:0},{...request,rid:0},{...request,site:'other'},
    {...request,generation:9007199254740992},{...request,url:request.url+'?x=1'},
    {...request,purpose:'restore'},{...request,vote:{}},{...request,script:'arbitrary'}])assert.equal(validClearRequest(bad),false);
});
async function until(predicate) {
  for(let i=0;i<100;i++){if(predicate())return;await delay(2);}
  throw new Error('测试状态未到达');
}
function harness(t, {timeout = 1000, lifecycle, profile, security = {mode:'memory'}, isolatedApi = true, onApiReady} = {}) {
  const sessions = new Map(), windows = [], loads = [];
  class Window extends EventEmitter {
    constructor(options) {
      super(); this.options = options; this.visible = options.show; this.destroyed = false;
      const wc = this.webContents = new EventEmitter();
      wc.session = options.webPreferences.session;
      wc.url = ''; wc.loading = false; wc.stops = 0;
      wc.getURL = () => wc.url; wc.isLoadingMainFrame = () => wc.loading;
      wc.stop = () => wc.stops++;
      wc.setWindowOpenHandler = fn => this.popup = fn;
      wc.executeJavaScriptInIsolatedWorld = () => assert.fail('不得执行DOM脚本');
      windows.push(this);
    }
    async loadURL(url) { this.webContents.url = url; loads.push(url); this.webContents.emit('did-start-navigation', {isMainFrame:true,isSameDocument:false}); }
    hide() { this.visible = false; } show() { this.visible = true; } focus() {}
    isDestroyed() { return this.destroyed; }
    destroy() { if (!this.destroyed) { this.destroyed = true; this.emit('closed'); } }
  }
  const session = { fromPath(path, options) { return this.create(path, options, path); },
    fromPartition(partition, options) {
    assert.equal(options.cache, false); assert.equal(partition.startsWith('persist:'), false);
    return this.create(partition, options, null);
  }, create(partition, options, storagePath) {
    assert.equal(options.cache, false);
    if (!sessions.has(partition)) {
      const value = new EventEmitter();
      value.storagePath = storagePath;
      value.closeAllConnections = async () => {};
      value.clearStorageData = async () => {};
      value.clearCache = async () => {};
      value.flushStorageData = () => {};
      value.cookies = {flushStore:async()=>{}};
      value.setPermissionCheckHandler = fn => value.permission = fn;
      value.setPermissionRequestHandler = fn => value.requestPermission = fn;
      value.webRequest = { onBeforeRequest: (_filter, fn) => value.before = fn };
      sessions.set(partition, value);
    }
    return sessions.get(partition);
  } };
  const profiles = new SessionProfiles({session, profile, security});
  const roles = new WebpageRoles({BrowserWindow:Window,session,profiles,lifecycle,timeout,isolatedApi,onApiReady});
  t.after(() => roles.close());
  return {roles, windows, sessions, loads, profiles};
}
test('验证完成只读核验一次固定API后通知刷新，已有Session保留',async t=>{
  const events = [], h = harness(t,{onApiReady:site=>events.push(site)});
  const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
  let reads=0;
  h.roles.api.read=async request=>{
    assert.equal(request.url,API_AUTHORIZATION_URL);assert.equal(request.site,'konachan');
    reads++;return {kind:'ready',body:'[{"id":410447}]'};
  };
  h.roles.prepareApi({site:'konachan',action:'open'});
  const role=h.roles.role('konachan'), win=role.window, isolated=win.webContents.session;
  win.webContents.loading=true;
  win.webContents.emit('did-finish-load');await delay(2);assert.equal(reads,0);
  win.webContents.loading=false;
  win.webContents.emit('did-stop-loading');await until(()=>events.length===1);
  assert.deepEqual(events,['konachan']);assert.equal(win.visible,false);
  assert.equal(role.window.webContents.session,isolated);
  win.webContents.emit('did-finish-load');await delay(5);assert.equal(reads,1);
});
test('挑战、无效正文与迟到核验不能自动恢复或循环重试',async t=>{
  for (const body of ['', '{}', '[{"id":0}]']) {
    const events=[],h=harness(t,{onApiReady:site=>events.push(site)});
    let reads=0;
    h.roles.api.read=async()=>{reads++;return {kind:'ready',body};};
    h.roles.prepareApi({site:'konachan',action:'open'});
    const win=h.roles.role('konachan').window;
    win.webContents.emit('did-finish-load');await delay(5);
    win.webContents.emit('did-finish-load');await delay(5);
    assert.equal(reads,1);assert.deepEqual(events,[]);assert.equal(win.visible,true);
  }
  const events=[],h=harness(t,{onApiReady:site=>events.push(site)});
  let finish;
  h.roles.api.read=()=>new Promise(resolve=>{finish=resolve;});
  h.roles.prepareApi({site:'konachan',action:'open'});
  const win=h.roles.role('konachan').window;
  win.webContents.emit('did-finish-load');
  h.roles.closeWindow({site:'konachan'});finish({kind:'ready',body:'[]'});await delay(5);
  assert.deepEqual(events,[]);
});
test('挑战核验只由新文档完成触发且次数有界，不后台轮询',async t=>{
  const h=harness(t);let reads=0;
  h.roles.api.read=async()=>{reads++;return {kind:'challenge',body:''};};
  h.roles.prepareApi({site:'konachan',action:'open'});
  const role=h.roles.role('konachan'),win=role.window;
  for(let i=0;i<6;i++) {
    win.webContents.emit('did-start-navigation',{isMainFrame:true,isSameDocument:false});
    win.webContents.emit('did-finish-load');await delay(2);
  }
  assert.equal(reads,4);assert.equal(win.visible,true);
  win.webContents.emit('did-finish-load');await delay(5);assert.equal(reads,4);
});
test('需要验证时加载前即显示窗口，成功核验通知刷新',async t=>{
  const events=[],h=harness(t,{onApiReady:site=>events.push(site)});
  h.roles.prepareApi({site:'konachan',action:'open'});
  const role=h.roles.role('konachan'),win=role.window;
  assert.equal(win.visible,true);
  h.roles.api.read=async()=>({kind:'challenge',body:''});
  win.webContents.emit('did-stop-loading');await until(()=>win.visible);
  assert.deepEqual(events,[]);
  h.roles.api.read=async()=>({kind:'ready',body:'[{"id":42}]'});
  win.webContents.emit('did-start-navigation',{isMainFrame:true,isSameDocument:false});
  win.webContents.emit('did-stop-loading');await until(()=>events.length===1);
  assert.equal(win.visible,false);
});
test('API模式拒绝双站业务HTML与DOM写入，不建窗、不排队，仅保留有代次的本站清理',async t=>{
  for(const isolatedApi of [true,false]) {
  const h=harness(t,{isolatedApi});
  for(const site of ['yandere','konachan']) {
    const origin=site==='yandere'?'https://yande.re':'https://konachan.com';
    const requests=[
      {url:origin+'/post?page=1&limit=1'},
      {url:origin+'/post/show/42'},
      {url:origin+'/tag?name=tat*&limit=8&order=count'},
      {url:origin+'/user?name=fixture'},
      {url:origin+'/user/home',generation:1},
      {url:origin+'/user/home',purpose:'identity'},
      {url:origin+'/user/home',purpose:'restore',generation:1},
      {url:origin+'/post/show/42',vote:{postId:42,baseVote:0,targetVote:3}},
      {url:origin+'/user/logout'},
      {url:origin+'/user/logout',generation:0},
      {url:origin+'/user/logout',generation:1,extra:true},
    ];
    for(const request of requests)assert.deepEqual(await h.roles.read({rid:1,site,...request}),{kind:'protocol',html:''});
  }
  assert.equal(h.roles.roles.size,0);assert.equal(h.roles.requests.size,0);
  assert.deepEqual(h.loads,[]);assert.equal(h.windows.length,0);
  h.roles.prepareAccount('konachan',1,'logout');
  assert.equal((await h.roles.read({rid:2,site:'konachan',generation:1,url:'https://konachan.com/user/logout'})).kind,'ready');
  assert.deepEqual(h.loads,[]);assert.equal(h.windows.length,0);
}
});
test('API验证只打开固定官网地址，显式恢复暂停，导航取消迟到结果且不清Session',async t=>{
  const h=harness(t,{isolatedApi:true});
  const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
  h.roles.api.paused.set('konachan','challenge');
  assert.equal(h.roles.prepareApi({site:'konachan',action:'open'}),null);
  const win=h.roles.role('konachan').window,isolated=win.webContents.session;
  assert.deepEqual(h.loads,[API_AUTHORIZATION_URL]);assert.equal(win.visible,true);
  assert.equal(h.roles.api.paused.has('konachan'),true,'打开验证不自动重发');
  h.roles.prepareApi({site:'konachan',action:'resume'});assert.equal(win.visible,false);
  assert.equal(h.roles.api.paused.has('konachan'),false);
  h.roles.prepareApi({site:'konachan',action:'open'});
  assert.deepEqual(h.loads,[API_AUTHORIZATION_URL,API_AUTHORIZATION_URL]);
  h.roles.role('konachan').clearing=true;
  assert.throws(()=>h.roles.prepareApi({site:'konachan',action:'open'}),error=>error.code==='busy');
  h.roles.role('konachan').clearing=false;
  for(const args of [{site:'yandere',action:'open'},{site:'konachan',action:'open',url:'https://evil.invalid'},
    {site:'konachan',action:'other'},null])assert.throws(()=>h.roles.prepareApi(args),error=>error.code==='invalid_input');
  let resolve;
  win.webContents.executeJavaScriptInIsolatedWorld=(_world,scripts)=>scripts[0].code.includes('"operation":"cancel"')
    ?Promise.resolve({kind:'cancelled',body:''}):new Promise(done=>{resolve=done;});
  const pending=h.roles.api.read({rid:1,site:'konachan',url:API_AUTHORIZATION_URL});
  win.webContents.emit('did-start-navigation',{isMainFrame:true,isSameDocument:false});
  assert.equal((await pending).kind,'cancelled');
  resolve({kind:'ready',body:'[]'});await delay(0);
  assert.equal(h.roles.api.requests.size,0);assert.equal(h.profiles.get('konachan'),isolated);
});
test('验证窗口保留沙箱／权限边界，关闭不清Session、另一站独立且可重开',async t=>{
  const h=harness(t);
  h.roles.prepareApi({site:'konachan',action:'open'});
  const win=h.windows[0],session=win.webContents.session;
  const other=h.roles.browser(h.roles.role('yandere'));
  const prefs=win.options.webPreferences;
  assert.equal(prefs.sandbox,true);assert.equal(prefs.contextIsolation,true);assert.equal(prefs.nodeIntegration,false);
  assert.equal(prefs.nodeIntegrationInSubFrames,false);assert.equal(prefs.nodeIntegrationInWorker,false);
  assert.equal(prefs.preload,undefined);assert.equal(prefs.webSecurity,true);
  assert.notEqual(other.webContents.session,session);
  assert.deepEqual(win.popup(),{action:'deny'});assert.equal(session.permission(),false);
  session.requestPermission(null,'clipboard-read',value=>assert.equal(value,false));
  let denied=false;session.emit('will-download',{preventDefault:()=>denied=true});assert.equal(denied,true);
  for(const [url,resourceType,cancel] of [
    ['https://delivery.2d.net.co/www/delivery/afr.php','subFrame',true],
    ['https://delivery.2d.net.co/www/delivery/afr.php','image',false],
    ['https://konachan.com/cdn-cgi/challenge-platform/test','subFrame',false],
    ['https://unrelated.invalid/frame','subFrame',false],
  ])session.before({url,resourceType},result=>assert.equal(result.cancel,cancel));
  const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
  for(const url of ['https://evil.invalid/','file:///tmp/test',API_AUTHORIZATION_URL]){
    let prevented=false;win.webContents.emit('will-navigate',{url,preventDefault:()=>prevented=true});
    assert.equal(prevented,url!==API_AUTHORIZATION_URL);
  }
  assert.equal(h.roles.closeWindow({site:'konachan'}),null);assert.equal(win.destroyed,true);
  assert.equal(other.destroyed,false);assert.equal(h.profiles.get('konachan'),session);
  h.roles.prepareApi({site:'konachan',action:'open'});
  assert.notEqual(h.roles.role('konachan').window,win);assert.equal(h.roles.role('konachan').window.webContents.session,session);
});
test('清理串行、取消只影响本站，失败保持阻断，显式重试不清另一站',async t=>{
  const h=harness(t);let release,clears=0;
  const own=h.profiles.get('konachan'),other=h.profiles.get('yandere');
  own.clearStorageData=()=>new Promise(done=>{release=()=>{clears++;done();};});
  other.clearStorageData=()=>assert.fail('不能清另一站');
  h.roles.prepareAccount('konachan',1,'logout');
  const request=clearTarget(1),pending=h.roles.read(request);await until(()=>release);
  assert.equal((await h.roles.read(clearTarget(2))).kind,'busy');
  assert.throws(()=>h.roles.prepareApi({site:'konachan',action:'open'}),{code:'busy'});
  h.roles.cancel({...request,site:'yandere'});assert.equal(h.roles.requests.get(1).controller.signal.aborted,false);
  h.roles.cancel(request);assert.equal(h.roles.requests.get(1).controller.signal.aborted,true);
  release();assert.equal((await pending).kind,'cancelled');assert.equal(clears,1);
  own.clearStorageData=async()=>{throw new Error('synthetic storage failure');};
  assert.equal((await h.roles.read(clearTarget(3))).kind,'protocol');
  assert.equal(h.roles.role('konachan').blocked,true);
  assert.throws(()=>h.roles.prepareApi({site:'konachan',action:'open'}),{code:'busy'});
  own.clearStorageData=async()=>{};
  assert.equal((await h.roles.read(clearTarget(4))).kind,'ready');
  h.roles.prepareApi({site:'konachan',action:'open'});assert.equal(h.windows.length,1);
  assert.equal(h.profiles.get('yandere'),other);
});
test('清理等待超时前已持久撤权，重开仍阻断，完成后不恢复旧账号',async t=>{
  const root=await fs.mkdtemp(join(tmpdir(),'api-host-revoke-'));t.after(()=>fs.rm(root,{recursive:true,force:true}));
  const directory=join(root,'state'),lifecycle=await SessionLifecycle.open(directory);
  await lifecycle.remember('konachan',7);await lifecycle.remember('yandere',8);
  const h=harness(t,{lifecycle,timeout:30});let release,cleared=0;
  h.roles.prepareAccount('konachan',1,'logout');
  h.roles.role('konachan').tail=new Promise(done=>release=done);
  h.profiles.get('konachan').clearStorageData=async()=>{cleared++;};
  const pending=h.roles.read(clearTarget(1)),cleanup=h.roles.role('konachan').tail;
  try{
    assert.equal((await pending).kind,'timeout');
    const restored=await SessionLifecycle.open(directory);
    assert.equal(restored.expected('konachan'),undefined);assert.equal(restored.blocked('konachan'),true);
    assert.equal(restored.expected('yandere'),8);assert.equal(cleared,0);
    const reopened=harness(t,{lifecycle:restored});
    assert.throws(()=>reopened.roles.prepareApi({site:'konachan',action:'open'}),{code:'busy'});
  }finally{release();await cleanup;}
  const restored=await SessionLifecycle.open(directory);
  assert.equal(cleared,1);assert.equal(restored.blocked('konachan'),false);
  assert.equal(restored.expected('konachan'),undefined);assert.equal(restored.expected('yandere'),8);
});
test('撤权落盘或完成落盘失败均保持阻断，关闭窗口不冒作退出',async t=>{
  let started=0,finished=0,failStart=true,cleared=0;
  const lifecycle={blocked:()=>false,revoke:async()=>{started++;if(failStart)throw new Error('disk_full');},
    cleaned:async()=>{finished++;throw new Error('fsync_failed');}};
  const h=harness(t,{lifecycle});h.roles.prepareApi({site:'konachan',action:'open'});
  h.roles.prepareAccount('konachan',1,'logout');
  h.roles.closeWindow({site:'konachan'});assert.equal(started,0);
  h.profiles.get('konachan').clearStorageData=async()=>{cleared++;};
  assert.equal((await h.roles.read(clearTarget(1))).kind,'protocol');assert.equal(cleared,0);
  failStart=false;assert.equal((await h.roles.read(clearTarget(2))).kind,'protocol');
  assert.equal(cleared,1);assert.equal(finished,1);
  assert.throws(()=>h.roles.prepareApi({site:'konachan',action:'open'}),{code:'busy'});
});
test('清理期间账号代次变化拒绝迟到切换，当前代次显式重试可恢复',async t=>{
  const h=harness(t);let release;
  const own=h.profiles.get('konachan');own.clearStorageData=()=>new Promise(done=>release=done);
  h.roles.prepareAccount('konachan',2,'logout');
  const pending=h.roles.read(clearTarget(1,'konachan',2));await until(()=>release);
  h.roles.prepareAccount('konachan',3,'logout');release();
  assert.equal((await pending).kind,'protocol');assert.equal(h.roles.role('konachan').blocked,true);
  assert.equal((await h.roles.read(clearTarget(2,'konachan',2))).kind,'cancelled');
  own.clearStorageData=async()=>{};
  assert.equal((await h.roles.read(clearTarget(3,'konachan',3))).kind,'ready');
});
test('外部撤权立即阻断已有窗口的API读取，另一站保留且显式清理后才能恢复',async t=>{
  const blocked=new Set();
  const lifecycle={blocked:site=>blocked.has(site),revoke:async site=>blocked.add(site),cleaned:async site=>blocked.delete(site)};
  const h=harness(t,{lifecycle});h.roles.prepareApi({site:'konachan',action:'open'});
  const other=h.roles.browser(h.roles.role('yandere'));
  blocked.add('konachan');
  assert.throws(()=>h.roles.prepareApi({site:'konachan',action:'resume'}),{code:'busy'});
  assert.equal((await h.roles.api.read({rid:1,site:'konachan',url:'https://konachan.com/post.json?page=1&limit=1'})).kind,'busy');
  assert.equal(other.destroyed,false);
  h.roles.prepareAccount('konachan',1,'logout');
  assert.equal((await h.roles.read(clearTarget(2))).kind,'ready');
  h.roles.prepareApi({site:'konachan',action:'open'});assert.equal(blocked.has('konachan'),false);
});

test('已有Session真正返回挑战或带暂停状态切站时自动开窗，正常API无需开窗',async t=>{
  const events=[],h=harness(t,{onApiReady:site=>events.push(site)});
  const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
  const win=h.roles.browser(h.roles.role('konachan'));
  win.webContents.url=API_AUTHORIZATION_URL;
  let result='ready';
  h.roles.api.transport.read=async()=>({kind:result,body:result==='ready'?'[{"id":42}]':''});
  const read=rid=>h.roles.api.read({rid,site:'konachan',url:API_AUTHORIZATION_URL});
  assert.equal((await read(1)).kind,'ready');await delay(5);assert.equal(win.visible,false);assert.equal(h.loads.length,0);
  result='challenge';assert.equal((await read(2)).kind,'challenge');await until(()=>win.visible);
  assert.equal(h.loads.length,1);
  await read(3);await delay(5);assert.equal(h.loads.length,1,'验证中不重复导航');
  result='ready';win.webContents.emit('did-stop-loading');await until(()=>events.length===1);
  assert.equal(win.visible,false);assert.equal((await read(4)).kind,'ready');
  h.roles.api.paused.set('konachan','challenge');h.roles.closeWindow({site:'konachan'});
  assert.equal((await read(5)).kind,'challenge');await until(()=>h.roles.role('konachan').window?.visible);
  assert.equal(h.loads.length,2);
});
