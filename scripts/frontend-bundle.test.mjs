import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { relativeFile, moduleIdentity, bundleInventory, verifyDist, installedPackages, parseArguments, readBinaryIdentity, sourceSnapshot, audit } from './audit_frontend_bundle.mjs';

function fixture(t) {
  const root=fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(),'animewallpaper-bundle-test-')));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  return root;
}
const chunk=(root,changes={})=>({type:'chunk',fileName:'assets/app.js',code:'export const answer=42;',modules:{[path.join(root,'src/App.svelte')]:{renderedLength:23}},...changes});
const asset={type:'asset',fileName:'index.html',source:'<html></html>'};

test('模块图绑定相对文件身份、作用域包及渲染条目，不输出宿主绝对路径',()=>{
  const root='/project';
  const npm=path.join(root,'node_modules/@scope/runtime/index.js');
  const result=bundleInventory({output:[chunk(root,{modules:{[npm]:{renderedLength:23},[root+'/src/App.svelte?svelte&type=style']:{renderedLength:0}}}),asset]},root);
  assert.deepEqual(Object.keys(result.files).sort(),['assets/app.js','index.html']);
  assert.equal(result.moduleCount,2);
  const modules=result.chunks[0].modules;
  assert.equal(modules[0].packagePath,'node_modules/@scope/runtime');
  assert.equal(modules[1].renderedLength,0);
  assert.match(modules[1].querySha256,/^[a-f0-9]{64}$/);
  assert.ok(!JSON.stringify(result).includes(root));
});

test('虚拟模块与路径查询不回显绝对路径，未知虚拟项不被当成npm包',()=>{
  assert.deepEqual(moduleIdentity('\0vite/modulepreload-polyfill.js','/project'),{kind:'virtual',id:'virtual:vite/modulepreload-polyfill.js'});
  const hidden=moduleIdentity('\0/private/fixture/opaque','/project');
  assert.equal(hidden.kind,'virtual');assert.match(hidden.id,/^virtual:sha256:[a-f0-9]{64}$/);
  const query=moduleIdentity('/project/src/App.svelte?private=/private/fixture','/project');
  assert.ok(!JSON.stringify(query).includes('/private/fixture'));
  for(const id of ['/outside/module.js','/project/../private.js','relative/module.js','',undefined])assert.throws(()=>moduleIdentity(id,'/project'));
});

test('非预期输出、缺模块信息和未知渲染长度不能冒充有效图',()=>{
  const root='/project';
  for(const result of [[],{}, {output:[]},{output:[asset]},{output:[chunk(root,{modules:null})]},
    {output:[chunk(root,{modules:{}})]},{output:[chunk(root,{modules:{[root+'/src/app.ts']:{}}})]},
    {output:[chunk(root,{modules:{[root+'/src/app.ts']:{renderedLength:-1}}})]},
    {output:[chunk(root,{modules:{[root+'/src/app.ts']:{renderedLength:Infinity}}})]},
    {output:[chunk(root),chunk(root)]},{output:Array(65).fill(asset)}])assert.throws(()=>bundleInventory(result,root));
});

test('构建输出路径拒绝逃逸与畸形内容，特殊对象键不会丢失摘要',()=>{
  for(const file of ['../escape','/absolute','a/../b','a//b','./a','a\\b','a\0b','',null])assert.throws(()=>relativeFile(file));
  for(const entry of [{type:'asset',fileName:'bad.bin',source:{}},{type:'asset',fileName:'empty',source:''},{type:'unknown',fileName:'other',source:'test'}]) {
    assert.throws(()=>bundleInventory({output:[chunk('/project'),entry]},'/project'));
  }
  const result=bundleInventory({output:[chunk('/project'),{...asset,fileName:'__proto__'}]},'/project');
  assert.equal(Object.hasOwn(result.files,'__proto__'),true);
  assert.ok(JSON.parse(JSON.stringify(result.files)).__proto__.sha256);
});

test('现有dist须逐文件逐字节匹配，差异、额外文件和链接均拒绝且不改原件',t=>{
  const root=fixture(t),dist=path.join(root,'dist');fs.mkdirSync(path.join(dist,'assets'),{recursive:true});
  const app=path.join(dist,'assets/app.js'),html=path.join(dist,'index.html');
  const output=[chunk(root),asset],inventory=bundleInventory({output},root);
  fs.writeFileSync(app,output[0].code);fs.writeFileSync(html,asset.source);
  verifyDist(dist,inventory.files);
  fs.writeFileSync(app,'changed');assert.throws(()=>verifyDist(dist,inventory.files),/dist_bytes_differ/);assert.equal(fs.readFileSync(app,'utf8'),'changed');
  fs.writeFileSync(app,output[0].code);
  const extra=path.join(dist,'private.txt');fs.writeFileSync(extra,'keep');assert.throws(()=>verifyDist(dist,inventory.files),/file_set/);assert.equal(fs.readFileSync(extra,'utf8'),'keep');fs.unlinkSync(extra);
  fs.unlinkSync(html);fs.symlinkSync(app,html);assert.throws(()=>verifyDist(dist,inventory.files),/unsafe_dist/);assert.ok(fs.existsSync(app));
});

