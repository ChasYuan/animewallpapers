const {test}=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const {FrameJpeg,jpegWorld,validJpegRequest,CHUNK}=require('../desktop/frame-jpeg.cjs');
const {SessionApi}=require('../desktop/session-api.cjs');
const source=(rid=1,bytes=3)=>({rid,site:'konachan',url:'https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg',bytes});
function realm(fetch) {
  const context=vm.createContext({fetch,URL,TextEncoder,AbortController,setTimeout,clearTimeout,location:{origin:'https://konachan.com'}});
  Object.defineProperty(context,'document',{get(){assert.fail('不得读取DOM');}});
  const isolated={},win={isDestroyed:()=>false,webContents:{session:isolated,getURL:()=> 'https://konachan.com/post.json?page=1&limit=1',
    isLoadingMainFrame:()=>false,executeJavaScriptInIsolatedWorld:async(_world,scripts)=>vm.runInContext(scripts[0].code,context)}};
  return {context,isolated,win,transport:new FrameJpeg({windowForSite:()=>win}),
    run:(operation,request=source(),expiresAt=Date.now()+20_000)=>vm.runInContext(`(${jpegWorld.toString()})(${JSON.stringify({request,operation,expiresAt})})`,context)};
}
test('JPEG主进程与独立世界拒绝其他媒体、跨站、凭据和无界声明，不发送非法请求',async()=>{
  assert.equal(validJpegRequest(source()),true);
  for(const patch of [{site:'yandere'},{bytes:0},{bytes:20*1024*1024+1},{rid:0},{url:source().url+'?x=1'},
    {url:source().url.replace('/jpeg/','/image/')},{url:source().url.replace('konachan.com/','evil.invalid/')},
    {url:source().url.replace('fixture','%2fprivate')},{url:source().url.replace('https://','https://user:secret@')}]) {
    const request={...source(),...patch};assert.equal(validJpegRequest(request),false);
    assert.equal((await realm(()=>assert.fail('非法请求不能联网')).run('open',request)).kind,'protocol');
  }
});
test('JPEG逐块返回二进制、不超过64KiB，强制凭据／重定向策略并完整关闭reader',async()=>{
  const bytes=new Uint8Array(CHUNK*2+5);bytes.fill(7);let cancelled=0,calls=0;
  const r=realm(async(url,init)=>{calls++;assert.equal(url,source().url);assert.equal(init.credentials,'include');assert.equal(init.redirect,'error');
    return new Response(new ReadableStream({start(c){c.enqueue(bytes);c.close();},cancel(){cancelled++;}}),{headers:{'content-type':'image/jpeg'}});});
  const chunks=[];const result=await r.transport.read(source(1,bytes.length),{isolated:r.isolated,signal:new AbortController().signal,onChunk:async c=>chunks.push(c)});
  assert.deepEqual(result,{kind:'ready'});assert.equal(calls,1);assert.deepEqual(chunks.map(b=>b.length),[CHUNK,CHUNK,5]);
  assert.deepEqual(Buffer.concat(chunks),Buffer.from(bytes));
  assert.equal(vm.runInContext('globalThis.__animewallpaperJpegV1.size',r.context),0);
});
test('JPEG响应挑战、HTML、重定向和声明不符不返回图片块，超限不会截断为成功',async()=>{
  for(const [status,headers,bytes,kind] of [[403,{},3,'restricted'],[200,{'cf-mitigated':'challenge'},3,'challenge'],
    [200,{'content-type':'text/html'},3,'unexpected_response'],[302,{},3,'redirect'],
    [200,{'content-length':'4'},3,'limit'],[200,{},4,'limit'],[200,{},2,'contract']]) {
    const r=realm(async()=>new Response(new Uint8Array(bytes),{status,headers:{'content-type':'image/jpeg',...headers}}));
    const chunks=[];const result=await r.transport.read(source(),{isolated:r.isolated,signal:new AbortController().signal,onChunk:async c=>chunks.push(c)});
    assert.equal(result.kind,kind);assert.ok(Buffer.concat(chunks).length<=3);
  }
});
test('JPEG取消唤醒挂起reader，迟到取消不积累墓碑；先到取消阻止迟到open',async()=>{
  let started,cancelled=0;
  const r=realm(async()=>new Response(new ReadableStream({start(){started=true;},cancel(){cancelled++;}}),{headers:{'content-type':'image/jpeg'}}));
  const controller=new AbortController();const reading=r.transport.read(source(),{isolated:r.isolated,signal:controller.signal,onChunk:()=>assert.fail('没有正文')});
  while(!started)await new Promise(resolve=>setTimeout(resolve,1));
  controller.abort('cancelled');assert.equal((await reading).kind,'cancelled');assert.equal(cancelled,1);
  await r.run('cancel');assert.equal(vm.runInContext('globalThis.__animewallpaperJpegV1.size',r.context),0);
  const end=Date.now()+20_000;await r.run('cancel',source(2),end);
  assert.equal((await r.run('open',source(2),end)).kind,'cancelled');
});
test('JPEG与元数据共享每站2／全局4额度，取消清理完成前不能归还，挑战保留原分类',async()=>{
  let finish;const isolated={};
  const api=new SessionApi({sessionForSite:()=>isolated,jpegTransport:{read:(_request,{signal})=>new Promise(resolve=>{
    signal.addEventListener('abort',()=>{finish=()=>resolve({kind:'cancelled'});},{once:true});})}});
  const a=api.readJpeg(source(),()=>{}),b=api.readJpeg(source(2),()=>{});
  assert.equal((await api.read({rid:3,site:'konachan',url:'https://konachan.com/post.json?page=1&limit=1'})).kind,'busy');
  api.cancel(source());assert.equal(api.requests.size,2);const complete=finish;api.cancel(source(2));const other=finish;
  complete();other();await Promise.all([a,b]);assert.equal(api.requests.size,0);
  api.jpegTransport={read:async()=>({kind:'challenge'})};assert.equal((await api.readJpeg(source(4),()=>{})).kind,'challenge');
  assert.equal((await api.readJpeg(source(5),()=>assert.fail('暂停不读取'))).kind,'challenge');
  assert.equal(api.resume('konachan'),true);
});
