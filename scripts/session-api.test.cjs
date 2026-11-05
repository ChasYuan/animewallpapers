const {test} = require('node:test');
const assert = require('node:assert/strict');
test('只读账号purpose不进入HTTP参数，独立绑定登录，公开用户资料不能自行取得账号许可',async()=>{
  const {SessionApi,validApiRequest,bodyLimit}=require('../desktop/session-api.cjs');
  const isolated={};let calls=0;
  const api=new SessionApi({sessionForSite:()=>isolated,transport:{read:async(_r,{accountCredential})=>{
    calls++;return {kind:'ready',body:JSON.stringify(accountCredential?{success:true,response:'success',exists:true,id:7,name:'fixture'}:[])};
  }}});
  const target={rid:1,site:'konachan',url:'https://konachan.com/post.json?page=1&limit=1&tags=id%3A8&api_version=2&include_tags=1',purpose:'account_read'};
  assert.equal(validApiRequest(target),true);assert.equal(bodyLimit(target),256*1024);
  assert.equal((await api.read(target)).kind,'login');assert.equal(calls,0);
  await api.read({rid:2,site:'konachan',url:'https://konachan.com/user.json?name=fixture&limit=100'});
  assert.equal((await api.read({...target,rid:3})).kind,'login');
  for(const patch of [{purpose:'identity'},{site:'yandere',url:target.url.replace('konachan.com','yande.re')},{generation:1}])assert.equal(validApiRequest({...target,...patch}),false);
  await api.read({rid:4,site:'konachan',url:'https://konachan.com/user/check.json'},{username:'fixture',password:'synthetic'});
  assert.equal((await api.read({...target,rid:5})).kind,'ready');api.cancelSite('konachan');
  assert.equal((await api.read({...target,rid:6})).kind,'login');
});
test('K账号读取只认当前已认证Session，撤销／换Session后失效，固定读路由拒绝score参数',async()=>{
  const {SessionApi,validApiRequest}=require('../desktop/session-api.cjs');
  let isolated={},calls=0;
  const api=new SessionApi({sessionForSite:()=>isolated,transport:{read:async(_request,{accountCredential})=>{
    calls++;return {kind:'ready',body:JSON.stringify(accountCredential?{success:true,response:'success',exists:true,id:7,name:'fixture'}:{success:true,vote:0})};
  }}});
  const request=(rid,url)=>({rid,site:'konachan',url});
  const vote='https://konachan.com/post/vote.json?id=8';
  assert.equal(validApiRequest(request(1,vote)),true);
  for(const url of [vote+'&score=3',vote+'&id=9',vote.replace('konachan.com','yande.re'),vote.replace('id=8','id=0')])assert.equal(validApiRequest(request(1,url)),false);
  assert.equal((await api.read(request(1,vote))).kind,'login');assert.equal(calls,0);
  const login=rid=>api.read(request(rid,'https://konachan.com/user/check.json'),{username:'fixture',password:'synthetic'});
  assert.equal((await login(2)).kind,'ready');assert.equal((await api.read(request(3,vote))).kind,'ready');
  api.cancelSite('konachan');assert.equal((await api.read(request(4,vote))).kind,'login');
  await login(5);isolated={};assert.equal((await api.read(request(6,vote))).kind,'login');
  assert.equal(calls,3);
});
const {SessionApi, validApiRequest, MAX_BYTES} = require('../desktop/session-api.cjs');
const request = (rid=1, site='konachan') => ({rid,site,url:`https://${site === 'konachan' ? 'konachan.com' : 'yande.re'}/post.json?page=1&limit=1`});
const json = body => new Response(body ?? '[{"id":42}]', {headers:{'Content-Type':'application/json; charset=utf-8'}});
function fixture(fetch, options={}) {
  const sessions = {konachan:{fetch},yandere:{fetch}};
  return {sessions, api:new SessionApi({sessionForSite:site => sessions[site],...options})};
}
test('标签响应在Session层限制64KiB，不因未知长度接受超额正文',async()=>{
  const target={...request(),url:'https://konachan.com/tag.json?name=x&limit=100&order=count'};
  let cancelled=false;
  const stream=new ReadableStream({start(c){c.enqueue(new Uint8Array(65537));},cancel(){cancelled=true;}});
  const {api}=fixture(async()=>new Response(stream,{headers:{'content-type':'application/json'}}));
  assert.deepEqual(await api.read(target),{kind:'limit',body:''});assert.equal(cancelled,true);
});
test('只读白名单拒绝跨站、凭据、写入、重复参数和无限参数', () => {
  assert.ok(validApiRequest(request()));
  assert.ok(validApiRequest({...request(),url:'https://konachan.com/tag.json?name=blue*&limit=8&order=count'}));
  for (const url of ['http://konachan.com/post.json?page=1&limit=1','https://yande.re/post.json?page=1&limit=1',
    'https://konachan.com/post.json?page=1&limit=1#x','https://u:p@konachan.com/post.json?page=1&limit=1',
    'https://konachan.com/post.json?page=1&limit=1&login=secret','https://konachan.com/post.json?page=1&page=2&limit=1',
    'https://konachan.com/post.json?page=1&limit=49','https://konachan.com/post.json?page=0&limit=1',
    'https://konachan.com/post/vote.json','https://konachan.com/post','https://konachan.com/tag.json?name=*&limit=8&order=count',
    'https://konachan.com/post.json?page=1&limit=1&tags=%0a']) assert.equal(validApiRequest({...request(),url}),false,url);
  assert.equal(validApiRequest({...request(),method:'POST'}),false);
  assert.equal(validApiRequest({...request(),rid:0}),false);
});
test('从指定Session调用fetch，固定方法与认证策略，不调用全局fetch', async () => {
  const calls=[];
  const {api}=fixture(async (url,init) => {calls.push({url,init});return json();});
  assert.deepEqual(await api.read(request()),{kind:'ready',body:'[{"id":42}]'});
  assert.equal(calls[0].url,request().url);
  assert.equal(calls[0].init.credentials,'include'); assert.equal(calls[0].init.redirect,'error');
  assert.equal(calls[0].init.method,'GET'); assert.deepEqual(calls[0].init.headers,{Accept:'application/json'});
});
test('K公开资料仅允许有界字面名称，64KiB上限不扩大Y或身份路由',async()=>{
  const user={...request(),url:'https://konachan.com/user.json?name=synthetic&limit=100'};
  assert.equal(validApiRequest(user),true);
  for(const url of ['https://yande.re/user.json?name=synthetic&limit=100',
    'https://konachan.com/user.json?name=*&limit=100','https://konachan.com/user.json?name=&limit=100',
    'https://konachan.com/user.json?name=synthetic&limit=0','https://konachan.com/user.json?name=a+b&limit=100',
    'https://konachan.com/user.json?name=synthetic&limit=100&login=x','https://konachan.com/user/check.json?name=synthetic&limit=100'])
    assert.equal(validApiRequest({...user,url}),false,url);
  const {api}=fixture(async()=>json(' '.repeat(65537)));
  assert.equal((await api.read(user)).kind,'limit');
});
test('挑战／身份／限流暂停本站，另一站继续，显式恢复才重新读取', async () => {
  for (const [status,headers,kind] of [[403,{},'restricted'],[401,{},'login'],[429,{},'rate_limited'],[421,{},'rate_limited'],
    [200,{'cf-mitigated':'challenge'},'challenge'],[200,{'content-type':'text/html'},'unexpected_response']]) {
    let calls=0,blocked=false;
    const {api}=fixture(async()=>{calls++;return new Response('challenge',{status,headers});},{blocked:()=>blocked});
    assert.equal((await api.read(request())).kind,kind);
    assert.equal((await api.read(request(2))).kind,kind); assert.equal(calls,1);
    assert.equal((await api.read(request(3,'yandere'))).kind,kind); assert.equal(calls,2);
    blocked=true;assert.equal((await api.read(request(5))).kind,'busy');
    assert.equal(api.resume('konachan'),false);assert.equal(api.paused.get('konachan'),kind);
    blocked=false;
    assert.equal(api.resume('konachan'),true); await api.read(request(4)); assert.equal(calls,3);
  }
});
test('重定向、非JSON、畸形JSON和超长正文均不变成空结果', async () => {
  for (const [response,kind] of [[new Response('',{status:302,headers:{location:'https://evil.test'}}),'redirect'],
    [new Response('',{status:500}),'http'],[json('not json'),'contract'],[json('null'),'contract'],
    [json('42'),'contract'],[json('"text"'),'contract'],[json('x'.repeat(MAX_BYTES+1)),'limit'],
    [new Response('[]',{headers:{'content-type':'application/json','content-length':String(MAX_BYTES+1)}}),'limit']]) {
    const {api}=fixture(async()=>response); assert.equal((await api.read(request())).kind,kind);
  }
  const {api}=fixture(async()=>json('[]')); assert.deepEqual(await api.read(request()),{kind:'ready',body:'[]'});
});
test('取消与超时中止底层，拒绝迟到结果；跨站取消不影响本站', async () => {
  let resolve, signal;
  const {api}=fixture((_url,init)=>{signal=init.signal;return new Promise(done=>{resolve=done;});});
  const pending=api.read(request()); api.cancel({rid:1,site:'yandere'}); assert.equal(signal.aborted,false);
  api.cancel(request()); assert.equal((await pending).kind,'cancelled'); assert.equal(signal.aborted,true);
  resolve(json()); await new Promise(done=>setImmediate(done)); assert.equal(api.requests.size,0);
  const timeout=fixture(()=>new Promise(()=>{}),{timeout:10});
  assert.equal((await timeout.api.read(request())).kind,'timeout');
});
test('撤权、Session切换和关闭使迟到回执失效；并发有界且两站独立', async () => {
  let blocked=false; const resolves=[];
  const {api,sessions}=fixture(()=>new Promise(done=>resolves.push(done)),{blocked:()=>blocked});
  const a=api.read(request()),b=api.read(request(2));
  assert.equal((await api.read(request(3))).kind,'busy');
  const y=api.read(request(4,'yandere')); sessions.konachan={fetch:async()=>json()};
  resolves[0](json()); assert.equal((await a).kind,'cancelled');
  blocked=true; resolves[1](json()); assert.equal((await b).kind,'cancelled'); assert.equal(api.resume('konachan'),false);
  api.close(); assert.equal((await y).kind,'cancelled'); assert.equal((await api.read(request(5))).kind,'protocol');
});
test('流读取取消、错误UTF8与流超限释放资源', async () => {
  for (const bytes of [new Uint8Array(MAX_BYTES+1)]) {
    let cancelled=false;
    const body=new ReadableStream({pull(controller){controller.enqueue(bytes);},cancel(){cancelled=true;}});
    const {api}=fixture(async()=>new Response(body,{headers:{'content-type':'application/json'}}));
    assert.equal((await api.read(request())).kind,'limit'); assert.equal(cancelled,true);
  }
  const {api}=fixture(async()=>new Response(new Uint8Array([0xff]),{headers:{'content-type':'application/json'}}));
  assert.equal((await api.read(request())).kind,'contract');
});
test('授权窗口与API复用SessionProfiles实例，退出与窗口关闭中止在途API', async () => {
  const {EventEmitter}=require('node:events');
  const {SessionProfiles}=require('../desktop/session-profiles.cjs');
  const {WebpageRoles}=require('../desktop/webpages.cjs');
  const sessions=new Map(); let opens=0, resolve;
  const session={fromPartition(partition){
    if(!sessions.has(partition))sessions.set(partition,Object.assign(new EventEmitter(),{storagePath:null,
      setPermissionCheckHandler(){},setPermissionRequestHandler(){},webRequest:{onBeforeRequest(){}},
      fetch:()=>new Promise(done=>{resolve=done;})}));
    return sessions.get(partition);
  }};
  class Window extends EventEmitter {
    constructor(options){super();opens++;this.webContents=Object.assign(new EventEmitter(),{
      session:options.webPreferences.session,setWindowOpenHandler(){},stop(){},
    });}
    isDestroyed(){return this.destroyed;}
    destroy(){this.destroyed=true;this.emit('closed');}
  }
  const profiles=new SessionProfiles({session,security:{mode:'memory'}});
  const roles=new WebpageRoles({BrowserWindow:Window,session,profiles});
  const win=roles.browser(roles.role('konachan'));
  const pending=roles.api.read(request());
  assert.equal(win.webContents.session,profiles.get('konachan')); assert.equal(opens,1);
  roles.prepareAccount('konachan',1,'logout'); assert.equal((await pending).kind,'cancelled');
  resolve(json()); await new Promise(done=>setImmediate(done));
  const second=roles.api.read(request(2)); roles.closeWindow({site:'konachan'});
  assert.equal((await second).kind,'cancelled'); roles.close();
});
test('底层fetch未结束时取消不归还并发槽，迟到流释放后才能继续', async () => {
  const pendingFetches=[];
  const {api}=fixture(()=>new Promise(resolve=>pendingFetches.push(resolve)),{timeout:1000});
  const a=api.read(request()), b=api.read(request(2));
  api.cancel(request()); api.cancel(request(2));
  assert.equal((await a).kind,'cancelled'); assert.equal((await b).kind,'cancelled');
  assert.equal((await api.read(request(3))).kind,'busy');
  let released=0;
  const lateResponse=()=>new Response(new ReadableStream({cancel(){released++;}}),
    {headers:{'content-type':'application/json'}});
  pendingFetches[0](lateResponse()); pendingFetches[1](lateResponse());
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(released,2); assert.equal(api.requests.size,0);
  const next=api.read(request(4)); pendingFetches[2](json());
  assert.equal((await next).kind,'ready'); api.close();
});
test('超时后底层仍未结束保留本站额度，另一站不被占满', async () => {
  const pendingFetches=[];
  const {api}=fixture(()=>new Promise(resolve=>pendingFetches.push(resolve)),{timeout:10});
  const first=api.read(request()), second=api.read(request(2));
  assert.equal((await first).kind,'timeout'); assert.equal((await second).kind,'timeout');
  assert.equal((await api.read(request(3))).kind,'busy');
  const other=api.read(request(4,'yandere')); pendingFetches[2](json());
  assert.equal((await other).kind,'ready');
  pendingFetches[0](json()); pendingFetches[1](json());
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(api.requests.size,0); api.close();
});
test('取消后的迟到流尚未释放时仍保留额度，重复请求ID不能重入', async () => {
  let finishCleanup, stream;
  const {api}=fixture(async()=>new Response(new ReadableStream({
    start(controller){stream=controller;},
    cancel(){return new Promise(resolve=>{finishCleanup=resolve;});},
  }),{headers:{'content-type':'application/json'}}),{timeout:1000});
  const reading=api.read(request()); await new Promise(resolve=>setImmediate(resolve));
  api.cancel(request()); assert.equal((await reading).kind,'cancelled');
  const duplicate=await api.read(request());
  // 取消主动唤醒挂起读取；源站迟到数据不得重新进入已关闭的流。
  assert.throws(()=>stream.enqueue(new TextEncoder().encode('[]')),TypeError);
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(typeof finishCleanup,'function');
  assert.equal(api.requests.size,1);
  finishCleanup(); await new Promise(resolve=>setImmediate(resolve));
  assert.equal(api.requests.size,0); assert.equal(duplicate.kind,'protocol'); api.close();
});
test('全局额度包含两站取消后未结束的任务，流清理失败也能归还槽位', async () => {
  const pendingFetches=[];
  const {api}=fixture(()=>new Promise(resolve=>pendingFetches.push(resolve)),{timeout:1000});
  const entries=[request(),request(2),request(3,'yandere'),request(4,'yandere')];
  const tasks=entries.map(entry=>api.read(entry));
  for(const entry of entries)api.cancel(entry);
  assert.deepEqual((await Promise.all(tasks)).map(result=>result.kind),Array(4).fill('cancelled'));
  assert.equal((await api.read(request(5))).kind,'busy');
  assert.equal((await api.read(request(6,'yandere'))).kind,'busy');
  pendingFetches[0](new Response(new ReadableStream({cancel(){throw new Error('cleanup');}}),
    {headers:{'content-type':'application/json'}}));
  await new Promise(resolve=>setImmediate(resolve));
  const next=api.read(request(7)); pendingFetches[4](json());
  assert.equal((await next).kind,'ready');
  api.close(); for(const resolve of pendingFetches.slice(1,4))resolve(json());
  await new Promise(resolve=>setImmediate(resolve)); assert.equal(api.requests.size,0);
});
test('底层在abort时立即拒绝也保留超时分类，并可重新请求', async () => {
  const {api}=fixture((_url,{signal})=>new Promise((_resolve,reject)=>{
    signal.addEventListener('abort',()=>reject(new Error('aborted')),{once:true});
  }),{timeout:10});
  assert.equal((await api.read(request())).kind,'timeout');
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(api.requests.size,0); api.close();
});
test('取消或超时主动关闭挂起读取，清理完成前保留额度且不影响另一站', async () => {
  for (const kind of ['cancelled','timeout']) {
    let finishCleanup, cancels=0, signal;
    const {api}=fixture(async (_url, init)=>{
      if (_url.includes('yande.re')) return json();
      signal=init.signal;
      return new Response(new ReadableStream({
        cancel(){cancels++;return new Promise(resolve=>{finishCleanup=resolve;});},
      }),{headers:{'content-type':'application/json'}});
    },{timeout:kind === 'timeout' ? 20 : 1000});
    try {
      const pending=api.read(request());
      await new Promise(resolve=>setImmediate(resolve));
      if (kind === 'cancelled') api.cancel(request());
      assert.equal((await pending).kind,kind);
      await new Promise(resolve=>setImmediate(resolve));
      assert.equal(signal.aborted,true);
      assert.equal(cancels,1,'挂起的reader必须主动取消，无需等待源站再返回数据');
      assert.equal(api.requests.size,1);
      assert.equal((await api.read(request())).kind,'protocol');
      assert.equal((await api.read(request(2,'yandere'))).kind,'ready');
      finishCleanup(); await new Promise(resolve=>setImmediate(resolve));
      assert.equal(api.requests.size,0);
      assert.equal(cancels,1);
    } finally { finishCleanup?.(); api.close(); }
  }
});
test('写回私有DTO只接受固定K路由和账号／代次／单图范围；普通SessionApi始终拒绝',async()=>{
  const {validApiVoteRequest}=require('../desktop/session-api.cjs');
  const vote={rid:2,site:'konachan',url:'https://konachan.com/post/vote.json',purpose:'account_vote',generation:4,
    vote:{accountId:7,sessionGeneration:4,postId:8,baseVote:0,targetVote:3}};
  assert.equal(validApiVoteRequest(vote),true);
  for(const patch of [{site:'yandere'},{url:vote.url+'?id=8'},{method:'POST'},{generation:5},
    {vote:{...vote.vote,postId:0}},{vote:{...vote.vote,accountId:2**53}},
    {vote:{...vote.vote,baseVote:3}},{vote:{...vote.vote,targetVote:4}},{vote:{...vote.vote,password:'private'}}])
    assert.equal(validApiVoteRequest({...vote,...patch}),false);
  let calls=0;const isolated={};
  const normal=new SessionApi({sessionForSite:()=>isolated,transport:{read:async()=>{calls++;return {kind:'ready',body:'[]'};}}});
  assert.equal((await normal.read(vote)).kind,'protocol');assert.equal(calls,0);
  const prepared=new SessionApi({allowVotes:true,sessionForSite:()=>isolated,transport:{read:async request=>{
    calls++;return {kind:'ready',body:request.url.endsWith('/user/check.json')
      ?'{"success":true,"response":"success","exists":true,"id":7,"name":"fixture"}':'{"success":true}'};
  }}});
  assert.equal((await prepared.read(vote)).kind,'login');assert.equal(calls,0);
  await prepared.read({rid:1,site:'konachan',url:'https://konachan.com/user/check.json',generation:4},{username:'fixture',password:'synthetic'});
  assert.equal((await prepared.read({...vote,vote:{...vote.vote,accountId:9}})).kind,'login');assert.equal(calls,1);
  assert.equal((await prepared.read(vote)).kind,'ready');assert.equal(calls,2);
  prepared.transport=undefined;isolated.fetch=()=>assert.fail('写回不得换传输路线');
  assert.equal((await prepared.read({...vote,rid:3})).kind,'protocol');assert.equal(calls,2);
  prepared.cancelSite('konachan');assert.equal((await prepared.read({...vote,rid:3})).kind,'login');assert.equal(calls,2);
});
