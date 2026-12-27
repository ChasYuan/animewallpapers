const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const {apiWorld,FrameApi,WORLD} = require('../desktop/frame-api.cjs');
const {SessionApi,MAX_BYTES} = require('../desktop/session-api.cjs');
const request = (rid=1,site='konachan') => ({rid,site,url:`https://${site==='konachan'?'konachan.com':'yande.re'}/post.json?page=1&limit=1`});
function realm(fetch,origin='https://konachan.com') {
  const context = vm.createContext({fetch,URL,TextEncoder,TextDecoder,AbortController,setTimeout,clearTimeout,
    location:{origin}});
  Object.defineProperty(context,'document',{get(){assert.fail('不得读取DOM');}});
  return {context,execute:code=>vm.runInContext(code,context),run:(operation='read',value=request(),expiresAt=Date.now()+20_000)=>
    vm.runInContext(`(${apiWorld.toString()})(${JSON.stringify({request:value,operation,expiresAt})})`,context)};
}
const json = body=>new Response(body ?? '[{"id":42}]',{headers:{'Content-Type':'application/json'}});
test('宿主验证的极大编号不影响后续业务与重复验证',async()=>{
  let calls=0;
  const r=realm(async()=>{calls++;return json();});
  const isolated={};
  const contents={session:isolated,getURL:()=>request().url,isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:(_world,scripts)=>r.execute(scripts[0].code)};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false})});
  for(const rid of [Number.MAX_SAFE_INTEGER,1,Number.MAX_SAFE_INTEGER-1,2]) {
    assert.equal((await transport.read(request(rid),{isolated,signal:new AbortController().signal})).kind,'ready');
  }
  assert.equal(calls,4);
});
test('受控API写回绑定隔离世界认证账号与代次，派生秘密及私有回执不跨出',async()=>{
  const calls=[],hash='a'.repeat(40);
  const r=realm(async(url,options)=>{
    calls.push({url,options});
    if(url.endsWith('/user/check.json'))return json(JSON.stringify({success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:hash}));
    assert.equal(url,'https://konachan.com/post/vote.json');assert.equal(options.method,'POST');
    assert.equal(options.credentials,'include');assert.equal(options.redirect,'error');
    assert.equal(options.body,`id=8&score=3&login=fixture&password_hash=${hash}`);
    return json(JSON.stringify({success:true,voted_by:{private:true},pass_hash:hash}));
  });
  const run=(request,extra={})=>r.execute(`(${apiWorld.toString()})(${JSON.stringify({request,operation:'read',expiresAt:Date.now()+20000,allowVotes:true,...extra})})`);
  const auth={...request(1),url:'https://konachan.com/user/check.json',generation:7};
  const credential={username:'fixture',password:'synthetic_private'};
  assert.doesNotMatch((await run(auth,{accountCredential:credential})).body,/pass_hash|user_info|aaaa/);
  const vote={rid:2,site:'konachan',url:'https://konachan.com/post/vote.json',purpose:'account_vote',generation:7,
    vote:{accountId:7,sessionGeneration:7,postId:8,baseVote:0,targetVote:3}};
  assert.equal((await run({...vote,vote:{...vote.vote,accountId:9}})).kind,'login');
  assert.equal(calls.length,1);
  assert.equal((await run({...vote,generation:8,vote:{...vote.vote,sessionGeneration:8}})).kind,'login');
  assert.equal((await run(vote,{allowVotes:false})).kind,'protocol');assert.equal(calls.length,1);
  const sent=await run(vote);assert.deepEqual(JSON.parse(sent.body),{success:true});assert.equal(calls.length,2);
  assert.equal((await run(vote)).kind,'cancelled');assert.equal(calls.length,2,'同rid不自动补发');
  await run({...auth,rid:3,generation:9},{accountCredential:credential});
  assert.equal((await run({...vote,rid:4})).kind,'login');
  const readonly=realm(async()=>json(JSON.stringify({success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:hash})));
  const exec=(request,extra={})=>readonly.execute(`(${apiWorld.toString()})(${JSON.stringify({request,operation:'read',expiresAt:Date.now()+20000,...extra})})`);
  await exec(auth,{accountCredential:credential});
  assert.equal((await exec(vote,{allowVotes:true})).kind,'login','普通只读认证不留写回秘密');
});
test('写回正文限16KiB，挑战／重定向停止且不换路重发',async()=>{
  for(const [response,kind] of [[new Response('',{status:403,headers:{'cf-mitigated':'challenge'}}),'challenge'],
    [new Response('',{status:302,headers:{location:'https://other.test'}}),'redirect'],[json(' '.repeat(16385)),'limit']]) {
    let count=0;
    const r=realm(async()=>++count===1?json(JSON.stringify({success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:'b'.repeat(40)})):response);
    const run=(request,extra={})=>r.execute(`(${apiWorld.toString()})(${JSON.stringify({request,operation:'read',expiresAt:Date.now()+20000,allowVotes:true,...extra})})`);
    await run({rid:1,site:'konachan',url:'https://konachan.com/user/check.json',generation:2},{accountCredential:{username:'fixture',password:'synthetic'}});
    const vote={rid:2,site:'konachan',url:'https://konachan.com/post/vote.json',purpose:'account_vote',generation:2,
      vote:{accountId:7,sessionGeneration:2,postId:8,baseVote:0,targetVote:3}};
    assert.equal((await run(vote)).kind,kind);assert.equal(count,2);
  }
});
test('写回取消后迟到成功只返回取消，不重发或把私有回执交给Rust',async()=>{
  let count=0,release;
  const r=realm(async()=>++count===1?json(JSON.stringify({success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:'b'.repeat(40)}))
    :new Promise(resolve=>release=resolve));
  const run=(request,extra={})=>r.execute(`(${apiWorld.toString()})(${JSON.stringify({request,operation:'read',expiresAt:Date.now()+20000,allowVotes:true,...extra})})`);
  await run({rid:1,site:'konachan',url:'https://konachan.com/user/check.json',generation:2},{accountCredential:{username:'fixture',password:'synthetic'}});
  const vote={rid:2,site:'konachan',url:'https://konachan.com/post/vote.json',purpose:'account_vote',generation:2,
    vote:{accountId:7,sessionGeneration:2,postId:8,baseVote:0,targetVote:3}};
  const pending=run(vote);assert.equal(typeof release,'function');
  assert.equal((await run(vote,{operation:'cancel'})).kind,'cancelled');release(json('{"success":true,"private":"discard"}'));
  const result=await pending;assert.equal(result.kind,'cancelled');assert.equal(result.body,'');
  assert.equal((await run(vote)).kind,'cancelled');assert.equal(count,2);
});
test('显式Session建立仅在成功身份后调用固定认证API，第二段仍有界、可取消且失败不授予身份',async()=>{
  const target={...request(),url:'https://konachan.com/user/check.json'},credential={username:'synthetic',password:'private&x=y'};
  const valid={success:true,response:'success',exists:true,id:7,name:'synthetic',pass_hash:'a'.repeat(40)};
  for(const [response,kind] of [[json('{"success":true}'),'ready'],[new Response('',{status:403}),'restricted'],
    [json('{"success":false}'),'contract'],[json(' '.repeat(16385)),'limit']]) {
    const calls=[];const r=realm(async(url,options)=>{calls.push(url);
      if(calls.length===1)return json(JSON.stringify(valid));
      assert.equal(url,'https://konachan.com/user/authenticate.json');assert.equal(options.method,'POST');assert.equal(options.redirect,'error');
      assert.equal(options.body,'user%5Bname%5D=synthetic&user%5Bpassword%5D=private%26x%3Dy');return response;});
    const result=await r.execute(`(${apiWorld.toString()})(${JSON.stringify({request:target,operation:'read',expiresAt:Date.now()+20_000,accountCredential:credential,establishSession:true})})`);
    assert.equal(result.kind,kind);assert.equal(calls.length,2);assert.equal(result.body.includes('pass_hash'),false);
  }
  let reading=false,cancelled=0;
  const r=realm(async(url)=>url.endsWith('/user/check.json')?json(JSON.stringify(valid)):
    new Response(new ReadableStream({start(){reading=true;},cancel(){cancelled++;}}),{headers:{'content-type':'application/json'}}));
  const expiresAt=Date.now()+20_000;
  const pending=r.execute(`(${apiWorld.toString()})(${JSON.stringify({request:target,operation:'read',expiresAt,accountCredential:credential,establishSession:true})})`);
  while(!reading)await new Promise(resolve=>setTimeout(resolve,1));
  await r.run('cancel',target,expiresAt);assert.equal((await pending).kind,'cancelled');assert.equal(cancelled,1);
});
test('K个人评分读取固定POST无score、无正文，不因读取动作开放写参数',async()=>{
  const target={...request(),url:'https://konachan.com/post/vote.json?id=8'};
  const r=realm(async(url,options)=>{assert.equal(url,target.url);assert.equal(options.method,'POST');
    assert.equal(options.body,undefined);assert.equal(options.redirect,'error');assert.equal(options.credentials,'include');
    return json('{"success":true,"vote":0}');});
  assert.equal((await r.run('read',target)).kind,'ready');
  for(const suffix of ['&score=0','&score=3','&vote=3']) {
    const bad={...target,url:target.url+suffix};
    assert.equal((await realm(()=>assert.fail('不得发送评分写参数')).run('read',bad)).kind,'protocol');
  }
});
test('K认证负例只允许固定POST空密码，不接输入；敏感或成功响应在隔离世界内拒绝',async()=>{
  const target={...request(),url:'https://konachan.com/user/check.json'};
  const expected={success:true,response:'unknown-user',exists:false,name:'__animewallpaper_missing_account_probe_20261104__'};
  const {validApiRequest,bodyLimit}=require('../desktop/session-api.cjs');
  assert.equal(validApiRequest(target),true);assert.equal(bodyLimit(target),16384);
  const r=realm(async(url,options)=>{assert.equal(url,target.url);assert.equal(options.method,'POST');
    assert.equal(options.body,'username=__animewallpaper_missing_account_probe_20261104__&password=');
    assert.equal(options.redirect,'error');assert.equal(options.credentials,'include');return json(JSON.stringify(expected));});
  assert.equal((await r.run('read',target)).kind,'ready');
  for(const body of [{...expected,pass_hash:'synthetic_secret'},{...expected,response:'success'},
    {...expected,exists:true,id:7},{...expected,name:'other'}, {...expected,success:false}]) {
    const result=await realm(async()=>json(JSON.stringify(body))).run('read',target);
    assert.equal(result.kind,'contract');assert.equal(result.body,'');
  }
  for(const url of [target.url+'?username=x',target.url+'?password=x',target.url.replace('konachan','yande')]) {
    assert.equal(validApiRequest({...target,url}),false);
    assert.equal((await realm(()=>assert.fail('非法认证请求不得联网')).run('read',{...target,url})).kind,'protocol');
  }
  const isolated={fetch:()=>assert.fail('不允许原生fetch认证负例')};
  assert.equal((await new SessionApi({sessionForSite:()=>isolated}).read(target)).kind,'protocol');
  let cancelled=false;
  const stream=new ReadableStream({start(c){c.enqueue(new Uint8Array(16385));},cancel(){cancelled=true;}});
  assert.equal((await realm(async()=>new Response(stream,{headers:{'content-type':'application/json'}})).run('read',target)).kind,'limit');
  assert.equal(cancelled,true);
});
test('显式单次K认证只出有界身份，哈希／user_info不跨隔离世界，密码表单编码且失败不授予身份',async()=>{
  const target={...request(),url:'https://konachan.com/user/check.json'};
  const accountCredential={username:'synthetic',password:'private&x=y'};
  const expected={success:true,response:'success',exists:true,id:7,name:'synthetic'};
  const raw={...expected,pass_hash:'a'.repeat(40),user_info:'private_cookie_material',no_email:true};
  const run=async(response,credential=accountCredential)=>{
    const r=realm(async(url,options)=>{assert.equal(url,target.url);assert.equal(options.method,'POST');
      if(credential===accountCredential)assert.equal(options.body,'username=synthetic&password=private%26x%3Dy');
      return json(JSON.stringify(response));});
    return r.execute(`(${apiWorld.toString()})(${JSON.stringify({request:target,operation:'read',expiresAt:Date.now()+20_000,accountCredential:credential})})`);
  };
  const good=await run(raw);assert.equal(good.kind,'ready');assert.deepEqual(JSON.parse(good.body),expected);
  assert.equal(good.body.includes('private'),false);assert.equal(good.body.includes('pass_hash'),false);
  for(const patch of [{pass_hash:'bad'},{name:'other'},{id:0},{success:false},{extra:'private'}])
    assert.equal((await run({...raw,...patch})).kind,'contract');
  for(const response of ['unknown-user','wrong-password'])assert.deepEqual(JSON.parse((await run({response})).body),{success:false,response:'credentials_rejected'});
  for(const credential of [{...accountCredential,password:''},{...accountCredential,username:'x\n'},
    {...accountCredential,password:'x'.repeat(1025)},{...accountCredential,extra:true}])
    assert.equal((await run(raw,credential)).kind,'protocol');
});
test('原生JPEG头诊断只接受Rust的固定K JPEG声明，响应头一律取消且不取正文',async()=>{
  const {probe,validSource}=require('./konachan-jpeg-headers.cjs');
  const {API_AUTHORIZATION_URL}=require('../desktop/browser-role.cjs');
  const source={site:'konachan',postId:7,bytes:100,url:'https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg'};
  assert.equal(validSource(source),true);
  for(const patch of [{site:'yandere'},{postId:8},{bytes:0},{bytes:8*1024*1024+1},{url:source.url.replace('/jpeg/','/image/')},
    {url:source.url+'?x=1'},{url:source.url.replace('konachan.com/','evil.invalid/')},{url:source.url.replace('fixture','%2fsecret')}])
    assert.equal(validSource({...source,...patch}),false);
  for(const [patch,kind,status=200] of [[{},'image_headers'],[{},'redirect',302],[{},'restricted',403],
    [{'content-type':['text/html']},'unexpected_response'],[{'cf-mitigated':['challenge']},'challenge'],
    [{'content-length':['99']},'unbounded_headers'],[{'content-length':undefined},'unbounded_headers'],
    [{'content-encoding':['gzip']},'unbounded_headers'],[{'transfer-encoding':['chunked']},'unbounded_headers']]) {
    let handler,cancelled=false;
    const win={isDestroyed:()=>false,webContents:{getURL:()=>API_AUTHORIZATION_URL,isLoadingMainFrame:()=>false,
      session:{webRequest:{onHeadersReceived(filter,fn){assert.deepEqual(filter,{urls:[source.url]});handler=fn;}}},
      downloadURL(url,options){assert.equal(url,source.url);assert.equal(options.headers['Accept-Encoding'],'identity');
        handler({url,statusCode:status,responseHeaders:{'content-type':['image/jpeg'],'content-length':['100'],...patch}},value=>{cancelled=value.cancel;});}}};
    const result=await probe(win,source);assert.equal(result.kind,kind);assert.equal(result.bodyRead,false);assert.equal(cancelled,true);
  }
  let late;
  const win={isDestroyed:()=>false,webContents:{getURL:()=>API_AUTHORIZATION_URL,isLoadingMainFrame:()=>false,
    session:{webRequest:{onHeadersReceived(_filter,fn){late=fn;}}},downloadURL(){}}};
  const timed=await probe(win,source,{timeout:1});assert.equal(timed.kind,'timeout');assert.equal(timed.requestAttempted,true);
  let cancelled=false;late({url:source.url,statusCode:200,responseHeaders:{}},value=>{cancelled=value.cancel;});assert.equal(cancelled,true);
});
test('K标签元数据v2只允许固定成对参数，不开放个人评分或其他版本',async()=>{
  const {validApiRequest}=require('../desktop/session-api.cjs');
  const typed={...request(),url:request().url+'&api_version=2&include_tags=1'};
  assert.equal(validApiRequest(typed),true);
  assert.equal((await realm(async()=>json('{"posts":[],"tags":{}}')).run('read',typed)).kind,'ready');
  for(const query of ['api_version=2','include_tags=1','api_version=1&include_tags=1','api_version=2&include_tags=0',
    'api_version=2&include_tags=1&include_votes=0','api_version=2&include_tags=1&include_pools=1']) {
    const value={...typed,url:request().url+'&'+query};
    assert.equal(validApiRequest(value),false);
    assert.equal((await realm(()=>assert.fail('非法v2参数不能发送')).run('read',value)).kind,'protocol');
  }
  const y={...typed,site:'yandere',url:typed.url.replace('konachan.com','yande.re')};
  assert.equal(validApiRequest(y),false);
  assert.equal((await realm(()=>assert.fail('不扩大Y权限'),'https://yande.re').run('read',y)).kind,'protocol');
});
test('精确标签只开放K字面名称，补全和精确标签均在64KiB逐块终止',async()=>{
  const {validApiRequest,bodyLimit}=require('../desktop/session-api.cjs');
  const exact={...request(),url:'https://konachan.com/tag.json?name=x&limit=100&order=count'};
  assert.equal(validApiRequest(exact),true);
  assert.equal((await realm(async()=>json('[]')).run('read',exact)).kind,'ready');
  for(const limit of ['0','8','99','101']) {
    const value={...exact,url:exact.url.replace('limit=100',`limit=${limit}`)};
    assert.equal(validApiRequest(value),false);
    assert.equal((await realm(()=>assert.fail('不得扩大候选额度')).run('read',value)).kind,'protocol');
  }
  for(const name of ['', 'x*','~x','x y','rating:s','字'.repeat(43)]) {
    const url=new URL(exact.url);url.searchParams.set('name',name);const value={...exact,url:url.href};
    assert.equal(validApiRequest(value),false);
    assert.equal((await realm(()=>assert.fail('非法精确名称不得发送')).run('read',value)).kind,'protocol');
  }
  for (const name of ['arknights:_endfield', 'arknights:_end*']) {
    const url=new URL(exact.url);url.searchParams.set('name',name);
    if (name.endsWith('*')) url.searchParams.set('limit','8');
    const value={...exact,url:url.href};
    assert.equal(validApiRequest(value),true);
    assert.equal((await realm(async()=>json('[]')).run('read',value)).kind,'ready');
  }
  const y={...exact,site:'yandere',url:exact.url.replace('konachan.com','yande.re')};
  assert.equal(validApiRequest(y),false);
  assert.equal((await realm(()=>assert.fail('不得扩大Y路由'),'https://yande.re').run('read',y)).kind,'protocol');
  for(const target of [exact,{...exact,url:'https://konachan.com/tag.json?name=ta*&limit=8&order=count'}]) {
    assert.equal(bodyLimit(target),65536);let cancelled=false;
    const stream=new ReadableStream({start(c){c.enqueue(new Uint8Array(65537));},cancel(){cancelled=true;}});
    assert.equal((await realm(async()=>new Response(stream,{headers:{'content-type':'application/json'}})).run('read',target)).kind,'limit');
    assert.equal(cancelled,true);
  }
  assert.equal(bodyLimit(request()),MAX_BYTES);
});
test('公开资料的主进程与隔离世界白名单一致，64KiB流上限先取消',async()=>{
  const {validApiRequest}=require('../desktop/session-api.cjs');
  const target={...request(),url:'https://konachan.com/user.json?name=synthetic&limit=100'};
  const good=await realm(async()=>json('[{"id":7,"name":"synthetic"}]')).run('read',target);
  assert.equal(good.kind,'ready');
  for(const name of ['', '*','x rating:s','-a','a'.repeat(129),'a\n','a\\b']){
    const url=new URL(target.url);url.searchParams.set('name',name);const value={...target,url:url.href};
    assert.equal(validApiRequest(value),false);
    assert.equal((await realm(()=>assert.fail('非法名称不得发送')).run('read',value)).kind,'protocol');
  }
  const y={...target,site:'yandere',url:target.url.replace('konachan.com','yande.re')};
  assert.equal((await realm(()=>assert.fail('不能扩大Y路由'),'https://yande.re').run('read',y)).kind,'protocol');
  let cancelled=false;
  const body=new ReadableStream({start(c){c.enqueue(new Uint8Array(65537));},cancel(){cancelled=true;}});
  assert.equal((await realm(async()=>new Response(body,{headers:{'content-type':'application/json'}})).run('read',target)).kind,'limit');
  assert.equal(cancelled,true);
});
test('主进程拒绝隔离回执中的超额公开资料，不扩大其他API正文额度',async()=>{
  const isolated={},request={rid:1,site:'konachan',url:'https://konachan.com/user.json?name=synthetic&limit=100'};
  const contents={session:isolated,getURL:()=>request.url,isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:async()=>({kind:'ready',body:' '.repeat(65537)})};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false})});
  assert.equal((await transport.read(request,{isolated,signal:new AbortController().signal})).kind,'protocol');
});
test('隔离世界仅固定GET／JSON，读取有界原始字符串，无DOM或Cookie桥接', async()=>{
  let calls=0;
  const r=realm(async(url,options)=>{calls++;assert.equal(url,request().url);assert.equal(options.credentials,'include');
    assert.equal(options.redirect,'error');assert.deepEqual(Object.keys(options.headers),['Accept']);return json();});
  const result=await r.run();assert.equal(result.kind,'ready');assert.equal(result.body,'[{"id":42}]');assert.equal(calls,1);
  const other=await r.run('read',{...request(2),url:'https://evil.invalid/post.json?page=1&limit=1'});
  assert.equal(other.kind,'protocol');assert.equal(calls,1);
  assert.equal((await realm(()=>assert.fail('跨站不能请求'),'https://yande.re').run()).kind,'protocol');
});
test('挑战／非JSON／限流／畸形正文不伪装为空，流均取消', async()=>{
  for(const [response,kind] of [[new Response('',{status:403,headers:{'cf-mitigated':'challenge'}}),'challenge'],
    [new Response('',{status:429}),'rate_limited'],[new Response('',{headers:{'content-type':'text/html'}}),'unexpected_response'],
    [json('null'),'contract'],[json('broken'),'contract'],[json('[]'),'ready']]) {
    assert.equal((await realm(async()=>response).run()).kind,kind);
  }
});
test('未知长度／解压后正文严格限制，超限先取消不跨IPC，非法UTF8拒绝', async()=>{
  let cancelled=false;
  const stream=new ReadableStream({start(controller){controller.enqueue(new Uint8Array(MAX_BYTES));controller.enqueue(new Uint8Array(1));},
    cancel(){cancelled=true;}});
  const result=await realm(async()=>new Response(stream,{headers:{'content-type':'application/json'}})).run();
  assert.equal(result.kind,'limit');assert.equal(result.body,'');assert.equal(cancelled,true);
  assert.equal((await realm(async()=>new Response(new Uint8Array([255]),{headers:{'content-type':'application/json'}})).run()).kind,'contract');
});
test('取消先于迟到执行不会开始请求；过期请求拒绝且隔离注册表有界', async()=>{
  let calls=0;const r=realm(async()=>{calls++;return json();});
  const expires=Date.now()+1000;
  await r.run('cancel',request(),expires);
  assert.equal((await r.run('read',request(),expires)).kind,'cancelled');assert.equal(calls,0);
  assert.equal((await r.run('read',request(2),Date.now()-1)).kind,'timeout');
  for(let id=10;id<30;id++)await r.run('cancel',request(id),expires);
  assert.ok(vm.runInContext('globalThis.__animewallpaperApiV1.size',r.context)<=8);
});
test('完成后的迟到取消不积累墓碑或复活旧读取，新请求仍可继续',async()=>{
  let calls=0;const r=realm(async()=>{calls++;return json('[]');});
  for(let rid=1;rid<=16;rid++) {
    assert.equal((await r.run('read',request(rid))).kind,'ready');await r.run('cancel',request(rid));
  }
  assert.equal(vm.runInContext('globalThis.__animewallpaperApiV1.size',r.context),0);
  assert.equal((await r.run('read',request(1))).kind,'cancelled');assert.equal(calls,16);
});
test('挂起reader被取消后，清理完成前仍占隔离世界槽，取消不误伤新代次', async()=>{
  let cleanup;const r=realm(async()=>new Response(new ReadableStream({pull(){return new Promise(()=>{});},
    cancel(){return new Promise(resolve=>{cleanup=resolve;});}}),{headers:{'content-type':'application/json'}}));
  const pending=r.run();await new Promise(resolve=>setImmediate(resolve));await r.run('cancel');
  assert.equal(vm.runInContext('globalThis.__animewallpaperApiV1.size',r.context),1);
  cleanup();assert.equal((await pending).kind,'cancelled');
  assert.equal(vm.runInContext('globalThis.__animewallpaperApiV1.size',r.context),0);
});
test('主进程复用SessionAPI背压：取消后等待隔离世界完成；Y仍独立走原Session', async()=>{
  const isolated={},late=[];let yCalls=0;
  const contents={session:isolated,getURL:()=>request().url,isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld(world,scripts,userGesture){assert.equal(world,WORLD);assert.equal(userGesture,false);
      if(scripts[0].code.includes('"operation":"cancel"'))return Promise.resolve({kind:'cancelled',body:''});
      return new Promise(resolve=>late.push(resolve));}};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false})});
  const api=new SessionApi({sessionForSite:site=>site==='konachan'?isolated:{fetch:async()=>{yCalls++;return json('[]');}},transport});
  const a=api.read(request()),b=api.read(request(2));api.cancel(request());api.cancel(request(2));
  assert.equal((await a).kind,'cancelled');assert.equal((await b).kind,'cancelled');
  assert.equal((await api.read(request(3))).kind,'busy');assert.equal(api.requests.size,2);
  // Y需要稳定Session对象，避免故意触发旧会话代次保护。
  const y={fetch:async()=>{yCalls++;return json('[]');}};api.sessionForSite=site=>site==='konachan'?isolated:y;
  assert.equal((await api.read(request(4,'yandere'))).kind,'ready');assert.equal(yCalls,1);
  for(const resolve of late)resolve({kind:'ready',body:'[]'});await new Promise(resolve=>setImmediate(resolve));
  assert.equal(api.requests.size,0);api.close();
});
test('授权上下文未就绪不读取业务或启动fetch，Session错配拒绝',async()=>{
  let authorizations=0;const isolated={};
  const contents={session:isolated,getURL:()=> 'about:blank',isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld(){assert.fail('不能在空白或未授权上下文执行');}};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false}),authorizationRequired:()=>authorizations++});
  assert.equal((await transport.read(request(),{isolated,signal:new AbortController().signal})).kind,'challenge');
  assert.equal(authorizations,1);
  assert.equal((await transport.read(request(),{isolated:{},signal:new AbortController().signal})).kind,'cancelled');
});
test('会话诊断区分未就绪与源站验证响应，只回传阶段分类而不回传凭据或正文',async()=>{
  const isolated={},events=[];let ready=false,fetches=0;
  const r=realm(async()=>{fetches++;return new Response('',{status:403,headers:{'cf-mitigated':'challenge'}});});
  const contents={session:isolated,getURL:()=>ready?request().url:'about:blank',isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:async(_world,scripts)=>r.execute(scripts[0].code)};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false}),
    diagnostic:(phase,site,selected,fields)=>{assert.equal(selected,isolated);events.push({phase,site,...fields});}});
  const target={...request(),url:'https://konachan.com/user/check.json'};
  const options={isolated,signal:new AbortController().signal,accountCredential:{username:'synthetic_private_name',password:'synthetic_private_password'}};
  assert.equal((await transport.read(target,options)).kind,'challenge');assert.equal(fetches,0);
  assert.deepEqual(events,[{phase:'frame',site:'konachan',sameSession:true,frameReady:false,login:true}]);
  ready=true;events.length=0;
  assert.equal((await transport.read(target,options)).kind,'challenge');assert.equal(fetches,1);
  assert.deepEqual(events,[{phase:'frame',site:'konachan',sameSession:true,frameReady:true,login:true},
    {phase:'response',site:'konachan',kind:'challenge',login:true}]);
  assert.doesNotMatch(JSON.stringify(events),/synthetic|password|username|Cookie|body|https/);
});
test('窗口销毁时取消调用同步抛错也不逃出协调器，迟到执行回执仍丢弃',async()=>{
  const isolated={};let reject;
  const contents={session:isolated,getURL:()=>request().url,isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld(_world,scripts){
      if(scripts[0].code.includes('"operation":"cancel"'))throw new Error('destroyed');
      return new Promise((_resolve,fail)=>{reject=fail;});
    }};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false})});
  const api=new SessionApi({sessionForSite:()=>isolated,transport});
  const pending=api.read(request());assert.doesNotThrow(()=>api.cancel(request()));
  assert.equal((await pending).kind,'cancelled');reject(new Error('context destroyed'));
  await new Promise(resolve=>setImmediate(resolve));assert.equal(api.requests.size,0);
});
test('跨文档导航导致隔离执行永不返回时，取消后先保背压再超时脱钩归还并发槽位',async()=>{
  const isolated={};let hang=true;
  const contents={session:isolated,getURL:()=>request().url,isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld(_world,scripts){
      if(scripts[0].code.includes('"operation":"cancel"'))return Promise.resolve({kind:'cancelled',body:''});
      if(hang)return new Promise(()=>{});
      return Promise.resolve({kind:'ready',body:'[]'});
    }};
  const transport=new FrameApi({windowForSite:()=>({webContents:contents,isDestroyed:()=>false}),cleanupTimeout:30});
  const api=new SessionApi({sessionForSite:()=>isolated,transport});
  const a=api.read(request(1)),b=api.read(request(2));
  api.cancel(request(1));api.cancel(request(2));
  assert.equal((await a).kind,'cancelled');assert.equal((await b).kind,'cancelled');
  assert.equal((await api.read(request(3))).kind,'busy');
  hang=false;
  await new Promise(resolve=>setTimeout(resolve,60));
  assert.equal(api.requests.size,0);
  assert.equal((await api.read(request(4))).kind,'ready');
  api.close();
});