test('模块图包身份必须匹配已安装清单和精确锁路径，不从包名猜版本',t=>{
  const root=fixture(t),name='@scope/runtime',packagePath='node_modules/'+name;
  fs.mkdirSync(path.join(root,packagePath),{recursive:true});
  const manifest=path.join(root,packagePath,'package.json');fs.writeFileSync(manifest,JSON.stringify({name,version:'1.2.3'}));
  const inventory=bundleInventory({output:[chunk(root,{modules:{[path.join(root,packagePath,'index.js')]:{renderedLength:12}}})]},root);
  const lock={packages:{[packagePath]:{version:'1.2.3'}}};
  const [bound]=installedPackages(inventory,root,lock);
  assert.equal(bound.name,name);assert.equal(bound.version,'1.2.3');assert.equal(bound.renderedModuleEntries,1);assert.match(bound.manifestSha256,/^[a-f0-9]{64}$/);
  assert.throws(()=>installedPackages(inventory,root,{packages:{}}),/package_lock_mismatch/);
  assert.throws(()=>installedPackages(inventory,root,{packages:{[packagePath]:{version:'1.2.4'}}}),/package_lock_mismatch/);
  fs.writeFileSync(manifest,JSON.stringify({name:'other',version:'1.2.3'}));assert.throws(()=>installedPackages(inventory,root,lock),/package_lock_mismatch/);
  const other=path.join(root,'other.json');fs.renameSync(manifest,other);fs.symlinkSync(other,manifest);assert.throws(()=>installedPackages(inventory,root,lock),/linked_audit_input/);
});

test('旧程序和诊断程序在启动CLI前拒绝',t=>{
  const root=fixture(t),binary=path.join(root,'candidate');
  const header=Buffer.alloc(20);Buffer.from([0x7f,0x45,0x4c,0x46,2]).copy(header);header.writeUInt16LE(62,18);
  for(const body of [Buffer.from(''),Buffer.from('ordinary'),header,
    Buffer.concat([header,Buffer.from('ANIMEWALLPAPER_BUILD_INFO_V1 M0_SMOKE_START')]),
    Buffer.concat([header,Buffer.from('ANIMEWALLPAPER_BUILD_INFO_V1 ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1')])]) {
    fs.writeFileSync(binary,body);
    assert.throws(()=>readBinaryIdentity(binary,'0.1.0'),/ordinary_linux_binary_required/);
  }
});

test('输出只允许新专属目录，错误参数不会覆盖旧报告或运行程序',async t=>{
  const root=fixture(t),runtime=path.join(root,'.tools/runtime');fs.mkdirSync(runtime,{recursive:true});
  const binary=path.join(root,'candidate');fs.writeFileSync(binary,'do not execute');
  const output=path.join(runtime,'frontend-bundle-audit-test');
  assert.deepEqual(parseArguments(['--output',output,'--binary',binary],root),{output,binary});
  assert.deepEqual(parseArguments(['--output',output,'--frontend-only'],root),{output,binary:null});
  for (const args of [['--output',output,'--binary',binary,'--frontend-only'],['--frontend-only','--output',output],['--output',output,'--frontend-only','--frontend-only']]) assert.throws(()=>parseArguments(args,root));
  for(const args of [[],['--output',output,'--output',output],['--unknown',output],['--output',path.join(root,'outside')],['--output',output,'--binary','/outside/binary']])assert.throws(()=>parseArguments(args,root));
  fs.mkdirSync(output);const report=path.join(output,'report.json');fs.writeFileSync(report,'keep report');
  assert.throws(()=>parseArguments(['--output',output,'--binary',binary],root),/new_dedicated/);
  await assert.rejects(audit({output,binary},root),/new_dedicated/);
  assert.equal(fs.readFileSync(report,'utf8'),'keep report');
});

test('当前模块图绑定全部src输入和配置，源文件变更／新增可见且不跟随链接',t=>{
  const root=fixture(t);
  for(const file of ['index.html','package.json','package-lock.json','src-tauri/Cargo.toml','src-tauri/tauri.conf.json','vite.config.ts',
    'scripts/release-info.mjs','scripts/verify_npm_provenance.mjs','scripts/audit_frontend_bundle.mjs','src/App.svelte','src/lib/text.ts']) {
    fs.mkdirSync(path.dirname(path.join(root,file)),{recursive:true});fs.writeFileSync(path.join(root,file),'fixture '+file);
  }
  const initial=sourceSnapshot(root);
  fs.writeFileSync(path.join(root,'src/App.svelte'),'changed');
  assert.notEqual(sourceSnapshot(root)['src/App.svelte'],initial['src/App.svelte']);
  fs.writeFileSync(path.join(root,'src/lib/new.ts'),'new input');
  assert.equal(Object.keys(sourceSnapshot(root)).length,Object.keys(initial).length+1);
  fs.symlinkSync(path.join(root,'package.json'),path.join(root,'src/private-link'));
  assert.throws(()=>sourceSnapshot(root),/unsafe_source_entry/);
});
