if (process.platform !== 'linux') {
  const { test } = require('node:test');
  test('原生正文 RLIMIT_FSIZE 边界实验（仅 Linux）', { skip: 'Windows 无 /proc/self/limits 与 RLIMIT_FSIZE' }, () => {});
  return;
}
const {spawnSync} = require('node:child_process');
const {KonachanApiBody, limitedFiles, fileLimit, responseKind, DISK_LIMIT} = require('./konachan-api-body.cjs');
// 只限制专用测试子进程，不修改npm或宿主的限制。
if (!limitedFiles()) {
  const assert=require('node:assert/strict'),fs=require('node:fs');
  const before=fs.readFileSync('/proc/self/limits','utf8');
  const restore=fileLimit();assert.equal(limitedFiles(),true);restore();
  assert.equal(fs.readFileSync('/proc/self/limits','utf8'),before,'必须恢复本进程原上限且不改硬上限');
  // 授权阶段构造传输器不设置上限；避免再次限制字体初始化。
  new KonachanApiBody({webContents:{session:{webRequest:{onHeadersReceived(){}}}}},'/unused');
  assert.equal(fs.readFileSync('/proc/self/limits','utf8'),before);
  const child = spawnSync('python3',['-c',
    'import os,resource,sys; resource.setrlimit(resource.RLIMIT_FSIZE,(8388608,8388608)); os.execv(sys.argv[1],[sys.argv[1],sys.argv[2]])',
    process.execPath,__filename],{stdio:'inherit'});
  process.exit(child.status ?? 1);
}
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const {join} = require('node:path');
const {tmpdir} = require('node:os');
const {EventEmitter} = require('node:events');
const {API_AUTHORIZATION_URL} = require('../desktop/browser-role.cjs');
const request = {rid:1,site:'konachan',url:API_AUTHORIZATION_URL};
const headers = (statusCode=200,responseHeaders={'Content-Type':['application/json']}) =>
  ({url:API_AUTHORIZATION_URL,statusCode,responseHeaders});
