const { test } = require('node:test');
const assert = require('node:assert/strict');
const { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync, renameSync, symlinkSync } = require('node:fs');
const { join } = require('node:path');
const { tmpdir } = require('node:os');
const { createHash } = require('node:crypto');
const { loadLayout, digestFile, MAX_BUILD_FILE_BYTES } = require('../desktop/layout.cjs');
const { verifyIdentity } = require('../desktop/worker.cjs');
const { RecoveryWindows } = require('../desktop/recovery.cjs');
const { workerFilename, allowedRuntimeArgs } = require('../desktop/platform.cjs');
test('随包恢复窗口只继承本平台允许的安全沙箱参数，不接受禁用沙箱或调试参数',()=>{
  const options={executable:'/fixed/electron',entry:'/fixed/main.cjs',current:()=>true};
  const allowed = process.platform === 'linux' ? ['--disable-setuid-sandbox'] : [];
  assert.deepEqual(new RecoveryWindows({...options,runtimeArgs:allowed}).runtimeArgs,allowed);
  assert.equal(allowedRuntimeArgs(['--disable-setuid-sandbox'], 'linux'), true);
  assert.equal(allowedRuntimeArgs(['--disable-setuid-sandbox'], 'win32'), false);
  const forbidden = [['--no-sandbox'],['--remote-debugging-port=9222'],['--disable-setuid-sandbox','--no-sandbox'],null];
  if (process.platform !== 'linux') forbidden.push(['--disable-setuid-sandbox']);
  for(const runtimeArgs of forbidden)
    assert.throws(()=>new RecoveryWindows({...options,runtimeArgs}));
});
function fixture(t, packaged = false) {
  const root = mkdtempSync(join(tmpdir(), 'desktop-delivery-'));
  t.after(() => rmSync(root, {recursive:true,force:true}));
  const worker = packaged ? `worker/${workerFilename()}` : `.tools/target/debug/${workerFilename()}`;
  const ui = packaged ? 'ui' : '.tools/electron-debug-ui';
  const files = {};
  for (const name of [worker,`${ui}/index.html`,`${ui}/assets/index.js`,`${ui}/assets/brand-tile-fixture.png`,'desktop/main.cjs','desktop/preload.cjs',
    'desktop/browser-role.cjs']) {
    const path=join(root,name);mkdirSync(join(path,'..'),{recursive:true});writeFileSync(path,name);
    files[name]=createHash('sha256').update(name).digest('hex');
  }
  const manifest={v:1,profile:packaged?'release':'debug',identifier:'io.github.ChasYuan.animewallpaper.electron-trial',version:'1.0.3',files};
  const path=join(root,packaged?'desktop-distribution.json':'.tools/desktop-build-debug.json');
  const save=()=>writeFileSync(path,JSON.stringify(manifest));save();
  return {root,path,manifest,save,worker,ui};
}
test('开发入口只接受完整同版构建，源文件／worker／界面变化和错误配置拒绝启动', t=>{
  const f=fixture(t);
  assert.equal(loadLayout(f.root,'debug').worker,join(f.root,f.worker));
  assert.throws(()=>loadLayout(f.root,'release'));
  assert.throws(()=>loadLayout(f.root,'../../escape'));
  writeFileSync(join(f.root,f.ui,'assets/extra.js'),'extra');
  assert.throws(()=>loadLayout(f.root,'debug'),/desktop_build_extra_asset/);rmSync(join(f.root,f.ui,'assets/extra.js'));
  for(const name of [f.worker,`${f.ui}/assets/index.js`,'desktop/main.cjs']){
    const path=join(f.root,name),original=readFileSync(path);
    writeFileSync(path,'changed');assert.throws(()=>loadLayout(f.root,'debug'),/desktop_build_changed/);writeFileSync(path,original);
  }
  delete f.manifest.files[f.worker];f.save();assert.throws(()=>loadLayout(f.root,'debug'),/desktop_build_incomplete/);
});
test('窗口品牌图来自已核验构建，开发与随包路径都不依赖源码位置', t => {
  for (const packaged of [false, true]) {
    const f = fixture(t, packaged);
    const profile = packaged ? 'release' : 'debug';
    const icon = `${f.ui}/assets/brand-tile-fixture.png`;
    assert.equal(loadLayout(f.root, profile).icon, join(f.root, icon));
    const body = readFileSync(join(f.root, icon));
    writeFileSync(join(f.root, icon), 'changed');
    assert.throws(() => loadLayout(f.root, profile), /desktop_build_changed/);
    writeFileSync(join(f.root, icon), body);
    const duplicate = `${f.ui}/assets/brand-tile-duplicate.png`;
    writeFileSync(join(f.root, duplicate), body);
    f.manifest.files[duplicate] = createHash('sha256').update(body).digest('hex'); f.save();
    assert.throws(() => loadLayout(f.root, profile), /desktop_build_icon/);
    delete f.manifest.files[duplicate]; rmSync(join(f.root, duplicate));
    delete f.manifest.files[icon]; rmSync(join(f.root, icon)); f.save();
    assert.throws(() => loadLayout(f.root, profile), /desktop_build_icon/);
  }
});
test('宿主目录漏列或残留模块拒绝启动', t => {
  const f = fixture(t);
  writeFileSync(join(f.root, 'desktop/session-policy.cjs'), 'fixture');
  assert.throws(() => loadLayout(f.root, 'debug'), /desktop_build_extra_module/);
  f.manifest.files['desktop/session-policy.cjs'] = createHash('sha256').update('fixture').digest('hex');
  f.save();
  assert.equal(loadLayout(f.root, 'debug').packaged, false);
});
test('随包布局与位置无关，拒绝越界路径、符号链接及损坏清单', t=>{
  const f=fixture(t,true);
  assert.equal(loadLayout(f.root).packaged,true);
  const original=join(f.root,'desktop/main.cjs'),moved=original+'.real';
  renameSync(original,moved);symlinkSync(moved,original);
  assert.throws(()=>loadLayout(f.root),/desktop_build_path/);rmSync(original);renameSync(moved,original);
  f.manifest.files['../escape']='a'.repeat(64);f.save();assert.throws(()=>loadLayout(f.root),/desktop_build_path/);
  writeFileSync(f.path,'{invalid');assert.throws(()=>loadLayout(f.root));
});
test('布局摘要分块读取完整文件，空文件兼容，超大稀疏文件在读取前拒绝', t=>{
  const {openSync,closeSync,ftruncateSync}=require('node:fs');
  const f=fixture(t),path=join(f.root,'body');
  const body=Buffer.alloc(3*64*1024+7,42);writeFileSync(path,body);
  assert.equal(digestFile(path),createHash('sha256').update(body).digest('hex'));
  writeFileSync(path,'');assert.equal(digestFile(path),createHash('sha256').digest('hex'));
  const fd=openSync(path,'r+');try{ftruncateSync(fd,MAX_BUILD_FILE_BYTES+1);}finally{closeSync(fd);}
  assert.throws(()=>digestFile(path),/desktop_build_file_limit/);
});
test('启动和构建共用严格运行身份核对，摘要／版本／大小或附加字段不符均拒绝',async()=>{
  const expected={version:'1.0.3',sha256:'a'.repeat(64),bytes:333*1024*1024};
  let observed=expected;
  const worker={request:async command=>{assert.equal(command,'get_running_build');return {result:observed};}};
  assert.deepEqual(await verifyIdentity(worker,expected),expected);
  for(const value of [null,{}, {...expected,version:'old'}, {...expected,sha256:'b'.repeat(64)},
    {...expected,bytes:expected.bytes+1}, {...expected,path:'/arbitrary'}, {...expected,bytes:513*1024*1024}]) {
    observed=value;await assert.rejects(verifyIdentity(worker,expected),/desktop_worker_build_mismatch/);
  }
});
