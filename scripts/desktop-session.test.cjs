const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const { join, resolve } = require('node:path');
const { tmpdir } = require('node:os');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { SessionLifecycle } = require('../desktop/session-lifecycle.cjs');
const { AccountRecovery } = require('../desktop/account-recovery.cjs');
const { SessionProfiles } = require('../desktop/session-profiles.cjs');
const { prepareWindowState, windowOptions } = require('../desktop/window-state.cjs');
const isWin = process.platform === 'win32';

test('窗口首次保持屏幕比例和半屏面积，恢复尺寸适配缩屏与高DPI逻辑尺寸', () => {
  const display = { id: 1, bounds: {x:0,y:0,width:1920,height:1080}, workArea:{x:0,y:0,width:1920,height:1040} };
  assert.deepEqual(windowOptions(display, null), {width:1358,height:764,minWidth:400,minHeight:400,x:281,y:138});
  assert.deepEqual(windowOptions(display, {width:3000,height:2000}), {width:1920,height:1040,minWidth:400,minHeight:400,x:0,y:0});
  const portrait = windowOptions({bounds:{width:1080,height:1920},workArea:{x:1920,y:0,width:1080,height:1880}},null);
  assert.equal(portrait.width,764); assert.equal(portrait.height,1358); assert.equal(portrait.x,2078);
});

test('窗口尺寸关闭后原子保存，重开恢复；最大化不覆盖普通尺寸，坏记录及拔屏回退', async () => {
  const {EventEmitter} = require('node:events');
  const directory = await fs.mkdtemp(join(tmpdir(), 'wallpaper-window-'));
  try {
    const display = {id:2,bounds:{x:1920,y:0,width:1920,height:1080},workArea:{x:1920,y:0,width:1920,height:1040}};
    const screen = {getAllDisplays:()=>[display],getPrimaryDisplay:()=>display,
      getCursorScreenPoint:()=>assert.fail('Wayland不读取全局鼠标坐标'),getDisplayMatching:()=>display};
    const profile = {path:directory,verify(){}};
    const open = () => prepareWindowState({screen,profile,wayland:true,warn:()=>{}});
    assert.equal(open().options.width,1358);
    const window = new EventEmitter(); let maximized = false;
    Object.assign(window, {isDestroyed:()=>false,isMinimized:()=>false,isFullScreen:()=>false,
      isMaximized:()=>maximized,getNormalBounds:()=>({x:2000,y:100,width:880,height:620}),maximize:()=>{maximized=true;}});
    open().attach(window);
    window.emit('resize'); window.emit('close'); window.emit('closed');
    assert.equal(open().options.width,880); assert.equal(open().options.height,620);
    maximized=true; window.emit('close');
    maximized=false; open().attach(window); assert.equal(maximized,true);
    assert.equal(open().options.width,880);
    const record = join(directory,'window-state.json');
    const saved = JSON.parse(await fs.readFile(record,'utf8')); saved.displayId=99;
    await fs.writeFile(record,JSON.stringify(saved)); assert.equal(open().options.x,2440);
    const extension = { sidebar: { width: 360 } };
    await fs.writeFile(record, JSON.stringify({ ...saved, width: 1200, ...extension }));
    window.emit('close');
    assert.deepEqual(JSON.parse(await fs.readFile(record, 'utf8')), { ...saved, width: 880, displayId: 2, ...extension });
    for (const protectedRecord of [JSON.stringify({ v: 2, width: 1200, ...extension }), 'x'.repeat(4097)]) {
      await fs.writeFile(record, protectedRecord);
      assert.equal(open().options.width, 1358);
      window.emit('close');
      assert.equal(await fs.readFile(record, 'utf8'), protectedRecord);
    }
    for (const data of ['{', JSON.stringify({...saved,width:-1}), JSON.stringify({...saved,height:1e9})]) {
      await fs.writeFile(record,data); assert.equal(open().options.width,1358);
    }
    assert.deepEqual(await fs.readdir(directory), ['window-state.json']);
    window.emit('closed');
  } finally { await fs.rm(directory,{recursive:true,force:true}); }
});

test('API地址人工验证只开放固定K单条路由，普通窗口不继承许可', async () => {
  const {EventEmitter}=require('node:events');
  const {createBrowser, API_AUTHORIZATION_URL}=require('../desktop/browser-role.cjs');
  const isolated=storageSession(null);
  class Window extends EventEmitter {
    constructor(options){super();this.webContents=new EventEmitter();this.webContents.session=options.webPreferences.session;
      this.webContents.setWindowOpenHandler=()=>{};this.webContents.getURL=()=>API_AUTHORIZATION_URL;
      this.webContents.executeJavaScriptInIsolatedWorld=()=>assert.fail('API页面不得读取DOM');}
  }
  let paused=false;
  const options={BrowserWindow:Window,sessionForSite:()=>isolated,site:'konachan',partition:'api-boundary-test',
    paused:()=>paused,onNavigation(){},onGone(){},onClosed(){}};
  for(const enabled of [false,true]) {
    const win=createBrowser({...options,apiAuthorization:enabled});
    for(const eventName of ['will-navigate','will-redirect']) {
      for(const url of [API_AUTHORIZATION_URL,API_AUTHORIZATION_URL+'&tags=blue',
        API_AUTHORIZATION_URL.replace('limit=1','limit=2'),API_AUTHORIZATION_URL+'#x',
        API_AUTHORIZATION_URL.replace('konachan.com','yande.re'),'https://konachan.com/tag.json?name=bl*']) {
        let denied=false;
        win.webContents.emit(eventName,{url,preventDefault(){denied=true;}});
        assert.equal(denied,!(enabled&&url===API_AUTHORIZATION_URL));
      }
    }
    paused=true;let denied=false;
    win.webContents.emit('will-navigate',{url:API_AUTHORIZATION_URL,preventDefault(){denied=true;}});
    assert.equal(denied,true);paused=false;
  }
  for(const change of [{site:'yandere'},{local:true},{apiAuthorization:'true'}])
    assert.throws(()=>createBrowser({...options,apiAuthorization:true,...change}),/invalid_role/);
});