function fixture(t) {
  const root=fs.mkdtempSync(join(tmpdir(),'animewallpaper-body-test-'));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  const isolated = new EventEmitter(), calls=[];
  isolated.webRequest={onHeadersReceived(_filter,callback){isolated.headers=callback;}};
  const contents={session:isolated,getURL:()=>API_AUTHORIZATION_URL,isLoadingMainFrame:()=>false,
    downloadURL:url=>calls.push(url)};
  const win={webContents:contents,isDestroyed:()=>false};
  const api=new KonachanApiBody(win,root);
  return {api,isolated,contents,calls,root,header(details=headers()) {
    let decision;isolated.headers(details,value=>{decision=value;});return decision;
  }};
}
function item(contents,body=Buffer.from('[]')) {
  const value=new EventEmitter();
  Object.assign(value,{getURL:()=>API_AUTHORIZATION_URL,getURLChain:()=>[API_AUTHORIZATION_URL],
    getMimeType:()=> 'application/json',getTotalBytes:()=>0,getReceivedBytes:()=>body.length,
    setSavePath:path=>{value.path=path;},cancel:()=>{value.cancelled=true;value.emit('done',{},'cancelled');},
    complete:()=>{fs.writeFileSync(value.path,body);value.emit('done',{},'completed');}});
  return value;
}
test('原生正文实验要求当前子进程实际具备8MiB文件上限', () => {
  assert.equal(limitedFiles(),true); assert.equal(DISK_LIMIT,8*1024*1024);
});
test('输入probe前不拦人工授权页的JSON或挑战响应，关闭后仍拒绝迟到响应', t => {
  const f=fixture(t);
  assert.deepEqual(f.header(),{});
  assert.deepEqual(f.header(headers(403,{'Cf-Mitigated':['challenge']})),{});
  assert.equal(f.calls.length,0);
  f.api.close();assert.deepEqual(f.header(),{cancel:true});
});
test('固定请求及JSON头／文件边界通过后返回原始正文，清理临时文件且不允许重试', async t => {
  const f=fixture(t),pending=f.api.read(request);
  assert.deepEqual(f.calls,[API_AUTHORIZATION_URL]);assert.deepEqual(f.header(),{});
  const download=item(f.contents,Buffer.from('[{"id":42}]'));
  assert.equal(f.api.accept(download,f.contents),true);download.complete();
  assert.deepEqual(await pending,{kind:'ready',body:'[{"id":42}]'});
  assert.equal(f.api.bytes,11);assert.deepEqual(fs.readdirSync(f.root),[]);
  assert.equal((await f.api.read({...request,rid:2})).kind,'protocol');
});
test('非固定请求和非API顶层上下文在网络前拒绝', async t => {
  for(const change of [{site:'yandere'},{url:API_AUTHORIZATION_URL+'&tags=other'},{method:'POST'}]) {
    const f=fixture(t);assert.equal((await f.api.read({...request,...change})).kind,'protocol');assert.equal(f.calls.length,0);
  }
  const f=fixture(t);f.contents.getURL=()=> 'https://konachan.com/user/home';
  assert.equal((await f.api.read(request)).kind,'cancelled');assert.equal(f.calls.length,0);
});
test('挑战／重定向／非JSON／声明超限在下载前取消，不回显头或正文', async t => {
  for(const [response,kind] of [
    [headers(403,{'Cf-Mitigated':['challenge']}),'challenge'],
    [headers(302,{'Location':['https://private.invalid']}),'redirect'],
    [headers(200,{'Content-Type':['text/html']}),'unexpected_response'],
    [headers(200,{'Content-Type':['application/json'],'Content-Length':['2097153']}),'limit'],
  ]) {
    const f=fixture(t),pending=f.api.read(request);assert.deepEqual(f.header(response),{cancel:true});
    assert.deepEqual(await pending,{kind,body:''});assert.deepEqual(fs.readdirSync(f.root),[]);
    assert.equal(f.api.accept(item(f.contents),f.contents),false);
  }
  assert.equal(responseKind(headers(200,{'Content-Type':['application/json'],'content-type':['text/html']})),'unexpected_response');
});
test('原生下载必须绑定同窗口、单跳JSON和头回执；无关下载仍拒绝', async t => {
  const f=fixture(t),pending=f.api.read(request),download=item(f.contents);
  assert.equal(f.api.accept(download,f.contents),false);f.header();
  assert.equal(f.api.accept(download,{}),false);
  download.getURLChain=()=>[API_AUTHORIZATION_URL,API_AUTHORIZATION_URL];
  assert.equal(f.api.accept(download,f.contents),false);
  f.api.close();assert.equal((await pending).kind,'cancelled');
});
test('取消拒绝迟到响应及落盘，流超限保留limit分类，坏UTF8／非数组拒绝', async t => {
  const f=fixture(t),pending=f.api.read(request);f.api.cancel(request);
  assert.equal((await pending).kind,'cancelled');assert.deepEqual(f.header(),{cancel:true});
  assert.equal(f.api.accept(item(f.contents),f.contents),false);
  const g=fixture(t),large=g.api.read(request);g.header();
  const download=item(g.contents);download.getReceivedBytes=()=>2097153;
  assert.equal(g.api.accept(download,g.contents),true);download.emit('updated');
  assert.equal((await large).kind,'limit');assert.equal(download.cancelled,true);
  for(const body of [Buffer.from([0xff]),Buffer.from('{}')]) {
    const h=fixture(t),bad=h.api.read(request);h.header();const value=item(h.contents,body);
    assert.equal(h.api.accept(value,h.contents),true);value.complete();assert.equal((await bad).kind,'contract');
  }
});
test('完整文件仍校验解压后大小，符号链接不跟随', async t => {
  const f=fixture(t),pending=f.api.read(request);f.header();
  const download=item(f.contents,Buffer.alloc(2097153));f.api.accept(download,f.contents);download.complete();
  assert.equal((await pending).kind,'limit');
  const g=fixture(t),linked=g.api.read(request);g.header();const value=item(g.contents);g.api.accept(value,g.contents);
  const other=join(g.root,'other');fs.writeFileSync(other,'[]');fs.symlinkSync(other,value.path);
  value.emit('done',{},'completed');assert.equal((await linked).kind,'contract');assert.equal(fs.readFileSync(other,'utf8'),'[]');
});