test('K人工API对照诊断只请求一次，挑战停止且不读取页面／身份或泄露错误正文', async () => {
  const vm=require('node:vm'),fsSync=require('node:fs'),{EventEmitter}=require('node:events');
  const source=fsSync.readFileSync(join(__dirname,'konachan-session-api-probe.cjs'),'utf8');
  const {API_AUTHORIZATION_URL}=require('../desktop/browser-role.cjs');
  for(const apiPage of [false,true]) for(const kind of ['ready','challenge']) {
    const app=new EventEmitter(),input=new EventEmitter(),calls=[],logs=[],windows=[];
    let stopped=0,quit=0;
    app.commandLine={hasSwitch:()=>false};app.enableSandbox=()=>{app.sandbox=true;};app.setPath=()=>{};
    app.whenReady=()=>Promise.resolve();app.quit=()=>{quit++;app.emit('will-quit');};app.exit=()=>assert.fail('boot failed');
    class Window extends EventEmitter {
      constructor(options){super();windows.push(this);this.options=options;this.webContents=new EventEmitter();
        this.webContents.session=options.webPreferences.session;this.webContents.setWindowOpenHandler=()=>{};
        this.webContents.stop=()=>{};
        this.webContents.executeJavaScript=()=>assert.fail('不得注入页面');
        this.webContents.executeJavaScriptInIsolatedWorld=()=>assert.fail('不得读取DOM');}
      show(){} isDestroyed(){return !!this.destroyed;}
      destroy(){this.destroyed=true;this.emit('closed');}
      loadURL(url){this.target=url;return Promise.resolve();}
    }
    class Worker {
      async request(command,args){calls.push({command,args});
        if(kind!=='ready')throw {code:kind,message:'private_fixture_secret'};
        return {result:{posts:[{site:'konachan',postId:1,tags:['blue'],tagTypes:{blue:'general'}}]}};}
      async stop(){stopped++;}
    }
    const isolated=storageSession(null);
    const electron={app,BrowserWindow:Window,session:{fromPartition:()=>isolated}};
    vm.runInNewContext(source,{require:name=>name==='electron'?electron:name==='node:readline'?{createInterface:()=>input}
      :name==='../desktop/worker.cjs'?{Worker,verifyIdentity:async()=>{}}:name==='node:fs'?{...fsSync,readFileSync:(path,...args)=>String(path).endsWith('desktop-build-debug.json')?JSON.stringify({version:'1.0.3',files:{'.tools/target/debug/desktop-worker':'a'.repeat(64)}}):fsSync.readFileSync(path,...args),copyFileSync(){},chmodSync(){},statSync:()=>({size:1})}:require(name),__dirname,
      process:{argv:['electron','probe.cjs',...(apiPage?['--api-page']:[])],stdin:{},env:{}},
      console:{log:value=>logs.push(String(value)),error:value=>logs.push(String(value))},
      setTimeout:()=>({unref(){}})});
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(app.sandbox,true);assert.equal(calls.length,0);
    assert.equal(windows.length,1);assert.equal(windows[0].target,apiPage?API_AUTHORIZATION_URL:'https://konachan.com/user/home');
    assert.equal(windows[0].options.webPreferences.sandbox,true);
    input.emit('line','probe');input.emit('line','probe');
    await new Promise(resolve=>setImmediate(resolve));input.emit('line','probe');
    assert.equal(calls.length,1);assert.equal(calls[0].command,'list_posts');
    assert.equal(calls[0].args.spec.site,'konachan');assert.equal(stopped,1);assert.equal(quit,1);
    const result=logs.filter(line=>line.startsWith('{')).map(line=>JSON.parse(line));
    assert.equal(result.length,1);assert.equal(result[0].kind,kind);assert.equal(result[0].sameSession,true);
    assert.equal(result[0].authorizationTarget,apiPage?'api':'home');assert.equal(result[0].identityVerified,false);
    assert.equal(logs.join('').includes('private_fixture'),false);
  }
});
test('K原生响应头诊断只请求固定API且在正文前取消，不创建worker或读取Cookie', async () => {
  const vm=require('node:vm'),fsSync=require('node:fs'),{EventEmitter}=require('node:events');
  const source=fsSync.readFileSync(join(__dirname,'konachan-session-api-probe.cjs'),'utf8');
  const {API_AUTHORIZATION_URL}=require('../desktop/browser-role.cjs');
  for(const [statusCode,responseHeaders,expected] of [
    [200,{'Content-Type':['application/json; charset=utf-8'],'Content-Length':['42']},'json_headers'],
    [403,{'Cf-Mitigated':['challenge'],'Set-Cookie':['private_fixture_secret']},'challenge'],
    [302,{'Location':['https://private_fixture_secret.invalid']},'redirect'],
    [200,{'Content-Type':['text/html']},'unexpected_response'],
  ]) {
    const app=new EventEmitter(),input=new EventEmitter(),logs=[],calls=[];
    let headerCallback,quit=0;
    app.commandLine={hasSwitch:()=>false};app.enableSandbox=()=>{};app.setPath=()=>{};
    app.whenReady=()=>Promise.resolve();app.quit=()=>{quit++;app.emit('will-quit');};app.exit=()=>assert.fail('boot failed');
    const isolated=storageSession(null);
    isolated.webRequest.onHeadersReceived=(_filter,callback)=>{headerCallback=callback;};
    isolated.cookies.get=()=>assert.fail('不得读取Cookie');
    class Window extends EventEmitter {
      constructor(options){super();this.webContents=new EventEmitter();this.webContents.session=options.webPreferences.session;
        this.webContents.stop=()=>{};
        this.webContents.setWindowOpenHandler=()=>{};this.webContents.getURL=()=>this.url;
        this.webContents.isLoadingMainFrame=()=>false;
        this.webContents.executeJavaScript=()=>assert.fail('不得注入脚本');
        this.webContents.downloadURL=url=>{calls.push(url);headerCallback({url,statusCode,responseHeaders},value=>{
          assert.equal(value.cancel,true,'必须在下载正文前取消');
        });};}
      show(){} isDestroyed(){return !!this.destroyed;}
      destroy(){this.destroyed=true;this.emit('closed');}
      loadURL(url){this.url=url;return Promise.resolve();}
    }
    vm.runInNewContext(source,{require:name=>name==='electron'?{app,BrowserWindow:Window,session:{fromPartition:()=>isolated}}
      :name==='node:readline'?{createInterface:()=>input}
      :name==='../desktop/worker.cjs'?{Worker:class{constructor(){assert.fail('不得创建worker');}}}:require(name),__dirname,
      process:{argv:['electron','probe.cjs','--api-page','--native-headers'],stdin:{}},
      console:{log:value=>logs.push(String(value)),error:value=>logs.push(String(value))},setTimeout,clearTimeout});
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(calls.length,0);input.emit('line','probe');input.emit('line','probe');
    await new Promise(resolve=>setImmediate(resolve));
    assert.deepEqual(calls,[API_AUTHORIZATION_URL]);assert.equal(quit,1);
    const result=JSON.parse(logs.find(line=>line.startsWith('{')));
    assert.equal(result.kind,expected);assert.equal(result.bodyRead,false);assert.equal(result.count,null);
    assert.equal(result.transport,'native_download_headers');assert.equal(result.identityVerified,false);
    assert.equal(logs.join('').includes('private_fixture_secret'),false);
  }
});

test('原生API下载策略默认拒绝，须宿主显式匹配且未暂停；策略抛错仍拒绝', () => {
  const {configureSession}=require('../desktop/browser-role.cjs');
  const isolated=storageSession(null),item={},contents={};
  let paused=false,calls=0;
  const options={site:'konachan',partition:'download-policy-test',paused:()=>paused};
  const denied=()=>{let prevented=false;isolated.emit('will-download',{preventDefault(){prevented=true;}},item,contents);return prevented;};
  configureSession(isolated,options);assert.equal(denied(),true);
  configureSession(isolated,{...options,onDownload:(i,c)=>{calls++;return i===item&&c===contents;}});
  assert.equal(denied(),false);assert.equal(calls,1);
  paused=true;assert.equal(denied(),true);assert.equal(calls,1);paused=false;
  configureSession(isolated,{...options,onDownload:()=>{throw new Error('private_fixture');}});assert.equal(denied(),true);
  configureSession(isolated,options);assert.equal(denied(),true);
});

function storageSession(storagePath) {
  const session = new (require('node:events').EventEmitter)();
  return Object.assign(session,{storagePath,setPermissionCheckHandler(){},setPermissionRequestHandler(){},
    webRequest:{onBeforeRequest(){}},closeAllConnections:async()=>{},clearStorageData:async()=>{},
    clearCache:async()=>{},flushStorageData(){},cookies:{flushStore:async()=>{}}});
}

test('内存会话固定按站隔离并复用；恢复窗口不创建持久目录', async t => {
  const {root} = await fixture(t), profile = require('../desktop/profile.cjs').prepareProfile(join(root,'trial'));
  const calls = [], session = {fromPartition(partition, options) {
    calls.push(partition); assert.deepEqual(options,{cache:false}); return storageSession(null);
  }, fromPath() { assert.fail('不能打开持久会话'); }};
  for (const options of [{security:{mode:'memory'}}, {security:{mode:'persistent'},recovery:true}]) {
    const profiles = new SessionProfiles({session,profile,...options});
    const y = profiles.get('yandere'); assert.equal(profiles.get('yandere'),y);
    assert.notEqual(profiles.get('konachan'),y);
    for (const site of ['../yandere','persist:yandere','other',null]) assert.throws(()=>profiles.get(site));
  }
  assert.deepEqual(calls,['desktop-webpage-yandere','desktop-webpage-konachan','desktop-webpage-yandere','desktop-webpage-konachan']);
  assert.deepEqual(await fs.readdir(profile.path),[]);
});

test('安全条件替身下双站profile固定隔离且私有，路径错配／Session跨站复用拒绝', async t => {
  const {root} = await fixture(t), profile = require('../desktop/profile.cjs').prepareProfile(join(root,'trial'));
  const paths = [], session = {fromPath(path, options) {
    paths.push(path); assert.deepEqual(options,{cache:false}); return storageSession(path);
  }, fromPartition() { assert.fail('持久路径不能静默退回内存'); }};
  const profiles = new SessionProfiles({session,profile,security:{mode:'persistent'}});
  const y = profiles.select('yandere','persistent'), k = profiles.select('konachan','persistent');
  assert.notEqual(y,k); assert.equal(profiles.get('yandere'),y);
  assert.deepEqual(paths,['yandere','konachan'].map(site=>join(profile.path,'webpage-profiles',site)));
  if (!isWin) for(const path of [join(profile.path,'webpage-profiles'),...paths]) assert.equal((await fs.stat(path)).mode&0o777,0o700);
  y.storagePath=k.storagePath; assert.throws(()=>profiles.get('yandere'),/session_storage_mismatch/);
  const shared=storageSession(null);
  const memory = new SessionProfiles({session:{fromPartition:()=>shared},profile,security:{mode:'memory'}});
  memory.get('yandere'); assert.throws(()=>memory.get('konachan'),/session_isolation/);
  for(const storagePath of [undefined,'/tmp/unexpected']) {
    const invalid=new SessionProfiles({session:{fromPartition:()=>({storagePath})},profile,security:{mode:'memory'}});
    assert.throws(()=>invalid.get('yandere'),/session_storage_mismatch/);
  }
});

test('持久profile链接／权限错误及使用后目录替换拒绝，不修权限或覆盖原数据', async t => {
  const {root} = await fixture(t), profile = require('../desktop/profile.cjs').prepareProfile(join(root,'trial'));
  let opens=0;
  const create=()=>new SessionProfiles({session:{fromPath:path=>{opens++;return storageSession(path);}},profile,security:{mode:'persistent'}});
  const directory=join(profile.path,'webpage-profiles');
  await fs.symlink(root,directory); assert.throws(()=>create().select('yandere','persistent'),/unsafe_desktop_profile/);
  assert.equal(opens,0); await fs.unlink(directory);
  if (!isWin) {
    await fs.mkdir(directory,{mode:0o755}); assert.throws(()=>create().select('yandere','persistent'),/unsafe_desktop_profile/);
    assert.equal((await fs.stat(directory)).mode&0o777,0o755); await fs.chmod(directory,0o700);
  }
  const profiles=create(), selected=profiles.select('yandere','persistent'), path=selected.storagePath;
  await fs.writeFile(join(path,'retained'),'original');
  await fs.rename(path,path+'-preserved'); await fs.mkdir(path,{mode:0o700});
  assert.throws(()=>profiles.get('yandere'),/unsafe_desktop_profile/);
  assert.equal(await fs.readFile(join(path+'-preserved','retained'),'utf8'),'original');
  assert.equal(opens,1); assert.equal(profiles.select('konachan','persistent').storagePath,join(directory,'konachan'));
});

test('恢复记录只保存稳定ID，重开仍须核对，撤权立即移除恢复候选', async t => {
  const {directory,lifecycle}=await fixture(t);
  await lifecycle.remember('yandere',7); await lifecycle.remember('konachan',8);
  const reopened=await SessionLifecycle.open(directory);
  assert.equal(reopened.expected('yandere'),7); assert.equal(reopened.expected('konachan'),8);
  assert.deepEqual(JSON.parse(await fs.readFile(join(directory,'yandere.json'),'utf8')),
    {v:2,state:'remembered',remoteUserId:7});
  await reopened.revoke('yandere');
  assert.equal(reopened.expected('yandere'),undefined);
  await assert.rejects(reopened.remember('yandere',7));
  await reopened.cleaned('yandere');
  assert.equal((await SessionLifecycle.open(directory)).expected('yandere'),undefined);
  assert.equal((await SessionLifecycle.open(directory)).expected('konachan'),8);
  for(const id of [0,-1,1.5,Number.MAX_SAFE_INTEGER+1,'7',null])await assert.rejects(reopened.remember('yandere',id));
});
test('安全资格可用也默认内存；清理旧持久Session必须有安全资格，不能假称完成',async t=>{
  const {root}=await fixture(t),{prepareProfile}=require('../desktop/profile.cjs');
  const profile=prepareProfile(join(root,'trial'));let diskOpens=0,clears=0;
  const fake=storagePath=>Object.assign(storageSession(storagePath),{clearStorageData:async()=>{clears++;}});
  const session={fromPartition:()=>fake(null),fromPath:path=>{diskOpens++;return fake(path);}};
  const profiles=new SessionProfiles({session,profile,security:{mode:'persistent'}});
  assert.equal(profiles.get('yandere').storagePath,null);
  assert.deepEqual(await fs.readdir(profile.path),[]);
  profiles.select('yandere','persistent');await profiles.clear('yandere');assert.equal(clears,2);
  profiles.select('yandere','memory');assert.equal(profiles.get('yandere').storagePath,null);
  const weak=new SessionProfiles({session,profile,security:{mode:'memory'}}), before=diskOpens;
  await assert.rejects(weak.clear('yandere'),/session_persistence_unavailable/);
  // 降级退出失败前也必须先清掉本次内存会话，且不得打开磁盘持久目录。
  assert.equal(diskOpens,before);assert.equal(clears,3);
  await weak.clear('konachan');assert.equal(clears,4);
});
test('浏览器Cookie写入等待有上限；超时后的迟到完成不改变已返回结果',async t=>{
  const {root}=await fixture(t),{prepareProfile}=require('../desktop/profile.cjs');
  const profile=prepareProfile(join(root,'trial')), module={exports:{}};
  const vm=require('node:vm');let release,timeout;
  vm.runInNewContext(await fs.readFile(join(__dirname,'../desktop/session-profiles.cjs'),'utf8'),{
    module,require:name=>require(require('node:path').resolve(__dirname,'../desktop',name)),
    setTimeout:(callback,ms)=>{timeout=ms;queueMicrotask(callback);return 1;},clearTimeout(){}
  });
  const disk=storageSession(join(profile.path,'webpage-profiles','yandere'));
  disk.cookies.flushStore=()=>new Promise(resolve=>release=resolve);
  const profiles=new module.exports.SessionProfiles({session:{fromPath:()=>disk},profile,security:{mode:'persistent'}});
  profiles.select('yandere','persistent');
  await assert.rejects(profiles.flush('yandere'),/session_flush_timeout/);assert.equal(timeout,5000);
  release();await new Promise(resolve=>setImmediate(resolve));
  assert.equal(profiles.mode('yandere'),'persistent');
});
test('扩展／损坏的恢复ID按站阻断，不能成为恢复身份',async t=>{
  const {directory}=await fixture(t);
  for(const value of [{v:2,state:'remembered',remoteUserId:0}, {v:2,state:'remembered',remoteUserId:'7'},
    {v:2,state:'remembered',remoteUserId:7,cookie:'forbidden'}, {v:1,state:'remembered',remoteUserId:7}]){
    await fs.writeFile(join(directory,'yandere.json'),JSON.stringify(value),{mode:0o600});
    const reopened=await SessionLifecycle.open(directory);
    assert.equal(reopened.blocked('yandere'),true);assert.equal(reopened.expected('yandere'),undefined);
    assert.equal(reopened.blocked('konachan'),false);
  }
});
test('较早的记住落盘不能越过较新的撤权或解除本次阻断',async t=>{
  const {directory,lifecycle}=await fixture(t);
  const original=lifecycle.commit.bind(lifecycle);let release,entered;
  const started=new Promise(resolve=>entered=resolve);
  lifecycle.commit=async(site,state,id)=>{
    if(state==='remembered'){entered();await new Promise(resolve=>release=resolve);}
    return original(site,state,id);
  };
  const remembering=lifecycle.remember('yandere',7);await started;
  const revoking=lifecycle.revoke('yandere');release();
  await remembering;assert.equal(lifecycle.blocked('yandere'),true);assert.equal(lifecycle.expected('yandere'),undefined);
  await revoking;
  assert.equal((await SessionLifecycle.open(directory)).blocked('yandere'),true);
  await lifecycle.cleaned('yandere');
  assert.equal((await SessionLifecycle.open(directory)).expected('yandere'),undefined);
});

test('异步密钥环门控仅在EnableCookieEncryption=enabled且v11密文时放行持久模式，弱后端v10／超时／异常均降级内存并清零探针密文', async () => {
  const { resolveSessionSecurity } = require('../desktop/session-policy.cjs');
  const v11 = Buffer.from('v11-opaque-ciphertext-bytes');
  const verified = await resolveSessionSecurity({
    getSelectedStorageBackend: () => 'basic_text',
    isAsyncEncryptionAvailable: async () => true,
    encryptStringAsync: async () => v11,
  }, 'enabled', { platform: 'linux' });
  assert.deepEqual(verified, { mode: 'persistent', reason: 'verified' });
  assert.equal(v11.every(byte => byte === 0), true, '探针密文须在核验后立即清零');

  const v10 = Buffer.from('v10-peanuts-fallback-bytes');
  const weak = await resolveSessionSecurity({
    getSelectedStorageBackend: () => 'kwallet6',
    isAsyncEncryptionAvailable: async () => true,
    encryptStringAsync: async () => v10,
  }, 'enabled', { platform: 'linux' });
  assert.deepEqual(weak, { mode: 'memory', reason: 'weak_backend' });
  assert.equal(v10.every(byte => byte === 0), true);

  const unavailable = await resolveSessionSecurity({
    getSelectedStorageBackend: () => 'kwallet6',
    isAsyncEncryptionAvailable: async () => false,
    encryptStringAsync: async () => assert.fail('不可用时不得调用加密'),
  }, 'enabled', { platform: 'linux' });
  assert.deepEqual(unavailable, { mode: 'memory', reason: 'storage_unavailable' });

  const timedOut = await resolveSessionSecurity({
    isAsyncEncryptionAvailable: () => new Promise(() => {}),
    encryptStringAsync: async () => Buffer.from('v11-never'),
  }, 'enabled', { timeoutMs: 10, platform: 'linux' });
  assert.deepEqual(timedOut, { mode: 'memory', reason: 'storage_unavailable' });

  for (const [fuse, reason] of [['disabled', 'runtime_unprotected'], ['unknown', 'runtime_unverified']]) {
    const status = await resolveSessionSecurity({
      isAsyncEncryptionAvailable: async () => assert.fail('未通过fuse门控不得访问密钥环'),
      encryptStringAsync: async () => assert.fail('未通过fuse门控不得调用加密'),
    }, fuse);
    assert.deepEqual(status, { mode: 'memory', reason });
  }
});

test('SessionProfiles 延迟门控仅对默认持久站点生效，恢复副本强制内存，flushOpened 只刷已打开持久会话', async t => {
  const { root } = await fixture(t), { prepareProfile } = require('../desktop/profile.cjs');
  const profile = prepareProfile(join(root, 'trial'));
  let checks = 0, flushes = 0, diskOpens = 0;
  const fake = storagePath => Object.assign(storageSession(storagePath), {
    cookies: { flushStore: async () => { flushes++; } },
  });
  const session = {
    fromPartition: () => fake(null),
    fromPath: path => { diskOpens++; return fake(path); },
  };
  const profiles = new SessionProfiles({
    session,
    profile,
    resolveSecurity: async () => { checks++; return { mode: 'persistent', reason: 'verified' }; },
    defaultPersistentSites: ['konachan'],
  });
  assert.equal(checks, 0);
  assert.equal(await profiles.flushOpened('konachan'), false);
  assert.equal(diskOpens, 0);
  const modes = await Promise.all([profiles.ensure('konachan'), profiles.ensure('konachan')]);
  assert.deepEqual(modes, ['persistent', 'persistent']);
  assert.equal(checks, 1);
  assert.equal(await profiles.ensure('yandere'), 'memory');
  assert.equal(profiles.get('konachan').storagePath, join(profile.path, 'webpage-profiles', 'konachan'));
  assert.equal(profiles.get('yandere').storagePath, null);
  assert.equal(await profiles.flushOpened('konachan'), true);
  assert.equal(flushes, 1);
  assert.equal(await profiles.flushOpened('yandere'), false);

  const recovery = new SessionProfiles({
    session,
    profile,
    recovery: true,
    resolveSecurity: async () => assert.fail('恢复副本不得解锁持久化'),
    defaultPersistentSites: ['konachan'],
  });
  assert.equal(await recovery.ensure('konachan'), 'memory');
  assert.equal(recovery.get('konachan').storagePath, null);
});

async function fixture(t) {
  const root = await fs.mkdtemp(join(tmpdir(), 'desktop-session-state-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const directory = join(root, 'state');
  return { root, directory, lifecycle: await SessionLifecycle.open(directory) };
}
test('两站撤权与清理状态独立落盘，只含有限状态，正常重开不解除未完成清理', async t => {
  const { directory, lifecycle } = await fixture(t);
  for (const site of ['yandere', 'konachan']) assert.equal(lifecycle.blocked(site), false);
  await lifecycle.revoke('yandere');
  let reopened = await SessionLifecycle.open(directory);
  assert.equal(reopened.blocked('yandere'), true); assert.equal(reopened.blocked('konachan'), false);
  await reopened.cleaned('yandere'); await reopened.revoke('konachan');
  reopened = await SessionLifecycle.open(directory);
  assert.equal(reopened.states.get('yandere'), 'revoked'); assert.equal(reopened.blocked('konachan'), true);
  assert.deepEqual(JSON.parse(await fs.readFile(join(directory, 'yandere.json'), 'utf8')), { v: 1, state: 'revoked' });
  if (!isWin) {
    assert.equal((await fs.stat(directory)).mode & 0o777, 0o700);
    assert.equal((await fs.stat(join(directory, 'yandere.json'))).mode & 0o777, 0o600);
  }
  assert.deepEqual((await fs.readdir(directory)).sort(), ['konachan.json', 'yandere.json']);
  for (const site of ['other', '../yandere', null]) {
    assert.throws(() => lifecycle.blocked(site)); await assert.rejects(lifecycle.revoke(site));
  }
  await assert.rejects(lifecycle.cleaned('konachan'));
});
test('撤权落盘后进程异常终止，重启仍阻断，另一站不受影响', { timeout: 5000 }, async t => {
  const { directory } = await fixture(t);
  const child = spawn(process.execPath, ['-e', `
    const {SessionLifecycle}=require(process.argv[1]);
    SessionLifecycle.open(process.argv[2]).then(async state=>{
      await state.revoke('yandere'); process.send('durable'); setInterval(()=>{},1000);
    }).catch(()=>process.exit(1));
  `, resolve(__dirname, '../desktop/session-lifecycle.cjs'), directory], { stdio: ['ignore', 'ignore', 'pipe', 'ipc'] });
  t.after(() => { if (child.exitCode === null) child.kill('SIGKILL'); });
  const exited = once(child, 'exit');
  assert.deepEqual(await once(child, 'message'), ['durable', undefined]);
  child.kill('SIGKILL'); await exited;
  const reopened = await SessionLifecycle.open(directory);
  assert.equal(reopened.blocked('yandere'), true); assert.equal(reopened.blocked('konachan'), false);
});
test('损坏／超量／扩展状态按站阻断，遗留临时文件不提供恢复许可，显式清理可修复', async t => {
  const { directory } = await fixture(t);
  for (const value of ['{', 'null', '{}', '{"v":2,"state":"revoked"}',
    '{"v":1,"state":"active"}', '{"v":1,"state":"revoked","account":7}', 'x'.repeat(129)]) {
    await fs.writeFile(join(directory, 'yandere.json'), value, { mode: 0o600 });
    await fs.writeFile(join(directory, 'yandere.json.stale.tmp'), '{"v":1,"state":"revoked"}');
    const state = await SessionLifecycle.open(directory);
    assert.equal(state.blocked('yandere'), true); assert.equal(state.blocked('konachan'), false);
    await state.revoke('yandere'); await state.cleaned('yandere');
    assert.equal((await SessionLifecycle.open(directory)).blocked('yandere'), false);
  }
});
test('拒绝不安全目录；记录符号链接／硬链接／宽权限不跟随，修复不改外部文件', async t => {
  const { root, directory } = await fixture(t);
  const external = join(root, 'external'); await fs.writeFile(external, 'unchanged', { mode: 0o600 });
  const path = join(directory, 'yandere.json');
  const creators = [() => fs.symlink(external, path), () => fs.link(external, path)];
  if (!isWin) creators.push(() => fs.writeFile(path, '{"v":1,"state":"revoked"}', { mode: 0o644 }));
  for (const create of creators) {
    await create(); const state = await SessionLifecycle.open(directory);
    assert.equal(state.blocked('yandere'), true);
    await state.revoke('yandere'); await state.cleaned('yandere');
    assert.equal(await fs.readFile(external, 'utf8'), 'unchanged'); await fs.unlink(path);
  }
  const alias = join(root, 'alias'); await fs.symlink(directory, alias);
  await assert.rejects(SessionLifecycle.open(alias), /unsafe_session_state_directory/);
  if (!isWin) {
    await fs.chmod(directory, 0o755);
    await assert.rejects(SessionLifecycle.open(directory), /unsafe_session_state_directory/);
  }
});

test('恢复状态是本地有限投影，安全条件和清理阻断优先，不暴露稳定ID或触发网页', async t => {
  const {lifecycle} = await fixture(t); let eligible = false;
  const recovery = new AccountRecovery({lifecycle,eligible:()=>eligible,worker:{request(){throw new Error('must_not_read');}}});
  assert.deepEqual(recovery.status({site:'yandere'}),{site:'yandere',remembered:false,canRemember:false,state:'not_saved'});
  await lifecycle.remember('yandere',7);
  assert.equal(recovery.status({site:'yandere'}).state,'unavailable');
  eligible = true;
  assert.equal(recovery.status({site:'yandere'}).state,'waiting');
  assert.equal(JSON.stringify(recovery.status({site:'yandere'})).includes('remoteUserId'),false);
  await lifecycle.revoke('yandere');
  assert.deepEqual(recovery.status({site:'yandere'}),{site:'yandere',remembered:false,canRemember:false,state:'blocked'});
  assert.equal(recovery.status({site:'konachan'}).state,'not_saved');
  for (const args of [undefined,null,[],{}, {site:'other'}, {site:'yandere',expectedUserId:7}])
    assert.throws(()=>recovery.status(args),{code:'invalid_input'});
});

const {prepareProfile} = require('../desktop/profile.cjs');
test('普通与恢复窗口profile固定隔离，首次创建私有目录，重开不改已有文件', async t=>{
  const {root}=await fixture(t), trial=join(root,'trial');
  const normal=prepareProfile(trial), recovery=prepareProfile(trial,'recovered-1-2');
  assert.equal(normal.path,join(trial,'profile'));
  assert.equal(recovery.path,join(trial,'recovery-ui','recovered-1-2'));
  const retained=join(normal.path,'retained');await fs.writeFile(retained,'preserve-user-state');
  if (!isWin) for(const path of [trial,normal.path,join(trial,'recovery-ui'),recovery.path])
    assert.equal((await fs.stat(path)).mode&0o7777,0o700);
  assert.equal(prepareProfile(trial).path,normal.path);normal.verify();recovery.verify();
  assert.equal(await fs.readFile(retained,'utf8'),'preserve-user-state');
  for(const id of ['../profile','recovered-1-2/extra','recovered-1-2\0','unknown',{},1])
    assert.throws(()=>prepareProfile(trial,id),/unsafe_desktop_profile/);
  for(const path of ['relative','/',join(root,'a')+'/../trial'])
    assert.throws(()=>prepareProfile(path),/unsafe_desktop_profile/);
});
test('profile或任一已有祖先为链接、普通文件或宽权限私有目录时拒绝且不修复外部内容', async t=>{
  const {root}=await fixture(t), external=join(root,'external');await fs.mkdir(external,{mode:0o700});
  await fs.writeFile(join(external,'retained'),'preserve-external');
  const alias=join(root,'alias');await fs.symlink(external,alias);
  assert.throws(()=>prepareProfile(join(alias,'new','trial')),/unsafe_desktop_profile/);
  assert.deepEqual((await fs.readdir(external)).sort(),['retained']);
  for(const leaf of ['profile','recovery-ui']) {
    const trial=join(root,leaf);await fs.mkdir(trial,{mode:0o700});
    await fs.symlink(external,join(trial,leaf));
    assert.throws(()=>prepareProfile(trial,leaf==='profile'?null:'recovered-1-2'),/unsafe_desktop_profile/);
    assert.equal(await fs.readFile(join(external,'retained'),'utf8'),'preserve-external');
  }
  const trial=join(root,'wide');await fs.mkdir(trial,{mode:0o755});
  if (!isWin) {
    assert.throws(()=>prepareProfile(trial),/unsafe_desktop_profile/);
    assert.equal((await fs.stat(trial)).mode&0o777,0o755);
    await fs.chmod(trial,0o700);
  }
  await fs.writeFile(join(trial,'profile'),'preserve-file');
  assert.throws(()=>prepareProfile(trial),/unsafe_desktop_profile/);
  assert.equal(await fs.readFile(join(trial,'profile'),'utf8'),'preserve-file');
});
test('profile私有目录身份固定，替换／移动／宽权限后拒绝复核，不自动新建或切换', async t=>{
  const {root}=await fixture(t), trial=join(root,'trial'), profile=prepareProfile(trial);
  await fs.writeFile(join(profile.path,'retained'),'original-profile');
  await fs.rename(profile.path,profile.path+'-preserved');
  assert.throws(()=>profile.verify(),/unsafe_desktop_profile/);
  assert.equal(await fs.stat(profile.path).catch(()=>null),null);
  await fs.mkdir(profile.path,{mode:0o700});
  assert.throws(()=>profile.verify(),/unsafe_desktop_profile/);
  assert.equal(await fs.readFile(join(profile.path+'-preserved','retained'),'utf8'),'original-profile');
  await fs.rm(profile.path,{recursive:true});await fs.rename(profile.path+'-preserved',profile.path);
  profile.verify();
  if (!isWin) {
    await fs.chmod(profile.path,0o755);
    assert.throws(()=>profile.verify(),/unsafe_desktop_profile/);
    assert.equal((await fs.stat(profile.path)).mode&0o777,0o755);
  }
});

test('profile已有目录归属不是当前用户时拒绝，不以权限位代替归属检查', { skip: isWin }, async t=>{
  const {root}=await fixture(t), trial=join(root,'trial');prepareProfile(trial);
  const vm=require('node:vm'), fsSync=require('node:fs'), module={exports:{}};
  vm.runInNewContext(fsSync.readFileSync(join(__dirname,'../desktop/profile.cjs'),'utf8'),{
    module,process,require:name=>name==='node:fs'?{...fsSync,lstatSync:(path,options)=>{
      const stat=fsSync.lstatSync(path,options);
      if(path===trial)stat.uid+=1n;
      return stat;
    }}:name==='./platform.cjs'?require('../desktop/platform.cjs'):require(name),
  });
  assert.throws(()=>module.exports.prepareProfile(trial),/unsafe_desktop_profile/);
  assert.equal((await fs.stat(trial)).uid,process.getuid());
});
test('会话记录目录替换或祖先变成链接后拒绝写入，不覆盖替换目录中的状态', async t=>{
  const {root,directory,lifecycle}=await fixture(t);await lifecycle.remember('yandere',7);
  await fs.rename(directory,directory+'-preserved');await fs.mkdir(directory,{mode:0o700});
  const replacement=join(directory,'yandere.json');await fs.writeFile(replacement,'preserve-replacement',{mode:0o600});
  await assert.rejects(lifecycle.remember('konachan',8),/unsafe_session_state_directory/);
  assert.equal(await fs.readFile(replacement,'utf8'),'preserve-replacement');
  assert.deepEqual(await fs.readdir(directory),['yandere.json']);
  await fs.rm(directory,{recursive:true});await fs.rename(directory+'-preserved',directory);
  await lifecycle.remember('konachan',8);
  const parent=join(root,'profile'),state=join(parent,'state');await fs.mkdir(parent,{mode:0o700});
  const nested=await SessionLifecycle.open(state);await fs.rename(parent,parent+'-preserved');
  await fs.symlink(parent+'-preserved',parent);
  await assert.rejects(nested.remember('yandere',7),/unsafe_session_state_directory/);
  assert.deepEqual(await fs.readdir(join(parent+'-preserved','state')),[]);
});

test('会话临时记录写入后目录被替换时不提交，也不误删替换目录的同名文件', async t=>{
  const {directory,lifecycle}=await fixture(t), preserved=directory+'-preserved';
  const check=lifecycle.checkDirectory.bind(lifecycle);let checks=0,temporary;
  lifecycle.checkDirectory=async()=>{
    if(++checks===2) {
      temporary=(await fs.readdir(directory)).find(name=>name.endsWith('.tmp'));
      assert.ok(temporary);
      await fs.rename(directory,preserved);await fs.mkdir(directory,{mode:0o700});
      await fs.writeFile(join(directory,temporary),'preserve-replacement');
    }
    return check();
  };
  await assert.rejects(lifecycle.remember('yandere',7),/unsafe_session_state_directory/);
  assert.equal(await fs.readFile(join(directory,temporary),'utf8'),'preserve-replacement');
  assert.deepEqual(await fs.readdir(directory),[temporary]);
  assert.equal((await fs.stat(join(preserved,temporary))).isFile(),true);
  assert.equal(lifecycle.expected('yandere'),undefined);
});

test('创建会话记录目录之前拒绝链接或宽权限父目录，不向链接目标写入', async t=>{
  const {root}=await fixture(t), external=join(root,'external'), alias=join(root,'alias');
  await fs.mkdir(external,{mode:0o700});await fs.symlink(external,alias);
  await assert.rejects(SessionLifecycle.open(join(alias,'new-state')),/unsafe_session_state_directory/);
  assert.deepEqual(await fs.readdir(external),[]);
  if (!isWin) {
    await fs.chmod(external,0o755);
    await assert.rejects(SessionLifecycle.open(join(external,'new-state')),/unsafe_session_state_directory/);
    assert.deepEqual(await fs.readdir(external),[]);
  }
});

const {inspectCookieEncryption}=require('../desktop/runtime-security.cjs');
const fuseWire=(enabled=true)=>Buffer.concat([Buffer.from('dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX'),Buffer.from([1,9]),Buffer.from(enabled?'111100011':'101100011')]);
test('运行时fuse只读识别开启／关闭，跨64KiB分片的sentinel、头及wire保持正确', async t=>{
  const {root}=await fixture(t), binary=join(root,'runtime');
  for(const enabled of [true,false])for(const split of [1,16,31,32,33,34,42,43,64]) {
    await fs.writeFile(binary,Buffer.concat([Buffer.alloc(65536-split),fuseWire(enabled),Buffer.alloc(64)]));
    assert.equal(await inspectCookieEncryption(binary),enabled?'enabled':'disabled');
  }
});
test('重复、截断、未知版本／长度／字节、缺失或超量运行时全部保持未知', async t=>{
  const {root}=await fixture(t), binary=join(root,'runtime'), sentinel=Buffer.from('dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX');
  const highBit=fuseWire();highBit[sentinel.length+3]=0xb1;
  const cases=[Buffer.alloc(128),Buffer.concat([fuseWire(),fuseWire(false)]),
    Buffer.concat([fuseWire(),Buffer.alloc(31),sentinel,Buffer.from([1,9,49])]),
    Buffer.concat([Buffer.alloc(65530),fuseWire(),Buffer.alloc(65510),fuseWire()]),
    ...[1,2,8].map(bytes=>Buffer.concat([sentinel,Buffer.from([1,9]),Buffer.alloc(bytes,49)])),
    Buffer.concat([sentinel,Buffer.from([2,9]),Buffer.from('111100011')]),
    Buffer.concat([sentinel,Buffer.from([1,8]),Buffer.from('111100011')]),
    Buffer.concat([sentinel,Buffer.from([1,9]),Buffer.from('1r1100011')]),highBit];
  for(const value of cases) {
    await fs.writeFile(binary,value);assert.equal(await inspectCookieEncryption(binary),'unknown');
  }
  assert.equal(await inspectCookieEncryption(join(root,'missing')),'unknown');
  assert.equal(await inspectCookieEncryption(root),'unknown');
  const file=await fs.open(binary,'w');await file.truncate(512*1024*1024+1);await file.close();
  assert.equal(await inspectCookieEncryption(binary),'unknown');
});
function runtimeReader(open, timers={setTimeout,clearTimeout}) {
  const vm=require('node:vm'), fsSync=require('node:fs'), module={exports:{}};
  vm.runInNewContext(fsSync.readFileSync(join(__dirname,'../desktop/runtime-security.cjs'),'utf8'),{
    module,Buffer,...timers,require:name=>name==='node:fs/promises'?{open}:name==='./platform.cjs'?require('../desktop/platform.cjs'):require(name),
  });
  return module.exports.inspectCookieEncryption;
}
test('运行时文件读取中变化或失败不报告开启，句柄始终释放', async()=>{
  let statCalls=0,closed=0;
  const inspect=runtimeReader(async()=>({
    stat:async()=>({isFile:()=>true,size:BigInt(fuseWire().length),mtimeNs:BigInt(++statCalls),ctimeNs:1n}),
    read:async buffer=>{fuseWire().copy(buffer);return {bytesRead:fuseWire().length};},
    close:async()=>{closed++;},
  }));
  assert.equal(await inspect(),'unknown');assert.equal(closed,1);
  assert.equal(await runtimeReader(async()=>{throw new Error('private_error');})(),'unknown');
});
test('运行时检查超时先返回未知，迟到读取不会变为成功且最终关闭句柄，默认只读当前执行文件',async()=>{
  const { defaultExecutablePath, openReadOnlyFlags } = require('../desktop/platform.cjs');
  let release,closed=false;
  const inspect=runtimeReader(async(path,flags)=>{
    assert.equal(path,defaultExecutablePath());
    assert.equal(flags,openReadOnlyFlags({ nofollow: false, nonblock: true }));
    return {stat:async()=>({isFile:()=>true,size:43n,mtimeNs:1n,ctimeNs:1n}),
      read:async()=>new Promise(resolve=>release=resolve),close:async()=>{closed=true;}};
  },{setTimeout:(callback,delay)=>{assert.equal(delay,3000);return setTimeout(callback,5);},clearTimeout});
  assert.equal(await inspect(),'unknown');assert.equal(closed,false);
  release({bytesRead:0});await new Promise(resolve=>setImmediate(resolve));
  assert.equal(closed,true);
});

test('API内存登录复用宿主代次和取消；拒绝跨站／额外字段，不保存认证材料', async()=>{
  const calls=[],prepared=[];
  const lifecycle={blocked:()=>false,expected:()=>undefined,remember:()=>assert.fail('API内存登录不得保存身份或凭据')};
  const recovery=new AccountRecovery({lifecycle,eligible:()=>true,
    prepare:(...args)=>prepared.push(args),worker:{request:async(command,args)=>{
      calls.push({command,args});return {result:{identity:{site:'yandere',remoteUserId:7,applicationLogin:true}}};
    }}});
  const args={input:{site:'yandere',username:'synthetic',password:'synthetic_not_a_secret'},generation:3,remember:false};
  for(const invalid of [{...args,input:{...args.input,site:'other'}},
    {...args,input:{...args.input,url:'https://other.test'}},{...args,profile:'/renderer'},
    {...args,input:{...args.input,password:'x'.repeat(1025)}},{...args,generation:0}])
    await assert.rejects(recovery.request('connect_account_read',invalid));
  assert.equal(calls.length,0);assert.equal(prepared.length,0);
  assert.equal((await recovery.request('connect_account_read',args)).result.identity.remoteUserId,7);
  assert.deepEqual(prepared,[['yandere',3,'login',false]]);
  assert.equal(recovery.rememberedLogins.has('yandere'),false);
  await recovery.request('cancel_account_read',{site:'yandere',generation:3});
  assert.equal(calls.at(-1).command,'cancel_account_read');
  await assert.rejects(recovery.request('connect_account_read',{...args,generation:2}),{code:'cancelled'});
});

test('API记住选项只交Rust钱包，不选择持久浏览器或写网页身份记录', async()=>{
  const prepared=[],calls=[];
  const recovery=new AccountRecovery({eligible:()=>false,
    lifecycle:{blocked:()=>false,expected:()=>undefined,remember:()=>assert.fail('API凭据由Rust钱包负责')},
    prepare:(...args)=>prepared.push(args),flush:()=>assert.fail('API登录不刷新Cookie'),
    worker:{request:async(command,args)=>{calls.push({command,args});return {result:{identity:{site:'yandere',remoteUserId:7,applicationLogin:true}}};}}});
  await recovery.request('connect_account_read',{input:{site:'yandere',username:'synthetic',password:'synthetic_not_a_secret'},generation:3,remember:true});
  assert.equal(calls[0].args.remember,true);
  assert.deepEqual(prepared,[['yandere',3,'login',false]]);
  await recovery.request('cancel_account_read',{site:'yandere',generation:3});
  assert.equal(calls.at(-1).command,'cancel_account_read');
});
test('K普通API记住选项交Rust钱包，取消及失败只撤销对应登录代次，不触碰另一站',async()=>{
  const invalidated=[],prepared=[];
  const recovery=new AccountRecovery({eligible:()=>false,lifecycle:{blocked:()=>false,expected:()=>undefined},
    prepare:(...args)=>prepared.push(args),invalidate:(...args)=>invalidated.push(args),
    worker:{request:async(command,args)=>{if(command==='connect_account_read'&&args.input.username==='bad')throw {code:'credentials_rejected'};return {result:{identity:{site:'konachan',remoteUserId:7,applicationLogin:true}}};}}});
  const input={site:'konachan',username:'fixture',password:'synthetic'};
  await recovery.request('connect_account_read',{input,generation:2,remember:true});
  assert.deepEqual(prepared,[['konachan',2,'login',false]]);
  await recovery.request('cancel_account_read',{site:'konachan',generation:2});
  assert.deepEqual(invalidated,[['konachan',2]]);
  await assert.rejects(recovery.request('connect_account_read',{input:{...input,username:'bad'},generation:3,remember:false}),{code:'credentials_rejected'});
  assert.deepEqual(invalidated.at(-1),['konachan',3]);
  await recovery.request('cancel_account_read',{site:'konachan',generation:1});
  assert.equal(invalidated.length,2);
});
test('显式恢复已保存登录使用新代次及内存Session，不接受界面提供凭据或身份',async()=>{
  const prepared=[],invalidated=[],calls=[];
  const recovery=new AccountRecovery({eligible:()=>false,lifecycle:{blocked:()=>false,expected:()=>undefined},
    prepare:(...args)=>prepared.push(args),invalidate:(...args)=>invalidated.push(args),
    worker:{request:async(command,args)=>{calls.push({command,args});if(args.generation===4)throw {code:'challenge'};return {result:null};}}});
  await recovery.request('restore_account_login',{site:'konachan',generation:3});
  assert.deepEqual(prepared,[['konachan',3,'login',false]]);
  assert.deepEqual(calls,[{command:'restore_account_login',args:{site:'konachan',generation:3}}]);
  await assert.rejects(recovery.request('restore_account_login',{site:'konachan',generation:3}),{code:'cancelled'});
  await assert.rejects(recovery.request('restore_account_login',{site:'konachan',generation:4}),{code:'challenge'});
  assert.deepEqual(invalidated,[['konachan',4]]);
  for(const extra of [{password:'synthetic'},{remoteUserId:7},{remember:true}])
    await assert.rejects(recovery.request('restore_account_login',{site:'konachan',generation:5,...extra}),{code:'invalid_input'});
});

test('跨平台宿主适配层按平台区分路径、标题栏、运行时参数与 Windows DPAPI/App-Bound 会话门控', async () => {
  const plat = require('../desktop/platform.cjs');
  const { resolveSessionSecurity } = require('../desktop/session-policy.cjs');
  assert.equal(plat.workerFilename('linux'), 'desktop-worker');
  assert.equal(plat.workerFilename('win32'), 'desktop-worker.exe');
  assert.equal(plat.customTitlebarEnabled('linux', {}), true);
  assert.equal(plat.customTitlebarEnabled('win32', {}), true);
  assert.equal(plat.customTitlebarEnabled('win32', { ANIMEWALLPAPER_SYSTEM_TITLEBAR: '1' }), false);
  assert.equal(plat.isValidAbsolutePath('C:\\Users\\demo\\Pictures', 'win32'), true);
  assert.equal(plat.isValidAbsolutePath('\\\\server\\share\\pics', 'win32'), false);
  assert.equal(plat.isValidAbsolutePath('\\\\?\\C:\\Users\\demo', 'win32'), false);
  assert.equal(plat.isValidAbsolutePath('/tmp/pics', 'win32'), false);
  assert.equal(plat.isValidAbsolutePath('/home/demo/pics', 'linux'), true);
  assert.equal(plat.isValidAbsolutePath('//server/share', 'linux'), false);
  assert.equal(plat.sameCanonicalPath('c:\\Users\\Demo', 'C:\\users\\demo', 'win32'), true);
  assert.equal(plat.sameCanonicalPath('\\\\?\\C:\\Users\\Demo', 'C:\\Users\\Demo', 'win32'), true);
  assert.equal(plat.allowedRuntimeArgs(['--disable-setuid-sandbox'], 'linux'), true);
  assert.equal(plat.allowedRuntimeArgs(['--disable-setuid-sandbox'], 'win32'), false);
  assert.equal(plat.allowedRuntimeArgs([], 'win32'), true);
  assert.equal(
    plat.appDataRoot({ getPath: () => 'C:\\Users\\u\\AppData\\Roaming' }, { packaged: true, manifest: { identifier: 'id' } }, 'C:\\app', 'win32', { LOCALAPPDATA: 'C:\\Users\\u\\AppData\\Local' }),
    join('C:\\Users\\u\\AppData\\Local', 'id')
  );
  // Windows DPAPI v10 与 App-Bound v20 在加密开关启用且解密回环一致时放行持久模式；非对称密文或禁用 fuse 退回内存。
  const winStorage = (prefix, decrypted = 'animewallpapers-storage-probe') => ({
    isAsyncEncryptionAvailable: async () => true,
    encryptStringAsync: async () => Buffer.from(`${prefix}opaque-ciphertext`),
    decryptStringAsync: async () => decrypted,
  });
  assert.deepEqual(await resolveSessionSecurity(winStorage('v10'), 'enabled', { platform: 'win32' }), { mode: 'persistent', reason: 'verified' });
  assert.deepEqual(await resolveSessionSecurity(winStorage('v20'), 'enabled', { platform: 'win32' }), { mode: 'persistent', reason: 'verified' });
  assert.deepEqual(await resolveSessionSecurity(winStorage('v10', 'wrong'), 'enabled', { platform: 'win32' }), { mode: 'memory', reason: 'storage_unavailable' });
  assert.deepEqual(await resolveSessionSecurity(winStorage('v99'), 'enabled', { platform: 'win32' }), { mode: 'memory', reason: 'backend_unknown' });
  assert.deepEqual(await resolveSessionSecurity(winStorage('v10'), 'disabled', { platform: 'win32' }), { mode: 'memory', reason: 'runtime_unprotected' });
  // Linux 上 v10 仍是弱后端 peanuts，继续拒绝。
  assert.deepEqual(await resolveSessionSecurity(winStorage('v10'), 'enabled', { platform: 'linux' }), { mode: 'memory', reason: 'weak_backend' });
});
