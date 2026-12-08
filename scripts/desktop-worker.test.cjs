const { test } = require('node:test');
const assert = require('node:assert/strict');
const { mkdtempSync, mkdirSync, rmSync, readFileSync, writeFileSync, renameSync, existsSync,copyFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { once } = require('node:events');
const { spawn } = require('node:child_process');
const { EventEmitter } = require('node:events');
const vm = require('node:vm');
const { setTimeout: delay } = require('node:timers/promises');
const { Frames, Worker, trusted } = require('../desktop/worker.cjs');
const binary = process.env.DESKTOP_WORKER_BINARY;
if (binary) require('./konachan-product-vote.test.cjs');
const spec = { site: 'yandere', rating: 'all', page: 1, limit: 24 };
test('K受控首轮只允许已批准单图0到3再恢复0，未知或基准不符即停且不泄漏异常正文',async()=>{
  const {runKonachanVoteTrial}=require('./konachan-vote-trial.cjs');
  for(const fault of [null,'base','submit','restore','receipt']) {
    const writes=[],calls=[];let score=0;
    const call=async(command,args)=>{
      calls.push(command);
      if(command==='get_account_vote_scope')return {postId:8,targets:[0,3]};
      if(command==='get_capabilities')return {sites:[{site:'konachan',accountWrite:true}]};
      if(command==='reopen_saved_post')return {post:{site:'konachan',postId:8,contentRating:'safe'}};
      if(command==='probe_account_post')return {sessionGeneration:1,postId:8,observation:{outcome:'unvotedConfirmed',score:fault==='base'?1:0}};
      if(command==='review_account_vote')return {sessionGeneration:1,postId:8,baseVote:score,targetVote:args.query.targetVote,reviewId:args.generation};
      assert.equal(command,'confirm_account_vote');writes.push(score===0?3:0);score=score===0?3:0;
      if(fault==='submit'&&writes.length===1||fault==='restore'&&writes.length===2)throw {code:'network',message:'private_raw_do_not_export'};
      return {sessionGeneration:1,postId:fault==='receipt'?9:8,operationId:writes.length,outcome:'confirmed'};
    };
    const result=await runKonachanVoteTrial(call,{approved:true,postId:8,sessionGeneration:1});
    assert.doesNotMatch(JSON.stringify(result),/private_raw|password|username/);
    if(fault===null){assert.equal(result.kind,'ready');assert.equal(result.restoreRequired,false);assert.deepEqual(writes,[3,0]);}
    else if(fault==='base'){assert.equal(result.kind,'trial_base_scope');assert.deepEqual(writes,[]);}
    else {assert.equal(result.restoreRequired,true);assert.equal(writes.length,fault==='restore'?2:1);}
    assert.equal(calls.filter(name=>name==='confirm_account_vote').length,writes.length);
  }
  await assert.rejects(runKonachanVoteTrial(()=>assert.fail('未批准不得调用worker'),{approved:false,postId:8,sessionGeneration:1}));
});
test('K受控1／2分逐步确认并恢复0，每步未知立即停止，旧范围不授权新步骤',async()=>{
  const {runKonachanVoteTrial}=require('./konachan-vote-trial.cjs');
  for(const fault of [null,1,2,3,'scope','review']) {
    const writes=[];let score=0,target;
    const call=async(command,args)=>{
      if(command==='get_account_vote_scope')return {postId:8,targets:fault==='scope'?[0,3]:[0,1,2]};
      if(command==='get_capabilities')return {sites:[{site:'konachan',accountWrite:true}]};
      if(command==='reopen_saved_post')return {post:{site:'konachan',postId:8,contentRating:'safe'}};
      if(command==='probe_account_post')return {sessionGeneration:1,postId:8,observation:{outcome:'unvotedConfirmed',score:0}};
      if(command==='review_account_vote'){
        target=args.query.targetVote;
        return {sessionGeneration:1,postId:8,baseVote:fault==='review'?3:score,targetVote:target,reviewId:args.generation};
      }
      assert.equal(command,'confirm_account_vote');writes.push(target);score=target;
      return {sessionGeneration:1,postId:8,operationId:writes.length,outcome:fault===writes.length?'unknown':'confirmed'};
    };
    const result=await runKonachanVoteTrial(call,{approved:true,postId:8,sessionGeneration:1,steps:'1-2'});
    if(fault===null){
      assert.equal(result.kind,'ready');assert.equal(result.restoreRequired,false);
      assert.deepEqual(writes,[1,2,0]);assert.equal(result.outcomes.length,3);
      assert.equal(result.restoreOutcome,'confirmed');
    } else if(typeof fault==='number'){
      assert.equal(result.kind,'trial_unknown');assert.equal(result.restoreRequired,true);
      assert.deepEqual(writes,[1,2,0].slice(0,fault));
    } else {assert.deepEqual(writes,[]);assert.equal(result.restoreRequired,false);}
  }
  for(const steps of ['all',null,[1,2,0]])await assert.rejects(runKonachanVoteTrial(()=>assert.fail('无效步骤不得调用worker'),{approved:true,postId:8,sessionGeneration:1,steps}));
});
test('K失败试验恢复仅核验当前账号原队列，不审阅或提交评分',async()=>{
  const {inspectKonachanVoteTrial}=require('./konachan-vote-trial.cjs');
  for(const score of [0,1,2,3]){
    const calls=[];
    const call=async(command,args)=>{
      calls.push(command);
      if(command==='get_account_sync_history')return {page:{items:[{operationId:'1',postId:410399,baseVote:0,targetVote:1,state:'unknown'}],nextAfter:null}};
      assert.equal(command,'inspect_account_sync');assert.equal(args.query.operationId,'1');
      return {sessionGeneration:1,operationId:'1',outcome:'retryRequired',observation:{score,outcome:score===0?'unvotedConfirmed':score===3?'highestScoreConfirmed':'lowerScoreObserved'}};
    };
    const result=await inspectKonachanVoteTrial(call,{postId:410399,sessionGeneration:1});
    assert.equal(result.zeroConfirmed,score===0);assert.equal(result.score,score);assert.equal(result.writeRequests,0);
    assert.deepEqual(calls,['get_account_sync_history','inspect_account_sync']);
  }
  for(const items of [[],[{postId:410400}],[{postId:410399,baseVote:0,targetVote:3,state:'unknown'}]]){
    await assert.rejects(inspectKonachanVoteTrial(async command=>{
      assert.equal(command,'get_account_sync_history');return {page:{items}};
    },{postId:410399,sessionGeneration:1}),{code:'trial_scope'});
  }
});
test('普通worker运行固定副本，构建覆盖原路径不改变运行身份，退出清理专属副本',{skip:!binary},async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-worker-freeze-test-'));const source=join(root,'worker');copyFileSync(binary,source);
  const worker=new Worker(source,join(root,'data'),{freeze:true});const directory=worker.frozenDirectory;
  t.after(async()=>{await worker.stop();rmSync(root,{recursive:true,force:true});});
  const before=(await worker.request('get_running_build')).result;
  writeFileSync(source,'synthetic build replacement');
  assert.deepEqual((await worker.request('get_running_build')).result,before);assert.equal(existsSync(directory),true);
  await worker.stop();assert.equal(existsSync(directory),false);
});
test('K真实worker经SessionApi和隔离世界组合完成登录及收藏，认证绑定不能仅在模拟传输中成立',{skip:!binary},async t=>{
  const {SessionApi}=require('../desktop/session-api.cjs'),{FrameApi}=require('../desktop/frame-api.cjs');
  const post={id:8,width:800,height:600,author:'fixture',score:9,rating:'s',tags:'landscape',preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg'};
  const isolated={},context=vm.createContext({URL,TextEncoder,TextDecoder,AbortController,setTimeout,clearTimeout,location:{origin:'https://konachan.com'},fetch:async(raw,options)=>{
    const url=new URL(raw);let body;
    if(url.pathname==='/user/check.json') {assert.equal(options.method,'POST');assert.equal(options.body,'username=fixture&password=synthetic');
      body={success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:'a'.repeat(40),user_info:'not_exported'};}
    else if(url.pathname==='/user.json')body=[{id:7,name:'fixture'}];
    else {
      assert.equal(options.method,'GET');const tags=url.searchParams.get('tags')??'';
      const match=/vote:([123]):fixture/.exec(tags);
      const posts=tags.includes('-vote:fixture')||match&&match[1]!=='3'?[]:[post];
      body={posts,tags:{landscape:'general'}};
    }
    return new Response(JSON.stringify(body),{headers:{'content-type':'application/json'}});
  }});
  const window={isDestroyed:()=>false,webContents:{session:isolated,getURL:()=> 'https://konachan.com/post.json?page=1&limit=1',isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:async(_world,scripts)=>vm.runInContext(scripts[0].code,context)}};
  const api=new SessionApi({sessionForSite:()=>isolated,transport:new FrameApi({windowForSite:()=>window})});
  const worker=await start(t,undefined,{webpages:{api,read:()=>assert.fail('禁止DOM'),cancel:request=>api.cancel(request),close:()=>api.close()},sessionApi:true});
  const login=(await worker.request('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic'},generation:1,remember:false})).result;
  assert.equal(login.identity.remoteUserId,7);
  assert.equal((await worker.request('refresh_account_mirror',{site:'konachan',sessionGeneration:1,generation:2})).result.progress.seen,1);
});
test('K普通API登录复用账号协调器，收藏镜像及0至3个人评分只读，无DOM或源站写入',{skip:!binary},async t=>{
  const post=id=>({id,width:800,height:600,author:'fixture',score:9,rating:'s',tags:'landscape',
    preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg'});
  let score=3,expired=false,mismatch=false;const calls=[];
  const pages={api:{read:async(req,credential)=>{
    calls.push(req.url);const url=new URL(req.url);
    if(url.pathname==='/user/check.json') {assert.deepEqual(credential,{username:'fixture',password:'synthetic_password'});
      return {kind:'ready',body:JSON.stringify({success:true,response:'success',exists:true,id:7,name:'fixture'})};}
    assert.equal(credential,undefined);
    if(url.pathname==='/user.json')return expired?{kind:'login',body:''}:{kind:'ready',body:JSON.stringify([{id:7,name:'fixture'}])};
    assert.equal(url.pathname,'/post.json');const tags=url.searchParams.get('tags')??'';
    const matched=/vote:([123]):fixture/.exec(tags);
    const posts=mismatch?[post(8)]:tags.includes('-vote:fixture')?(score===0?[post(8)]:[]):matched?(score===Number(matched[1])?[post(8)]:[]):[post(8)];
    return {kind:'ready',body:JSON.stringify({posts,tags:{landscape:'general'}})};
  }},read:req=>req.url.endsWith('/user/logout')?{kind:'ready',html:''}:assert.fail('不读取业务DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});const call=async(command,args)=>(await worker.request(command,args)).result;
  const login=await call('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic_password'},generation:1,remember:false});
  assert.equal(login.identity.remoteUserId,7);assert.equal(login.identity.applicationLogin,true);
  const fresh=await call('refresh_account_mirror',{site:'konachan',sessionGeneration:1,generation:2});assert.equal(fresh.progress.seen,1);
  for(const [i,value] of [0,1,2,3].entries()) {score=value;
    const result=await call('probe_account_post',{query:{site:'konachan',sessionGeneration:1,postId:8},generation:3+i});
    assert.equal(result.observation.score,value);
  }
  assert.equal((await call('get_account_vote_availability',{query:{site:'konachan',sessionGeneration:1,postId:8}})).availability,'contractPending');
  assert.equal((await call('get_capabilities')).sites.find(site=>site.site==='konachan').accountWrite,false);
  await assert.rejects(worker.request('review_account_vote',{query:{site:'konachan',sessionGeneration:1,postId:8,targetVote:2},generation:8}),{code:'vote_unverified'});
  await assert.rejects(worker.request('confirm_account_vote',{query:{site:'konachan',sessionGeneration:1,reviewId:1,confirmedPostId:8},generation:9}),{code:'vote_unverified'});
  assert.equal((await call('get_account_read_status',{site:'yandere'})).identity,null);
  await call('disconnect_account_read',{site:'konachan',generation:10});
  await assert.rejects(worker.request('probe_account_post',{query:{site:'konachan',sessionGeneration:1,postId:8},generation:11}),{code:'login_required'});
  assert.ok(calls.some(raw=>(new URL(raw).searchParams.get('tags')??'').includes('vote:3:fixture')));
  assert.equal(calls.some(raw=>new URL(raw).searchParams.has('score')),false);
  await call('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic_password'},generation:20,remember:false});
  expired=true;
  await assert.rejects(worker.request('probe_account_post',{query:{site:'konachan',sessionGeneration:20,postId:8},generation:21}),{code:'credentials_rejected'});
  assert.equal((await call('get_account_read_status',{site:'konachan'})).identity,null);
  expired=false;score=3;
  await call('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic_password'},generation:30,remember:false});
  mismatch=true;
  await assert.rejects(worker.request('probe_account_post',{query:{site:'konachan',sessionGeneration:30,postId:8},generation:31}),{code:'collection_session_unverified'});
});
test('K成功认证诊断仅核对稳定身份，不升级账号许可，拒绝错名、缺ID或哈希回流',{skip:!binary},async t=>{
  const good={success:true,response:'success',exists:true,id:7,name:'synthetic'};let value=good;
  const pages={api:{read:async()=>({kind:'ready',body:JSON.stringify(value)})},read:()=>assert.fail('不读DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_account_identity'),false);
  const args={site:'konachan',name:'synthetic'};
  assert.deepEqual((await worker.request('probe_session_account_identity',args)).result,{site:'konachan',identityVerified:true,applicationLogin:false});
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
  for(const patch of [{name:'other'},{id:null},{id:0},{pass_hash:'unexpected'},{success:false}]) {
    value={...good,...patch};await assert.rejects(worker.request('probe_session_account_identity',args));
  }
  value={success:false,response:'credentials_rejected'};
  await assert.rejects(worker.request('probe_session_account_identity',args),{code:'credentials_rejected'});
});
test('K认证负例不接账号输入、不授予许可，严格检查拒绝字段且不读DOM',{skip:!binary},async t=>{
  let body=JSON.stringify({success:true,response:'unknown-user',exists:false,name:'__animewallpaper_missing_account_probe_20261104__'});
  let calls=0;
  const pages={api:{read:async req=>{calls++;assert.equal(req.url,'https://konachan.com/user/check.json');return {kind:'ready',body};}},
    read:()=>assert.fail('认证不回退DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_account_negative'),false);
  assert.deepEqual((await worker.request('probe_session_account_negative',{site:'konachan'})).result,
    {site:'konachan',credentialsRejected:true,identityVerified:false,applicationLogin:false});
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
  for(const bad of ['{}',JSON.stringify({success:true,response:'success',exists:true,name:'x',id:7,pass_hash:'synthetic_secret'}),' '.repeat(16385)]){
    body=bad;await assert.rejects(worker.request('probe_session_account_negative',{site:'konachan'}),{code:'contract'});
  }
  const count=calls;
  await assert.rejects(worker.request('probe_session_account_negative',{site:'yandere'}),{code:'api_contract_pending'});
  assert.equal(calls,count);
  await assert.rejects(worker.request('probe_session_account_negative',{site:'konachan',username:'x'}));
  assert.equal(calls,count);
});
test('JPEG单次正文诊断走反向64KiB二进制帧，原Rust完整解码，畸形正文不冒称成功',{skip:!binary},async t=>{
  const image=readFileSync(join(__dirname,'../backend/fixtures/session-jpeg-synthetic.jpg'));
  const url='https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg';
  let broken=false;const calls=[];
  const post={id:7,width:8,height:8,author:'fixture',score:0,rating:'s',tags:'landscape',
    preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg',
    jpeg_url:url,jpeg_width:8,jpeg_height:8,jpeg_file_size:image.length};
  const pages={api:{read:async()=>({kind:'ready',body:JSON.stringify({posts:[post],tags:{landscape:'general'}})}),
    readJpeg:async(request,onChunk)=>{calls.push(request);assert.equal(request.url,url);assert.equal(request.bytes,image.length);
      const body=broken?Buffer.alloc(image.length):image;
      for(let offset=0;offset<body.length;offset+=31)await onChunk(body.subarray(offset,offset+31));
      return {kind:'ready'};},cancel(){}},read:()=>assert.fail('JPEG不回退DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_jpeg'),false);
  const token=(await worker.request('list_posts',{spec:{...spec,site:'konachan',limit:1},mode:'live',generation:1})).result.posts[0].previewToken;
  assert.deepEqual((await worker.request('probe_session_jpeg',{token})).result,{bytes:image.length,width:8,height:8,jpegDecoded:true,identityVerified:false});
  const resource=(await worker.request('acquire_viewer_image',{token,variant:'jpeg'})).result;
  const opened=(await worker.request('open_preview',{resource})).result,chunks=[];
  for(;;){const part=await worker.request('read_preview',{stream:opened.stream});chunks.push(part.body);if(part.result.done)break;}
  assert.equal(opened.mime,'image/jpeg');assert.deepEqual(Buffer.concat(chunks),image);
  await worker.request('release_preview',{resource});
  await worker.request('use_default_download_directory');
  const created=(await worker.request('save_post_jpeg',{token})).result;
  let saved;
  for(let i=0;i<200;i++) {
    saved=(await worker.request('get_download_tasks',{before:null})).result.items.find(task=>task.taskId===created.taskId);
    if(saved&&saved.state!=='transferring'&&saved.state!=='pending')break;await delay(5);
  }
  assert.equal(saved.state,'completed');assert.equal(saved.committedBytes,image.length);
  assert.deepEqual(readFileSync(saved.destination),image);
  broken=true;await assert.rejects(worker.request('probe_session_jpeg',{token}),{code:'download_integrity'});
  assert.equal(calls.length,4);assert.ok((await worker.request('get_settings')).result);
});
test('JPEG头诊断只给宿主当前Safe图片的可信JPEG声明，不开放UI或跨代资源',{skip:!binary},async t=>{
  const url='https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg';
  let rating='s';
  const post=()=>({id:7,width:32,height:24,author:'fixture',score:0,rating,tags:'landscape',
    preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg',
    jpeg_url:url,jpeg_width:32,jpeg_height:24,jpeg_file_size:100});
  const pages={api:{read:async()=>({kind:'ready',body:JSON.stringify({posts:[post()],tags:{landscape:'general'}})})},
    read:()=>assert.fail('不读取DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_jpeg_source'),false);
  const read=async generation=>(await worker.request('list_posts',{spec:{...spec,site:'konachan',limit:1},mode:'live',generation})).result.posts[0].previewToken;
  const token=await read(1);
  assert.deepEqual((await worker.request('probe_jpeg_source',{token})).result,{site:'konachan',postId:7,url,bytes:100});
  rating='q';const other=await read(2);
  await assert.rejects(worker.request('probe_jpeg_source',{token:other}),{code:'invalid_input'});
  await assert.rejects(worker.request('probe_jpeg_source',{token}),{code:'resource_denied'});
});

test('K v2单次诊断复用元数据与标签解析，不签发许可且拒绝缺类型与错误响应',{skip:!binary},async t=>{
  const raw=postFixture('konachan');
  const tags=Object.fromEntries(raw.tags.split(' ').filter(Boolean).map(name=>[name,'general']));
  let body=JSON.stringify({posts:[{...raw,rating:'s'}],tags}),kind='ready';const requests=[];
  const pages={api:{read:async request=>{requests.push(request);return {kind,body:kind==='ready'?body:''};}},
    read:()=>assert.fail('v2诊断不回退DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  const probe=(site='konachan')=>worker.request('probe_session_api',{site,typed:true});
  assert.deepEqual((await probe()).result,{site:'konachan',count:1,tagCount:Object.keys(tags).length,classifiedTags:Object.keys(tags).length,identityVerified:false});
  assert.equal(requests[0].url,'https://konachan.com/post.json?page=1&limit=1&tags=rating%3Asafe&api_version=2&include_tags=1');
  const count=requests.length;
  await assert.rejects(probe('yandere'),{code:'api_contract_pending'});assert.equal(requests.length,count);
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
  for(const value of ['[]','{"posts":[],"tags":{}}',JSON.stringify({posts:[{...raw,rating:'s'}],tags:{}}),
    JSON.stringify({posts:[{...raw,rating:'s'}],tags,votes:{}})]) {
    body=value;await assert.rejects(probe(),{code:'contract'});
  }
  for(const value of ['challenge','restricted','rate_limited','unexpected_response','cancelled']) {
    kind=value;await assert.rejects(probe());
  }
});

test('K读取契约诊断只调用普通读取，首个失败停止，报告不含作品／标签／正文',async()=>{
  const {probe}=require('./konachan-api-reads.cjs');
  const calls=[];
  const worker={request:async(command,args)=>{calls.push(command);
    if(command==='list_posts')return {result:{connection:'api',fallbackReason:null,posts:[{site:'konachan',contentRating:'safe',postId:args.spec.page}]}};
    if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[{name:'ta_private_fixture'}]}};
    if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post:{site:'konachan',postId:1,previewToken:'private_fixture'}}};
    return {result:null};}};
  assert.equal((await probe(worker)).passed,true);
  assert.deepEqual(calls,['list_posts','list_posts','suggest_tags','reopen_saved_post','release_saved_post']);
  assert.equal(JSON.stringify(await probe(worker)).includes('private_fixture'),false);
  calls.length=0;
  const failed=await probe({request:async command=>{calls.push(command);throw {code:'challenge',message:'private_fixture'};}});
  assert.equal(failed.passed,false);assert.deepEqual(calls,['list_posts']);assert.equal(failed.steps[0].kind,'challenge');
  for(const [message,reason] of [['精确标签查询未返回记录','empty_exact_result'],['精确标签查询返回了其他名称','nonmatching_exact_result'],['private_fixture',undefined]]) {
    const result=await probe({request:async()=>{throw {code:'tag_contract',message};}});
    assert.equal(result.steps[0].reason,reason);
    assert.equal(JSON.stringify(result).includes('private_fixture'),false);
  }
});

test('K高级查询诊断固定七项，空页单列、首错停止并释放详情，不泄漏正文',async()=>{
  const {probe,queryCases}=require('./konachan-api-reads.cjs');
  assert.equal(queryCases().length,7);
  for(const variant of ['ready','empty','challenge','duplicate','site','rating','oversize','fallback','random_paging']) {
    const calls=[];
    const worker={request:async(command,args)=>{
      calls.push({command,args});
      if(command==='list_posts') {
        const advanced=args.generation>=3;
        if(advanced&&variant==='challenge')throw {code:'challenge',message:'private_fixture'};
        const post={site:advanced&&variant==='site'?'yandere':'konachan',postId:args.spec.page,
          contentRating:advanced&&variant==='rating'?'unknown':'safe'};
        const posts=advanced&&variant==='empty'?[]:advanced&&variant==='duplicate'?[post,post]
          :advanced&&variant==='oversize'?[post,post,post]:[post];
        return {result:{connection:advanced&&variant==='fallback'?'webpage':'api',fallbackReason:null,posts,
          hasNext:variant==='random_paging'}};
      }
      if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[{name:'ta_private_fixture'}]}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,
        post:{site:'konachan',postId:1,previewToken:'private_fixture'}}};
      return {result:null};
    }};
    const report=await probe(worker,{queries:true});
    assert.equal(report.passed,['ready','empty'].includes(variant),variant);
    assert.equal(calls.at(-1).command,'release_saved_post');
    assert.equal(JSON.stringify(report).includes('private_fixture'),false);
    const lists=calls.filter(call=>call.command==='list_posts');
    assert.equal(lists.length,['ready','empty','random_paging'].includes(variant)?9:3);
    lists.forEach(({args},index)=>{
      assert.equal(args.generation,index+1);assert.equal(args.connection,'api');
      assert.equal(args.spec.site,'konachan');assert.equal(args.spec.rating,'safe');assert.equal(args.spec.limit,2);
    });
    if(variant==='empty')assert.deepEqual(report.queryCoverage.empty,queryCases().map(([name])=>name));
    if(variant==='ready')assert.equal(report.queryCoverage.completed,7);
  }
});

test('K精确标签诊断复用原解析与Session，拒绝缺项或模糊匹配，不授予账号或暴露UI',{skip:!binary},async t=>{
  const requests=[];let body='[{"id":7,"name":"x","count":10,"type":4}]',kind='ready';
  const pages={api:{read:async request=>{requests.push(request);return {kind,body:kind==='ready'?body:''};}},
    read:()=>assert.fail('不得回退DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  const args={site:'konachan',name:'x'};
  const probe=async input=>(await worker.request('probe_session_tag',input??args)).result;
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_tag'),false);
  assert.deepEqual(await probe(),{site:'konachan',matched:true,tagType:4,identityVerified:false});
  assert.equal(requests[0].url,'https://konachan.com/tag.json?name=x&limit=100&order=count');
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
  body='[{"id":8,"name":"xy","count":11,"type":1},{"id":7,"name":"x","count":10,"type":4}]';
  assert.equal((await probe()).tagType,4);
  const count=requests.length;
  await assert.rejects(probe({...args,site:'yandere'}),{code:'api_contract_pending'});
  for(const name of ['','x*','x y','rating:s'])await assert.rejects(probe({...args,name}),{code:'invalid_input'});
  assert.equal(requests.length,count);
  for(const value of ['[]','[{"id":7,"name":"xy","count":10,"type":4}]',
    '[{"id":7,"name":"x","count":10}]',' '.repeat(65537)]) {
    body=value;await assert.rejects(probe(),{code:'tag_contract'});
  }
  body='[{"id":7,"name":"x","count":10,"type":99}]';assert.equal((await probe()).tagType,99);
  for(const value of ['challenge','restricted','rate_limited','unexpected_response','cancelled']) {
    kind=value;await assert.rejects(probe());
  }
  const legacy=await start(t,undefined,{webpages:pages});
  await assert.rejects(legacy.request('probe_session_tag',args),{code:'api_contract_pending'});
});
test('可选精确标签诊断只比对首项补全类型，首错停止并释放详情且报告脱敏',async()=>{
  const {probe}=require('./konachan-api-reads.cjs');
  for(const failure of [false,true]) {
    const calls=[];
    const worker={request:async(command,args)=>{
      calls.push(command);
      if(command==='list_posts')return {result:{connection:'api',fallbackReason:null,posts:[{site:'konachan',contentRating:'safe',postId:args.spec.page}]}};
      if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[{name:'ta_private',tagType:4}]}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post:{site:'konachan',postId:1,previewToken:'private_token'}}};
      if(command==='probe_session_tag'){assert.equal(args.name,'ta_private');return {result:{site:'konachan',matched:true,tagType:failure?1:4,identityVerified:false}};}
      return {result:null};
    }};
    const result=await probe(worker,{tagApi:true});assert.equal(result.passed,!failure);
    assert.equal(result.steps.at(-1).name,'exact_tag');assert.equal(calls.at(-1),'release_saved_post');
    assert.equal(calls.length,6);assert.equal(JSON.stringify(result).includes('private'),false);
  }
});
test('K公开投稿者API复用普通资料入口，不签发身份；诊断命令不暴露UI',{skip:!binary},async t=>{
  const requests=[];let body='[{"id":7,"name":"synthetic"}]',kind='ready';
  const pages={api:{read:async request=>{requests.push(request);return {kind,body:kind==='ready'?body:''};}},
    read:()=>assert.fail('诊断不得回退DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  const args={site:'konachan',name:'synthetic'};
  const probe=async input=>(await worker.request('probe_session_uploader',input??args)).result;
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_uploader'),false);
  assert.deepEqual(await probe(),{site:'konachan',matched:true,identityVerified:false});
  assert.equal(requests[0].url,'https://konachan.com/user.json?name=synthetic&limit=100');
  const profile=()=>worker.request('get_uploader_profile',args);
  assert.deepEqual((await profile()).result,{id:7,name:'synthetic'});
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
  let count=requests.length;
  await assert.rejects(probe({...args,site:'yandere'}),{code:'api_contract_pending'});
  await assert.rejects(probe({...args,name:'synthetic rating:s'}),{code:'invalid_input'});
  assert.equal(requests.length,count);
  for(const value of ['[]','[{"id":7,"name":"other"}]','[{"id":7,"name":"synthetic"},{"id":8,"name":"synthetic"}]',' '.repeat(65537)]){
    body=value;await assert.rejects(probe());
    await assert.rejects(profile());
  }
  for(const value of ['challenge','restricted','rate_limited','unexpected_response','cancelled']){
    kind=value;await assert.rejects(probe());
    await assert.rejects(profile());
  }
  const legacy=await start(t,undefined,{webpages:pages});count=requests.length;
  await assert.rejects(legacy.request('probe_session_uploader',args),{code:'api_contract_pending'});
  assert.equal(requests.length,count);
});
test('公开投稿者诊断首错停止，释放详情资源且报告不泄漏名称或ID',async()=>{
  const {probe}=require('./konachan-api-reads.cjs');const calls=[];
  const worker={request:async(command,args)=>{
    calls.push(command);
    if(command==='list_posts')return {result:{connection:'api',fallbackReason:null,posts:[{site:'konachan',contentRating:'safe',postId:args.spec.page,uploader:'private_fixture_name'}]}};
    if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[{name:'tag'}]}};
    if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post:{site:'konachan',postId:1,previewToken:'private_token'}}};
    if(command==='probe_session_uploader'){assert.equal(args.name,'private_fixture_name');throw {code:'challenge'};}
    return {result:null};
  }};
  const result=await probe(worker,{uploaderApi:true});assert.equal(result.passed,false);
  assert.equal(result.steps.at(-1).name,'public_uploader');assert.equal(result.steps.at(-1).kind,'challenge');
  assert.equal(calls.at(-1),'release_saved_post');assert.equal(calls.length,6);
  assert.equal(JSON.stringify(result).includes('private_'),false);
});
test('生产K API读取管道：列表分页／详情／补全及错误不进入DOM，旧偏好不触发回退',{skip:!binary},async t=>{
  const requests=[];let kind='ready',block=false,pending,corrupt=null;
  const raw=()=>postFixture('konachan');
  const pages={read:()=>assert.fail('K API读取不能回退DOM'),api:{read:async request=>{
    requests.push(request);if(block)return new Promise(resolve=>{pending=resolve;});
    if(kind!=='ready')return {kind,body:''};
    if(corrupt!==null)return {kind:'ready',body:corrupt};
    const url=new URL(request.url);
    if(url.pathname==='/tag.json')return {kind:'ready',body:JSON.stringify([{id:1,name:'tattoo',count:10,type:0}])};
    const id=/id:([0-9]+)/.exec(url.searchParams.get('tags') ?? '')?.[1];
    const post={...raw(),id:id?Number(id):1000-Number(url.searchParams.get('page')),rating:'s'};
    assert.equal(url.searchParams.get('api_version'),'2');assert.equal(url.searchParams.get('include_tags'),'1');
    return {kind:'ready',body:JSON.stringify({posts:[post],tags:Object.fromEntries(post.tags.split(' ').filter(Boolean).map(name=>[name,'artist']))})};
  }},cancel(){pending?.({kind:'cancelled',body:''});},close(){pending?.({kind:'cancelled',body:''});}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  const call=async(command,args)=>(await worker.request(command,args)).result;
  assert.equal((await call('get_capabilities')).sites.find(s=>s.site==='konachan').api,true);
  let generation=1;
  for(const connection of ['auto','api','webpage']) {
    const result=await call('list_posts',{spec:{...spec,site:'konachan',rating:'safe',limit:1},mode:'live',connection,generation:generation++});
    assert.equal(result.connection,'api');assert.equal(result.posts[0].site,'konachan');assert.equal(result.fallbackReason,null);
    assert.equal(Object.keys(result.posts[0].tagTypes).length,result.posts[0].tags.length);
    assert.equal(Object.values(result.posts[0].tagTypes).every(value=>value==='artist'),true);
  }
  const next=await call('list_posts',{spec:{...spec,site:'konachan',rating:'safe',page:2,limit:1},mode:'live',generation:generation++});
  assert.equal(next.posts[0].postId,998);
  const detail=await call('reopen_saved_post',{key:{site:'konachan',postId:999},mode:'live',connection:'api',generation:1});
  assert.equal(detail.connection,'api');assert.equal(detail.post.postId,999);
  assert.equal(Object.keys(detail.post.tagTypes).length,detail.post.tags.length);
  await call('release_saved_post',{token:detail.post.previewToken});
  const tags=await call('suggest_tags',{query:{site:'konachan',prefix:'tat',mode:'live',connection:'api',generation:1}});
  assert.equal(tags.connection,'api');assert.equal(tags.items[0].name,'tattoo');
  assert.equal(requests.every(request=>new URL(request.url).origin==='https://konachan.com'&&new URL(request.url).pathname.endsWith('.json')),true);
  for(const body of ['[]','{"posts":[]}','{"posts":[],"tags":{},"votes":{}}']) {
    corrupt=body;
    await assert.rejects(call('list_posts',{spec:{...spec,site:'konachan'},mode:'live',generation:generation++}),{code:'contract'});
  }
  corrupt=null;
  kind='challenge';await assert.rejects(call('list_posts',{spec:{...spec,site:'konachan'},mode:'live',generation:generation++}),{code:'challenge'});
  kind='ready';block=true;
  const pendingGeneration=generation++;
  const waiting=call('list_posts',{spec:{...spec,site:'konachan'},mode:'live',generation:pendingGeneration});
  const rejected=assert.rejects(waiting,{code:'cancelled'});
  for(let i=0;i<100&&!pending;i++)await delay(2);assert.ok(pending);
  await call('cancel_list_request',{generation:pendingGeneration});await rejected;
});
test('生产K高级API查询保留筛选分页和随机语义，隐藏记录不能掩盖契约错误',{skip:!binary},async t=>{
  const requests=[];
  let rows=[];
  const row=(id,patch={})=>({id,width:1920,height:1080,author:'fixture',score:10,rating:'s',tags:'landscape',
    created_at:Date.UTC(2024,1,29)/1000,
    preview_url:'https://konachan.com/data/preview/aa/bb/aabbccddeeff00112233445566778899.jpg',...patch});
  const pages={read:()=>assert.fail('高级API不得读取DOM'),api:{read:async request=>{
    requests.push(new URL(request.url));return {kind:'ready',body:JSON.stringify({posts:rows,tags:{landscape:'general'}})};
  }},cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages,sessionApi:true});
  let generation=1;
  const query={site:'konachan',rating:'safe',page:1,limit:2};
  const read=async patch=>(await worker.request('list_posts',{spec:{...query,...patch},mode:'live',generation:generation++})).result;
  const date={year:2024,month:2,day:29};
  for(const [period,range] of [['day','2024-02-29..2024-02-29'],['week','2024-02-26..2024-03-03'],
    ['month','2024-02-01..2024-02-29'],['year','2024-01-01..2024-12-31']]) {
    rows=[row(3),row(2)];
    const ranked={sort:'score',discovery:{kind:'rankedPeriod',period,date}};
    const first=await read(ranked);assert.equal(first.connection,'api');assert.equal(first.fallbackReason,null);
    const tags=requests.at(-1).searchParams.get('tags');assert.ok(tags.includes(`date:${range}`));assert.ok(tags.includes('order:score'));
    rows=[row(1)];await read({...ranked,page:2});assert.equal(requests.at(-1).searchParams.get('tags'),tags);
    assert.equal(requests.at(-1).searchParams.get('page'),'2');
  }
  const filters={uploader:'fixture',dateRange:{min:date,max:date},width:{min:1800,max:2000},height:{min:1000,max:1200},
    aspectRatio:{min:1.7,max:1.9},aggregateScore:{min:1,max:20},tags:['landscape'],excludedTags:['sky']};
  rows=[row(3),row(2,{rating:'e'})];
  const filtered=await read(filters);assert.deepEqual(filtered.posts.map(p=>p.postId),[3]);
  for(const token of ['user:fixture','date:2024-02-29..2024-02-29','width:1800..2000','height:1000..1200',
    'ratio:1.7..1.9','score:1..20','landscape','-sky','rating:safe'])assert.ok(requests.at(-1).searchParams.get('tags').split(' ').includes(token),token);
  for(const hiddenRating of ['e','unrecognized']) {
    for(const [patch,code] of [[{width:100},'aspect_contract'],[{height:100},'aspect_contract'],
      [{score:0},'score_contract'],[{author:'other'},'contract'],[{created_at:0},'date_contract']]) {
      rows=[row(3),row(2,{rating:hiddenRating,...patch})];await assert.rejects(read(filters),{code});
    }
    for(const sort of ['score','area','ratio','latest']) {
      rows=[row(3),row(2,{rating:hiddenRating,width:3840,score:20})];
      await assert.rejects(read({sort,...(sort==='latest'?{direction:'asc'}:{})}),{code:'order_contract'});
    }
  }
  rows=[row(3),row(1),row(2)];
  const random=await read({limit:3,sort:'random'});assert.equal(random.hasNext,false);
  assert.deepEqual(random.posts.map(p=>p.postId),[3,1,2]);
  const count=requests.length;await assert.rejects(read({sort:'random',page:2}),{code:'invalid_input'});assert.equal(requests.length,count);
  rows=[];const empty=await read({});assert.deepEqual(empty.posts,[]);assert.equal(empty.fallbackReason,null);
  assert.equal(requests.every(url=>url.origin==='https://konachan.com'&&url.pathname==='/post.json'),true);
  assert.equal((await worker.request('get_account_read_status',{site:'konachan'})).result.identity,null);
});
test('API正文转义后超过管道预算返回limit，保留worker与已有本地数据',{skip:!binary},async t=>{
  const body='[]'+'\n'.repeat(2*1024*1024-2);
  const worker=await start(t,undefined,{sessionApi:true,webpages:{
    api:{read:async()=>({kind:'ready',body})},read:()=>assert.fail('不得降级DOM'),cancel(){},close(){}}});
  await assert.rejects(worker.request('list_posts',{spec:{...spec,site:'konachan'},mode:'live',generation:1}),{code:'response_too_large'});
  assert.ok((await worker.request('get_settings')).result);
});

test('Y匿名API诊断只复用固定worker命令，报告不含图片／账号／正文', async()=>{
  const {probe}=require('./yandere-api-read-probe.cjs');
  const calls=[];
  const replies={list_posts:{connection:'api',fallbackReason:null,posts:[{site:'yandere',postId:42,tags:['private_fixture_tag']}]},
    suggest_tags:{connection:'api',fallbackReason:null,items:[{name:'private_fixture_tag'}]},
    reopen_saved_post:{connection:'api',fallbackReason:null,post:{site:'yandere',postId:42,previewToken:'private_fixture_token'}},
    get_account_read_status:{identity:null,sessionGeneration:null,pending:false}};
  const worker={request:async(command,args)=>{calls.push({command,args});return {result:replies[command]};}};
  const result=await probe(worker);
  assert.equal(result.passed,true);assert.equal(result.identityVerified,false);assert.equal(result.webpageRequests,0);
  assert.deepEqual(calls.map(c=>c.command),['list_posts','suggest_tags','reopen_saved_post','release_saved_post','get_account_read_status']);
  assert.deepEqual(calls[0].args,{spec:{site:'yandere',rating:'safe',page:1,limit:24},mode:'live',connection:'api',generation:1});
  assert.deepEqual(calls[2].args.key,{site:'yandere',postId:42});
  assert.equal(JSON.stringify(result).includes('private_fixture'),false);
  for(const failure of ['challenge','network','access_restricted','unexpected_response','rate_limited']) {
    calls.length=0;
    const failed=await probe({request:async(command)=>{calls.push(command);throw {code:failure,message:'private_fixture_secret'};}});
    assert.deepEqual(calls,['list_posts']);assert.equal(failed.passed,false);
    assert.equal(failed.steps[0].kind,failure);assert.equal(JSON.stringify(failed).includes('private_fixture'),false);
  }
});

test('Y匿名API诊断拒绝网页回退、跨站／错误详情和账号许可；空列表不冒记完整通过', async()=>{
  const {probe}=require('./yandere-api-read-probe.cjs');
  for(const variant of ['fallback','site','detail','empty','account','completion','unknown_error','webpage']) {
    const calls=[];
    const worker={request:async(command)=>{
      calls.push(command);
      if(command==='list_posts') {
        if(variant==='unknown_error')throw {code:'private_fixture_secret',message:'private_fixture_secret'};
        if(variant==='webpage')await worker.webpages.read({site:'yandere'});
        return {result:{connection:variant==='fallback'?'webpage':'api',fallbackReason:null,
          posts:variant==='empty'?[]:[{site:variant==='site'?'konachan':'yandere',postId:42}]}};
      }
      if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:variant==='completion'?null:[]}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,
        post:{site:'yandere',postId:variant==='detail'?43:42,previewToken:'fixture'}}};
      return {result:{identity:variant==='account'?{site:'yandere'}:null,sessionGeneration:null,pending:false}};
    }};
    const result=await probe(worker);
    assert.equal(result.passed,false,variant);
    assert.equal(JSON.stringify(result).includes('private_fixture'),false);
    if(['fallback','site','unknown_error','webpage'].includes(variant))assert.deepEqual(calls,['list_posts']);
    if(variant==='empty')assert.equal(result.steps.find(s=>s.name==='detail').kind,'skipped_empty_list');
    if(variant==='detail')assert.equal(calls.includes('release_saved_post'),false);
    if(variant==='completion')assert.equal(calls.includes('reopen_saved_post'),false);
    if(variant==='webpage')assert.equal(result.webpageRequests,1);
  }
});
test('Y查询矩阵固定有界、按代次调用原worker；中途失败即停，空页单列且拒绝跨站／重复／超限结果', async()=>{
  const {probe,queryCases}=require('./yandere-api-read-probe.cjs');
  assert.equal(queryCases().length,20);
  assert.equal(new Set(queryCases().map(([name])=>name)).size,20);
  assert.equal(queryCases().some(([,spec])=>spec.sort==='ratio'&&spec.direction==='asc'),false);
  for(const variant of ['ready','empty','challenge','site','duplicate','oversize','rating']) {
    const calls=[];
    const post={site:'yandere',postId:42,contentRating:'safe'};
    const worker={request:async(command,args)=>{
      calls.push({command,args});
      if(command==='list_posts') {
        const later=args.generation>1;
        if(later&&variant==='challenge')throw {code:'challenge',message:'private_fixture_secret'};
        const posts=later&&variant==='empty'?[]:later&&variant==='duplicate'?[post,post]
          :later&&variant==='oversize'?Array.from({length:25},(_,i)=>({...post,postId:i+1}))
          :[{...post,...(later&&variant==='site'?{site:'konachan'}:{}),
            ...(later&&variant==='rating'?{contentRating:'unknown'}:{})}];
        return {result:{connection:'api',fallbackReason:null,posts}};
      }
      if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[]}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post:{...post,previewToken:'fixture'}}};
      return {result:{identity:null,sessionGeneration:null,pending:false}};
    }};
    const result=await probe(worker,true),success=['ready','empty'].includes(variant);
    assert.equal(result.passed,success,variant);
    assert.equal(result.queryCoverage.completed,success?20:0);
    assert.equal(result.webpageRequests,0);
    assert.equal(JSON.stringify(result).includes('private_fixture'),false);
    const lists=calls.filter(item=>item.command==='list_posts');
    assert.equal(lists.length,success?21:2);
    lists.forEach(({args},i)=>{
      assert.equal(args.generation,i+1);assert.equal(args.connection,'api');
      assert.equal(args.spec.site,'yandere');assert.equal(args.spec.rating,'safe');
      assert.ok(args.spec.limit<=40);
    });
    if(variant==='empty')assert.deepEqual(result.queryCoverage.empty,queryCases().map(([name])=>name));
    if(!success)assert.equal(calls.at(-1).command,'list_posts');
    if(success)assert.equal(calls.at(-1).command,'get_account_read_status');
  }
});
test('Y剩余只读契约：标签类型、公开投稿者、固定两页和空页；失败即停且不输出资料', async()=>{
  const {probe}=require('./yandere-api-read-probe.cjs');
  for(const variant of ['ready','filtered_empty','tag','profile','overlap','empty','challenge']) {
    const calls=[];
    const post={site:'yandere',postId:42,contentRating:'safe',uploader:'private_fixture_user',
      tags:['private_fixture_tag'],tagTypes:{private_fixture_tag:'artist'},previewToken:'fixture'};
    if(variant==='tag')post.tagTypes={not_a_post_tag:'artist'};
    const worker={request:async(command,args)=>{
      calls.push({command,args});
      if(command==='suggest_tags')return {result:{connection:'api',fallbackReason:null,items:[]}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post}};
      if(command==='get_uploader_profile') {
        if(variant==='challenge')throw {code:'challenge',message:'private_fixture_secret'};
        return {result:{id:7,name:variant==='profile'?'wrong':post.uploader}};
      }
      if(command==='list_posts') {
        let posts=[post];
        if(args.generation===3)posts=[{...post,postId:100}];
        if(args.generation===4)posts=[{...post,postId:variant==='overlap'?100:101}];
        if(args.generation===4&&variant==='filtered_empty')posts=[];
        if(args.generation===5)posts=variant==='empty'?[post]:[];
        return {result:{connection:'api',fallbackReason:null,posts}};
      }
      return {result:{identity:null,sessionGeneration:null,pending:false}};
    }};
    const report=await probe(worker,'remaining');
    assert.equal(report.passed,['ready','filtered_empty'].includes(variant),variant);
    assert.equal(report.webpageRequests,0);
    assert.equal(JSON.stringify(report).includes('private_fixture'),false);
    if(variant==='ready')assert.deepEqual(report.steps.map(s=>s.name),[
      'list','completion','detail','tag_types','uploader_profile','uploader_posts','fixed_page_1','fixed_page_2','empty_page','anonymous_status']);
    if(variant==='tag')assert.equal(calls.some(c=>c.command==='get_uploader_profile'),false);
    if(['profile','challenge'].includes(variant))assert.equal(calls.at(-1).command,'get_uploader_profile');
    if(variant==='overlap')assert.equal(calls.at(-1).args.generation,4);
  }
});
test('Y媒体资源流有界且释放：正文截短、超量、错误类型与中断都拒绝', async()=>{
  const {readImage}=require('./yandere-api-read-probe.cjs');
  for(const variant of ['ready','short','extra','mime','zero','network','oversize','chunk','close']) {
    const calls=[];
    const worker={request:async(command,args)=>{
      calls.push({command,args});
      if(command==='acquire_viewer_sample')return {result:'fixture-resource'};
      if(command==='open_preview')return {result:{stream:1,mime:variant==='mime'?'text/html':'image/jpeg',
        size:variant==='oversize'?8*1024*1024+1:3}};
      if(command==='read_preview') {
        if(variant==='network')throw {code:'network'};
        return {result:{done:true},body:Buffer.alloc(['short','close'].includes(variant)?2:variant==='extra'?4:variant==='zero'?0:variant==='chunk'?65537:3)};
      }
      if(command==='close_preview'&&variant==='close')throw {code:'network'};
      return {result:null};
    }};
    if(variant==='ready')assert.equal((await readImage(worker,'fixture',true)).bytes,3);
    else await assert.rejects(readImage(worker,'fixture',true));
    assert.equal(calls.at(-1).command,'release_preview');
    if(variant!=='ready')assert.equal(calls.some(c=>c.command==='close_preview'),true);
    if(['mime','oversize'].includes(variant))assert.equal(calls.some(c=>c.command==='read_preview'),false);
  }
});
test('Y下载诊断只使用临时目录，核验Sample摘要及既有文件不覆盖', async t=>{
  const {downloadProbe}=require('./yandere-api-read-probe.cjs');
  const root=mkdtempSync(join(tmpdir(),'y-download-probe-test-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  const {createHash}=require('node:crypto');
  for(const variant of ['ready','hash','overwrite']) {
    const directory=join(root,variant);mkdirSync(directory);
    const calls=[],body=Buffer.from('fixture-sample');let target,last;
    const worker={request:async(command,args)=>{
      calls.push({command,args});
      if(command==='prepare_download_directory')return {result:{revision:1}};
      if(command==='complete_download_directory'){target=args.path;return {result:target};}
      if(command==='save_post_sample') {
        writeFileSync(join(target,'yandere-42-sample.jpg'),body);
        last={taskId:1,site:'yandere',postId:42,variant:'sample',state:'completed',needsVerification:false,
          destination:join(target,'yandere-42-sample.jpg'),committedBytes:body.length,
          sha256:variant==='hash'?'bad':createHash('sha256').update(body).digest('hex')};
        return {result:{taskId:1}};
      }
      if(command==='save_post_preview') {
        if(variant==='overwrite')writeFileSync(join(target,'yandere-42-preview.jpg'),'changed');
        last={taskId:2,state:'paused',errorCode:'download_exists'};return {result:{taskId:2}};
      }
      if(command==='get_download_tasks')return {result:{items:[last]}};
      assert.fail(command);
    }};
    if(variant==='ready')assert.deepEqual(await downloadProbe(worker,{postId:42,previewToken:'fixture'},directory),{taskId:1,bytes:body.length});
    else await assert.rejects(downloadProbe(worker,{postId:42,previewToken:'fixture'},directory));
    assert.equal(calls.some(c=>c.command==='retry_download'),false);
    if(variant==='hash')assert.equal(calls.some(c=>c.command==='save_post_preview'),false);
  }
});
test('Y下载重启诊断先等待本地恢复、重新授予未记住的目录再只读核验，不重下', async()=>{
  const {verifyRestart}=require('./yandere-api-read-probe.cjs');
  const calls=[];
  const worker={request:async(command,args)=>{
    calls.push({command,args});
    return {result:command==='get_download_recovery'?{running:false}
      :command==='get_download_tasks'?{items:[{taskId:1,needsVerification:true}]}
      :command==='prepare_download_directory'?{revision:7}
      :command==='verify_download'?{state:'completed',needsVerification:false}:null};
  }};
  await verifyRestart(worker,1,'/tmp/owned-probe');
  assert.deepEqual(calls.map(c=>c.command),['get_download_recovery','get_download_tasks',
    'prepare_download_directory','complete_download_directory','verify_download']);
  assert.deepEqual(calls[3].args,{path:'/tmp/owned-probe/probe-downloads',revision:7});
});
test('变体诊断缺少有界合法样本时明确限制，下载失败即停，不探测备用媒体', async t=>{
  const {variantDownloads}=require('./yandere-api-read-probe.cjs');
  const root=mkdtempSync(join(tmpdir(),'variant-probe-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  const calls=[],steps=[];
  const worker={request:async(command)=>{calls.push(command);if(command==='save_post_jpeg')throw {code:'challenge'};return {result:{revision:1}};}};
  await variantDownloads(worker,[],root,steps);
  assert.deepEqual(steps.map(step=>step.kind),['limited_no_bounded_sample','limited_no_bounded_sample']);
  assert.deepEqual(calls,['prepare_download_directory','complete_download_directory']);
  const second=join(root,'second');mkdirSync(second);calls.length=0;steps.length=0;
  await assert.rejects(variantDownloads(worker,[{postId:42,previewToken:'fixture',imageVariants:[{kind:'jpeg',downloadAvailable:true,format:'jpeg',sizeBytes:10}]}],second,steps),{code:'challenge'});
  assert.equal(calls.includes('save_post_original'),false);
  assert.equal(steps[0].kind,'challenge');
});
test('取消重试诊断保留旧记录并核对提交正文；已经完成时不重试或覆盖',async t=>{
  const {cancelRetryProbe}=require('./yandere-api-read-probe.cjs'),{createHash}=require('node:crypto');
  const root=mkdtempSync(join(tmpdir(),'cancel-retry-probe-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  for(const completed of [false,true]){
    const directory=join(root,String(completed));mkdirSync(directory);
    const calls=[],body=Buffer.from('synthetic-sample');let target,retried=false;
    const done=()=>({taskId:2,site:'yandere',postId:42,variant:'sample',state:'completed',needsVerification:false,
      destination:join(target,'yandere-42-sample.jpg'),committedBytes:body.length,sha256:createHash('sha256').update(body).digest('hex')});
    const worker={request:async(command,args)=>{
      calls.push(command);
      if(command==='prepare_download_directory')return {result:{revision:1}};
      if(command==='complete_download_directory'){target=args.path;return {result:null};}
      if(command==='save_post_sample')return {result:{taskId:1}};
      if(command==='cancel_download')return {result:null};
      if(command==='retry_download'){assert.equal(args.taskId,1);retried=true;writeFileSync(join(target,'yandere-42-sample.jpg'),body);return {result:{taskId:2}};}
      if(command==='get_download_tasks')return {result:{items:retried?[done(),{taskId:1,state:'paused'}]:[{taskId:1,state:completed?'completed':'paused',errorCode:'cancelled'}]}};
      assert.fail(command);
    }};
    if(completed)await assert.rejects(cancelRetryProbe(worker,{postId:42,previewToken:'fixture'},directory),{code:'download_completed_before_cancel'});
    else assert.deepEqual(await cancelRetryProbe(worker,{postId:42,previewToken:'fixture'},directory),{bytes:body.length,previousTaskRetained:true});
    assert.equal(calls.filter(command=>command==='retry_download').length,completed?0:1);
  }
});
test('崩溃诊断只在任务落盘后强杀当前worker；不强杀已经完成或无效任务',async t=>{
  const {crashedDownload}=require('./yandere-api-read-probe.cjs');
  const root=mkdtempSync(join(tmpdir(),'crash-download-probe-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  for(const state of ['transferring','completed']){
    const directory=join(root,state);mkdirSync(directory);const calls=[];
    const child=new EventEmitter();child.kill=signal=>{assert.equal(signal,'SIGKILL');calls.push('kill');child.emit('exit',null,signal);return true;};
    const worker={child,request:async(command)=>{calls.push(command);return {result:command==='prepare_download_directory'?{revision:1}:{taskId:3,state}};}};
    if(state==='transferring')assert.deepEqual(await crashedDownload(worker,{postId:42,previewToken:'fixture'},directory),{taskId:3,postId:42});
    else await assert.rejects(crashedDownload(worker,{postId:42,previewToken:'fixture'},directory));
    assert.equal(calls.includes('kill'),state==='transferring');
    if(state==='transferring')assert.ok(calls.indexOf('kill')>calls.indexOf('save_post_sample'));
  }
});
test('异常重启诊断先核验，未知结果不重试，已提交只读核验，缺失才重新授予并显式重试',async t=>{
  const {recoverCrashedDownload}=require('./yandere-api-read-probe.cjs'),{createHash}=require('node:crypto');
  const root=mkdtempSync(join(tmpdir(),'restart-download-probe-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  for(const outcome of ['missing','committed','unknown']){
    const directory=join(root,outcome),target=join(directory,'crash-downloads');mkdirSync(target,{recursive:true});
    const calls=[],body=Buffer.from('synthetic-recovered-sample');let retried=false;
    const done=taskId=>({taskId,site:'yandere',postId:42,variant:'sample',state:'completed',needsVerification:false,
      destination:join(target,'yandere-42-sample.jpg'),committedBytes:body.length,sha256:createHash('sha256').update(body).digest('hex')});
    if(outcome==='committed')writeFileSync(join(target,'yandere-42-sample.jpg'),body);
    const worker={request:async(command,args)=>{
      calls.push(command);
      if(command==='get_download_recovery')return {result:{running:false}};
      if(command==='get_download_tasks')return {result:{items:retried?[done(4),{taskId:3,state:'paused'}]:[{taskId:1,state:'paused'},{taskId:2,state:'completed'},{taskId:3,state:'paused'}]}};
      if(command==='prepare_download_directory')return {result:{revision:1}};
      if(command==='complete_download_directory'){assert.equal(args.path,target);return {result:null};}
      if(command==='verify_download')return {result:outcome==='committed'?done(3):{state:'paused',needsVerification:outcome==='unknown',errorCode:'file_missing'}};
      if(command==='reopen_saved_post')return {result:{connection:'api',fallbackReason:null,post:{site:'yandere',postId:42,previewToken:'fresh-fixture'}}};
      if(command==='retry_download'){assert.deepEqual(args,{taskId:3,token:'fresh-fixture'});retried=true;writeFileSync(join(target,'yandere-42-sample.jpg'),body);return {result:{taskId:4}};}
      assert.fail(command);
    }};
    if(outcome==='unknown')await assert.rejects(recoverCrashedDownload(worker,{taskId:3,postId:42},directory));
    else assert.deepEqual(await recoverCrashedDownload(worker,{taskId:3,postId:42},directory),{bytes:body.length,
      outcome:outcome==='committed'?'committed_before_kill_read_only_verified':'missing_verified_then_explicit_retry'});
    assert.equal(calls.filter(command=>command==='retry_download').length,outcome==='missing'?1:0);
    if(outcome==='missing')assert.ok(calls.indexOf('verify_download')<calls.indexOf('reopen_saved_post'));
  }
});
test('真实worker的同Session API探测复用生产管道和Rust解析，不加载业务网页或授予账号', {skip:!binary}, async t => {
  const requests=[];
  let body=JSON.stringify([{id:42,width:1200,height:900,author:'fixture',score:1,rating:'s',tags:'blue',
    preview_url:'https://konachan.com/data/preview/aa/bb/aabbccddeeff00112233445566778899.jpg'}]);
  const webpages={api:{async read(request){requests.push(request);return {kind:'ready',body};}},
    read(){assert.fail('不得读取DOM');},cancel(){},close(){}};
  const worker=await start(t,null,{webpages});
  assert.equal(require('../desktop/worker.cjs').COMMANDS.has('probe_session_api'),false);
  const result=(await worker.request('probe_session_api',{site:'konachan'})).result;
  assert.deepEqual(result,{site:'konachan',count:1,identityVerified:false});
  assert.equal(requests.length,1);assert.equal(requests[0].url,'https://konachan.com/post.json?page=1&limit=1');
  body='[]'; assert.equal((await worker.request('probe_session_api',{site:'konachan'})).result.count,0);
  body='[{"id":42}]'; await assert.rejects(worker.request('probe_session_api',{site:'konachan'}),e=>e.code==='contract');
  for(const kind of ['challenge','restricted','rate_limited','unexpected_response','cancelled','timeout']){
    webpages.api.read=async()=>({kind,body:''});
    await assert.rejects(worker.request('probe_session_api',{site:'konachan'}));
  }
  await assert.rejects(worker.request('probe_session_api',{site:'yandere'}),e=>e.code==='api_contract_pending');
});
test('真实API登录先清本站旧绑定，网络失败不读身份DOM或保存凭据；取消早到封住迟到登录', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'desktop-api-login-'));t.after(()=>rmSync(root,{recursive:true,force:true}));
  const {SessionLifecycle}=require('../desktop/session-lifecycle.cjs'),{AccountRecovery}=require('../desktop/account-recovery.cjs');
  const {SessionProfiles}=require('../desktop/session-profiles.cjs'),{prepareProfile}=require('../desktop/profile.cjs');
  const {WebpageRoles}=require('../desktop/webpages.cjs');
  const profile=prepareProfile(join(root,'profile')),lifecycle=await SessionLifecycle.open(join(profile.path,'state'));
  await lifecycle.remember('yandere',7);await lifecycle.remember('konachan',8);
  const sessions=new Map(),cleared=[];
  const make=key=>{
    if(!sessions.has(key)){
      const s=new EventEmitter();Object.assign(s,{storagePath:null,setPermissionCheckHandler(){},setPermissionRequestHandler(){},
        webRequest:{onBeforeRequest(){}},closeAllConnections:async()=>{},clearCache:async()=>{},
        clearStorageData:async()=>{cleared.push(key);}});sessions.set(key,s);
    }return sessions.get(key);
  };
  const profiles=new SessionProfiles({session:{fromPartition:make,fromPath:make},profile,security:{mode:'memory'}});
  const pages=new WebpageRoles({BrowserWindow:class{constructor(){assert.fail('API登录不能打开业务网页');}},profiles,lifecycle});
  const requests=[],read=pages.read.bind(pages);pages.read=request=>{requests.push(request);return read(request);};
  const names=['HTTPS_PROXY','https_proxy','HTTP_PROXY','http_proxy','ALL_PROXY','all_proxy','NO_PROXY','no_proxy'];
  const previous=Object.fromEntries(names.map(key=>[key,process.env[key]]));
  let worker;
  try {
    for(const name of names)process.env[name]=name.toLowerCase()==='no_proxy'?'':'http://127.0.0.1:0';
    worker=await start(t,join(root,'data'),{webpages:pages});
  } finally {for(const name of names)if(previous[name]===undefined)delete process.env[name];else process.env[name]=previous[name];}
  const accounts=new AccountRecovery({worker,lifecycle,eligible:()=>false,prepare:(...args)=>pages.prepareAccount(...args)});
  const args={input:{site:'yandere',username:'synthetic',password:'synthetic_not_a_secret'},generation:2,remember:false};
  await assert.rejects(worker.request('connect_account_read',{...args,input:{...args.input,site:'konachan'}}),{code:'auth_unverified'});
  assert.equal(requests.length,0);
  await assert.rejects(accounts.request('connect_account_read',args),{code:'network'});
  assert.equal(requests.length,1);assert.equal(requests[0].url,'https://yande.re/user/logout');
  assert.ok(cleared.length);assert.equal(lifecycle.expected('yandere'),undefined);assert.equal(lifecycle.blocked('yandere'),false);
  assert.equal(lifecycle.expected('konachan'),8);
  assert.equal((await worker.request('get_account_read_status',{site:'yandere'})).result.identity,null);
  for(const command of ['refresh_account_mirror','continue_account_mirror','probe_account_post','verify_account_mirror','probe_account_unvoted','probe_account_pagination']) {
    const params=command.includes('account_mirror')&&!command.startsWith('verify')
      ?{site:'yandere',sessionGeneration:2,generation:3}
      :{query:{site:'yandere',sessionGeneration:2,...(command==='probe_account_pagination'?{}:{postId:42})},generation:3};
    await assert.rejects(worker.request(command,params),{code:'login_required'});
  }
  for(const name of ['wallpaper.sqlite3','wallpaper.sqlite3-wal']) {
    const path=join(root,'data',name);
    if(existsSync(path))assert.equal(readFileSync(path).includes(Buffer.from(args.input.password)),false);
  }
  const state=JSON.parse(readFileSync(join(profile.path,'state','yandere.json'),'utf8'));
  assert.deepEqual(state,{v:1,state:'revoked'});
  await accounts.request('cancel_account_read',{site:'yandere',generation:4});
  await assert.rejects(accounts.request('connect_account_read',{...args,generation:3}),{code:'cancelled'});
  assert.equal(requests.length,1);
});

test('真实worker运行身份与启动路径的完整摘要／大小一致，重复读取复用已验证身份', {skip:!binary}, async t=>{
  const {verifyIdentity}=require('../desktop/worker.cjs');
  const {createHash}=require('node:crypto'),{createReadStream,statSync}=require('node:fs');
  const hash=createHash('sha256');for await(const chunk of createReadStream(binary))hash.update(chunk);
  const worker=await start(t);
  const expected={version:JSON.parse(readFileSync(resolve(__dirname,'../package.json'),'utf8')).version,sha256:hash.digest('hex'),bytes:statSync(binary).size};
  assert.deepEqual(await verifyIdentity(worker,expected),expected);
  assert.deepEqual(await verifyIdentity(worker,expected),expected);
  const {runningBuild}=await import('../src/lib/build-identity.ts');
  assert.deepEqual(runningBuild((await worker.request('get_running_build')).result),expected);
  await assert.rejects(verifyIdentity(worker,{...expected,bytes:expected.bytes+1}),/desktop_worker_build_mismatch/);
});


test('登录保存检查只返回有限内存状态，弱／未知／异常后端不开放持久分区或调用加密',async()=>{
  const {sessionSecurity,memoryPartition}=require('../desktop/session-policy.cjs');
  const {webpageSecurityReason}=await import('../src/lib/account-session.ts');
  for(const backend of ['basic_text','unknown',undefined,'kwallet','kwallet5','kwallet6','gnome_libsecret','future']){
    const status=sessionSecurity({getSelectedStorageBackend:()=>backend,
      isEncryptionAvailable:()=>{throw new Error('must_not_call');},encryptString:()=>{throw new Error('must_not_call');}},'enabled');
    assert.equal(status.mode,'memory');assert.ok(webpageSecurityReason(status));
    assert.equal(status.reason,backend==='basic_text'?'weak_backend':['kwallet','kwallet5','kwallet6','gnome_libsecret'].includes(backend)?'profile_unverified':'backend_unknown');
  }
  assert.equal(sessionSecurity({getSelectedStorageBackend(){throw new Error('fixture');}},'enabled').reason,'storage_unavailable');
  for(const site of ['yandere','konachan'])assert.equal(memoryPartition(site),`desktop-webpage-${site}`);
  for(const site of ['persist:konachan','other',null])assert.throws(()=>memoryPartition(site));
  for(const value of [null,{}, {mode:'persistent',reason:'profile_unverified'}, {mode:'memory',reason:'future'},
    {mode:'memory',reason:'profile_unverified',cookie:'forbidden'}])assert.throws(()=>webpageSecurityReason(value));
});
test('恢复窗口只发送有限清单，等待匹配就绪；重复、frame失效与启动失败不冒记打开', async () => {
  const {RecoveryWindows}=require('../desktop/recovery.cjs');
  const children=[],launches=[];let current=true;
  const windows=new RecoveryWindows({executable:'/fixed/electron',entry:'/fixed/main.cjs',current:()=>current,
    timeout:30,spawnProcess:(...args)=>{
      launches.push(args);const child=new EventEmitter();children.push(child);
      child.connected=true;child.killed=false;child.kill=()=>{child.killed=true;queueMicrotask(()=>child.emit('exit'));};
      child.disconnect=()=>{child.connected=false;};child.unref=()=>{child.unreferenced=true;};return child;
    }});
  const args={expected:{id:'recovered-1-2',databaseSha256:'a'.repeat(64)}};
  for(const invalid of [{...args,path:'/arbitrary'},{expected:{id:'../../escape'}},
    {expected:{...args.expected,path:'/arbitrary'}},{expected:{...args.expected,huge:'x'.repeat(20000)}}])
    await assert.rejects(windows.launch(invalid),{code:'recovery_profile_launch'});
  assert.equal(children.length,0);
  const opening=windows.launch(args);await assert.rejects(windows.launch(args),{code:'recovery_profile_busy'});
  assert.deepEqual(launches[0].slice(0,2),['/fixed/electron',['/fixed/main.cjs']]);
  assert.equal(launches[0][2].detached,true);
  assert.deepEqual(JSON.parse(launches[0][2].env.ANIMEWALLPAPER_ELECTRON_RECOVERY),args.expected);
  children[0].emit('message',{v:1,event:'recovery_ready',id:args.expected.id});
  assert.equal(await opening,null);assert.equal(children[0].killed,false);assert.equal(children[0].unreferenced,true);
  current=false;assert.equal(children[0].killed,false);current=true;
  children[0].emit('exit');assert.equal(windows.children.size,0);
  const wrong=windows.launch(args);children[1].emit('message',{v:1,event:'recovery_ready',id:'recovered-2-3'});
  await assert.rejects(wrong,{code:'recovery_profile_launch'});assert.equal(children[1].killed,true);
  const stale=windows.launch(args,()=>current);current=false;
  children[2].emit('message',{v:1,event:'recovery_ready',id:args.expected.id});
  await assert.rejects(stale,{code:'recovery_profile_launch'});assert.equal(children[2].killed,true);current=true;
  await assert.rejects(windows.launch(args),{code:'recovery_profile_launch'});
  assert.equal(children[3].killed,true);
  const failed=windows.launch(args);children[4].emit('error',new Error('fixture'));
  await assert.rejects(failed,{code:'recovery_profile_launch'});assert.equal(windows.children.size,0);
  for(let index=0;index<4;index++){
    const id=`recovered-2-${index}`,pending=windows.launch({expected:{id}});
    children.at(-1).emit('message',{v:1,event:'recovery_ready',id});await pending;
  }
  await assert.rejects(windows.launch({expected:{id:'recovered-2-5'}}),{code:'recovery_profile_busy'});
  for(const child of [...windows.children.values()])child.emit('exit');
});

test('真实进程就绪管道：父启动器退出后已确认的独立子进程继续工作且可结束',async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-recovery-process-'));
  const entry=join(root,'child.cjs'),launcher=join(root,'launcher.cjs'),receipt=join(root,'receipt'),stop=join(root,'stop'),finished=join(root,'finished'),opened=join(root,'opened');
  t.after(async()=>{writeFileSync(stop,'stop');for(let attempt=0;!existsSync(finished)&&attempt<220;attempt++)await delay(25);
    rmSync(root,{recursive:true,force:true});});
  writeFileSync(entry,`const fs=require('node:fs');
const expected=JSON.parse(process.env.ANIMEWALLPAPER_ELECTRON_RECOVERY);
let ready=false,ticks=0;
process.on('exit',()=>fs.writeFileSync(${JSON.stringify(finished)},'finished'));
process.on('disconnect',()=>{if(!ready)process.exit(1);});
setInterval(()=>{if(fs.existsSync(${JSON.stringify(stop)}))process.exit(0);fs.writeFileSync(${JSON.stringify(receipt)},String(++ticks));},20);
ready=true;process.send({v:1,event:'recovery_ready',id:expected.id},error=>{if(error)process.exit(1);});
setTimeout(()=>process.exit(0),5000);
`);
  writeFileSync(launcher,`const {RecoveryWindows}=require(${JSON.stringify(resolve(__dirname,'../desktop/recovery.cjs'))});
const windows=new RecoveryWindows({executable:process.execPath,entry:${JSON.stringify(entry)},current:()=>true,timeout:2000});
windows.launch({expected:{id:'recovered-1-2'}}).then(()=>{require('node:fs').writeFileSync(${JSON.stringify(opened)},'ready');}).catch(()=>process.exit(1));
`);
  const parent=spawn(process.execPath,[launcher],{stdio:'ignore'});
  const [code]=await once(parent,'close');assert.equal(code,0);
  assert.equal(readFileSync(opened,'utf8'),'ready');
  for(let attempt=0;!existsSync(receipt)&&attempt<20;attempt++)await delay(20);
  const before=Number(readFileSync(receipt,'utf8'));await delay(70);
  assert.ok(Number(readFileSync(receipt,'utf8'))>before);
  writeFileSync(stop,'stop');
  for(let attempt=0;!existsSync(finished)&&attempt<40;attempt++)await delay(25);
  assert.equal(existsSync(finished),true);
});

test('真实独立恢复worker与原库并存，目标互斥、关闭原库后可用并保留副本修改', {skip:!binary||process.platform!=='linux'}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-independent-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  let original=await start(t,root);
  const call=async(command,args)=>(await original.request(command,args)).result;
  await call('save_rating',{rating:'safe'});
  const {path:ignored,summary:ignoredSummary,...snapshot}=await call('create_database_snapshot');
  const {path:profilePath,...expected}=await call('create_database_recovery_profile',{expected:snapshot});
  await call('save_rating',{rating:'explicit'});
  let copy=await start(t,root,{recoveryProfile:expected});
  const read=async(command,args)=>(await copy.request(command,args)).result;
  assert.equal((await read('get_settings')).rating,'safe');
  assert.equal((await call('get_settings')).rating,'explicit');
  assert.equal((await read('get_capabilities')).platform.recoverySelection,false);
  assert.equal((await read('get_recovery_selection')).supported,false);
  assert.equal((await read('get_account_read_status',{site:'yandere'})).identity,null);
  assert.equal((await read('get_account_read_status',{site:'konachan'})).identity,null);
  assert.equal(await read('get_download_directory'),join(profilePath,'saved-previews'));
  assert.deepEqual(await read('get_preview_cache_status'),{persistent:true});
  assert.equal((await read('get_database_snapshots')).items.length,0);
  assert.equal((await call('get_database_snapshots')).items.length,1);
  await assert.rejects(call('review_recovery_selection',{profileId:expected.id,discardPending:false}),{code:'recovery_profile_busy'});
  const duplicate=await start(t,root,{recoveryProfile:expected});
  await assert.rejects(duplicate.request('get_settings'));await duplicate.stop();
  await original.stop();
  await read('save_rating',{rating:'questionable'});
  assert.equal((await read('get_settings')).rating,'questionable');
  await copy.stop();
  copy=await start(t,root,{recoveryProfile:expected});
  assert.equal((await read('get_settings')).rating,'questionable');
  await copy.stop();
  const stale=await start(t,root,{recoveryProfile:{...expected,databaseSha256:'0'.repeat(64)}});
  await assert.rejects(stale.request('get_settings'));await stale.stop();
  writeFileSync(join(root,'recovery-selection.json'),'invalid-preserve');
  original=await start(t,root);
  await assert.rejects(call('get_settings'),{code:'recovery_selection_file'});
  copy=await start(t,root,{recoveryProfile:expected});
  assert.equal((await read('get_settings')).rating,'questionable');
  assert.equal(readFileSync(join(root,'recovery-selection.json'),'utf8'),'invalid-preserve');
  await copy.stop();await original.stop();rmSync(join(root,'recovery-selection.json'));
  // 已绑定目录即使被同字节副本替换，也不能重新获得独立窗口许可。
  const bytes=readFileSync(join(profilePath,'wallpaper.sqlite3'));
  renameSync(profilePath,profilePath+'-preserved');mkdirSync(join(profilePath,'saved-previews'),{recursive:true});
  writeFileSync(join(profilePath,'wallpaper.sqlite3'),bytes);
  const replaced=await start(t,root,{recoveryProfile:expected});
  await assert.rejects(replaced.request('get_settings'));await replaced.stop();
  original=await start(t,root);
  assert.equal((await call('get_settings')).rating,'explicit');
  assert.equal((await call('get_recovery_selection')).nextProfileId,null);
  await original.stop();
});
function frame(header, body = Buffer.alloc(0)) {
  const json = Buffer.from(JSON.stringify({ v: 1, id: 1, bodyBytes: body.length, ...header }));
  const length = Buffer.alloc(4); length.writeUInt32BE(json.length);
  return Buffer.concat([length, json, body]);
}
test('帧在任意分块与粘包下保持二进制正文和回执关联', () => {
  const wire = Buffer.concat([frame({ result: { done: true } }, Buffer.from([0, 255, 10])), frame({ id: 2, result: null })]);
  for (const step of [1, 3, 7, wire.length]) {
    const parser = new Frames(), received = [];
    parser.on('frame', (header, body) => received.push([header, body]));
    for (let offset = 0; offset < wire.length; offset += step) parser.push(wire.subarray(offset, offset + step));
    assert.equal(received.length, 2); assert.equal(received[1][0].id, 2);
    assert.deepEqual(received[0][1], Buffer.from([0, 255, 10])); assert.equal(parser.buffer.length, 0);
  }
});
test('拒绝超长帧、正文、版本与非安全身份', () => {
  for (const header of [{ bodyBytes: 65537 }, { bodyBytes: -1 }, { v: 2 }, { id: 2 ** 53 }, { id: 0 }])
    assert.throws(() => new Frames().push(frame(header)));
  const length = Buffer.alloc(4); length.writeUInt32BE(1048577);
  assert.throws(() => new Frames().push(length));
});
test('反向清理事件只接受有限固定结构，不向preload开放DOM完成消息', async () => {
  const request={rid:1,site:'yandere',generation:1,url:'https://yande.re/user/logout'};
  const parser=new Frames(); const received=[];
  parser.on('frame', header=>received.push(header));
  parser.push(frame({id:0,event:'webpage_read',request}));
  assert.equal(received[0].request.rid,1);
  for(const change of [{event:'exec'}, {request:{...request,url:'https://yande.re/post.json?page=1&limit=1'}},
    {request:{...request,site:'konachan'}}, {extra:true}, {bodyBytes:1}])
    assert.throws(()=>new Frames().push(frame({id:0,event:'webpage_read',request,...change})));
});
test('API事件与DOM事件独立校验，不能混用通道或附加写入参数', () => {
  const request={rid:1,site:'konachan',url:'https://konachan.com/post.json?page=1&limit=1'};
  const parser=new Frames(), received=[];
  parser.on('frame',header=>received.push(header));
  for(const event of ['api_read','api_cancel'])parser.push(frame({id:0,event,request}));
  assert.equal(received.length,2);
  for(const change of [{event:'webpage_read'},{request:{...request,url:'https://konachan.com/post?page=1&limit=1'}},
    {request:{...request,url:request.url+'&login=secret'}},{request:{...request,method:'POST'}},
    {request:{...request,site:'yandere'}},{bodyBytes:1}])
    assert.throws(()=>new Frames().push(frame({id:0,event:'api_read',request,...change})));
});
test('受控写回事件绑定账号代次且不能冒充读取或DOM通道',()=>{
  const request={rid:1,site:'konachan',url:'https://konachan.com/post/vote.json',purpose:'account_vote',generation:7,
    vote:{postId:410399,accountId:9,sessionGeneration:7,baseVote:0,targetVote:3}};
  const parser=new Frames();
  for(const event of ['api_vote','api_cancel'])parser.push(frame({id:0,event,request}));
  for(const event of ['api_read','webpage_read'])assert.throws(()=>new Frames().push(frame({id:0,event,request})));
  for(const change of [{generation:8},{site:'yandere'},{url:request.url+'?id=410399'},
    {vote:{...request.vote,accountId:0}},{vote:{...request.vote,targetVote:4}},{password:'synthetic'}])
    assert.throws(()=>new Frames().push(frame({id:0,event:'api_vote',request:{...request,...change}})));
});
test('JPEG请求事件只接受有界Rust声明，取消仅同站固定JPEG，不混入API／DOM或任意文件',()=>{
  const request={rid:1,site:'konachan',url:'https://konachan.com/jpeg/0123456789abcdef0123456789abcdef/Konachan.com%20-%207%20fixture.jpg',bytes:100};
  const parser=new Frames();parser.push(frame({id:0,event:'jpeg_read',request}));
  const {bytes,...cancel}=request;parser.push(frame({id:0,event:'jpeg_cancel',request:cancel}));
  for(const patch of [{site:'yandere'},{bytes:20*1024*1024+1},{bytes:0},{url:'file:///private'},{path:'/private'}])
    assert.throws(()=>new Frames().push(frame({id:0,event:'jpeg_read',request:{...request,...patch}})));
  for(const event of ['api_read','webpage_read'])assert.throws(()=>new Frames().push(frame({id:0,event,request})));
});
test('桥接只接受本地主窗口的主 frame，远端与 iframe 被拒绝', () => {
  const frame = { url: 'app://ui/index.html' }, webContents = { mainFrame: frame };
  const window = { isDestroyed: () => false, webContents };
  assert.equal(trusted({ sender: webContents, senderFrame: frame }, window), true);
  assert.equal(trusted({ sender: {}, senderFrame: frame }, window), false);
  assert.equal(trusted({ sender: webContents, senderFrame: { url: frame.url } }, window), false);
  frame.url = 'https://konachan.com';
  assert.equal(trusted({ sender: webContents, senderFrame: frame }, window), false);
});
test('网页收藏缩略图与高清打开使用对应等待预算，普通本地命令仍有短超时',async()=>{
  const timers=[],child=new EventEmitter();
  child.stdout=new EventEmitter();child.stderr={resume(){}};child.stdin=new EventEmitter();
  child.stdin.write=(_wire,done)=>done?.();
  const context={module:{exports:{}},Buffer,process:{env:{}},
    setTimeout:(_callback,ms)=>{timers.push(ms);return ms;},clearTimeout(){},
    require:name=>name==='node:child_process'?{spawn:()=>child}:name.startsWith('./')?require('../desktop/'+name.slice(2)):require(name)};
  vm.runInNewContext(readFileSync(resolve(__dirname,'../desktop/worker.cjs'),'utf8'),context);
  const worker=new context.module.exports.Worker('fixture','fixture');
  const requests=[worker.request('load_favorite_preview',{mode:'live'}),worker.request('open_preview',{resource:'fixture'}),
    worker.request('get_settings'),worker.request('load_favorite_preview',{mode:'offline'}),
    worker.request('refresh_account_mirror'),worker.request('continue_account_mirror'),worker.request('review_account_vote'),worker.request('probe_account_post'),worker.request('verify_account_mirror'),worker.request('inspect_account_sync'),worker.request('confirm_account_vote')];
  assert.deepEqual(timers,[320000,62000,32000,32000,320000,320000,320000,320000,320000,320000,320000]);
  for(let id=1;id<=requests.length;id++)child.stdout.emit('data',frame({id,result:null}));
  await Promise.all(requests);assert.equal(worker.pending.size,0);
});
test('正常关闭立即终结在途调用、清除旧超时；迟到回执不强杀宽限期内的worker', async()=>{
  for (const force of [false,true]) {
    const timers=new Map(),kills=[],child=new EventEmitter();let nextTimer=0,closed=0,ended=0;
    child.exitCode=null;child.signalCode=null;
    child.stdout=new EventEmitter();child.stderr={resume(){}};child.stdin=new EventEmitter();
    child.stdin.write=(_wire,done)=>done?.();child.stdin.end=()=>{ended++;};
    child.kill=signal=>{kills.push(signal);return true;};
    const context={module:{exports:{}},Buffer,process:{env:{}},
      setTimeout:(callback,ms)=>{const id=++nextTimer;timers.set(id,{callback,ms});return id;},
      clearTimeout:id=>timers.delete(id),
      require:name=>name==='node:child_process'?{spawn:()=>child}:name.startsWith('./')?require('../desktop/'+name.slice(2)):require(name)};
    vm.runInNewContext(readFileSync(resolve(__dirname,'../desktop/worker.cjs'),'utf8'),context);
    let complete,written=0;
    child.stdin.write=(_wire,done)=>{written++;done?.();};
    const worker=new context.module.exports.Worker('fixture','fixture',{webpages:{close(){closed++;},read:()=>new Promise(resolve=>complete=resolve)}});
    const reading=worker.readWebpage({rid:1,site:'konachan',url:'https://konachan.com/post?page=1&limit=1'});
    let rejected=false;
    const pending=worker.request('get_settings').catch(error=>{rejected=true;assert.equal(error.message,'worker_stopped');});
    const stopping=worker.stop(),again=worker.stop();
    await Promise.resolve();
    assert.equal(rejected,true);assert.equal(worker.pending.size,0);
    assert.equal(worker.webRequests.size,0);
    assert.deepEqual([...timers.values()].map(timer=>timer.ms),[5000]);
    assert.equal(ended,1);assert.equal(closed,1);
    child.stdout.emit('data',frame({id:1,result:null}));
    complete({kind:'ready',html:'late'});await reading;
    assert.equal(written,1);
    assert.deepEqual(kills,[]);
    if(force) {
      [...timers.values()][0].callback();assert.deepEqual(kills,['SIGKILL']);child.signalCode='SIGKILL';
    } else child.exitCode=0;
    child.emit('close',child.exitCode,child.signalCode);
    await Promise.all([pending,stopping,again]);
    assert.equal(timers.size,0);assert.equal(closed,1);
    await assert.rejects(worker.request('get_settings'));
  }
});
test('preload 不暴露通用 IPC、文件或内部图片流命令', async () => {
  let exposed, called = [];
  const events = new (require('node:events').EventEmitter)();
  vm.runInNewContext(readFileSync(resolve(__dirname, '../desktop/preload.cjs'), 'utf8'), {
    require: name => { assert.equal(name, 'electron'); return {
      contextBridge: { exposeInMainWorld: (_name, value) => exposed = value },
      ipcRenderer: { invoke: async (...args) => { called.push(args); return { result: 42 }; },
        on: (...args) => events.on(...args), removeListener: (...args) => events.removeListener(...args) },
    }; },
  });
  assert.deepEqual(Object.keys(exposed), ['version', 'supports', 'onSiteApiReady', 'invoke']);
  const ready=[];
  const unsubscribe=exposed.onSiteApiReady(site=>ready.push(site));
  for (const site of ['yandere', {}, 'konachan']) events.emit('desktop:site-api-ready', {privateEvent:true}, site);
  assert.deepEqual(ready,['konachan']);unsubscribe();
  events.emit('desktop:site-api-ready',{},'konachan');assert.deepEqual(ready,['konachan']);
  assert.equal(exposed.supports('save_display'), true);
  assert.equal(exposed.supports('probe_session_api'), false);
  assert.equal(exposed.supports('read_preview'), false);
  assert.equal(exposed.supports('get_download_tasks'), true);
  assert.equal(exposed.supports('set_window_theme'), false);
  for (const command of require('../desktop/worker.cjs').COMMANDS) assert.equal(exposed.supports(command), true, command);
  assert.equal(await exposed.invoke('get_settings'), 42);
  for (const command of ['open_preview', 'read_preview', 'exec', 'open_file', 'login_account', 'webpage_result', 'prepare_download_directory', 'complete_download_directory',
    'prepare_favorite_export_directory','complete_favorite_export_directory','begin_favorite_import','append_favorite_import','review_favorite_import','commit_favorite_import','cancel_favorite_import']) await assert.rejects(exposed.invoke(command));
  assert.equal(called.length, 1);
});
test('仅主窗口的明确启动标记启用标题栏主题桥接，系统标题栏保持原接口', () => {
  for (const argv of [[], ['--animewallpaper-custom-titlebar'], ['--animewallpaper-recovery-window','--animewallpaper-custom-titlebar']]) {
    let exposed;
    vm.runInNewContext(readFileSync(resolve(__dirname,'../desktop/preload.cjs'),'utf8'), {
      process:{argv},
      require:()=>({contextBridge:{exposeInMainWorld:(_name,value)=>{exposed=value;}},ipcRenderer:{}}),
    });
    assert.equal(exposed.supports('set_window_theme'),argv.includes('--animewallpaper-custom-titlebar'));
    assert.equal(exposed.supports('window_close'),false);
    assert.equal(exposed.supports('launch_recovery_profile'),!argv.includes('--animewallpaper-recovery-window'));
  }
});
test('下载目录来自原生选择，取消不提交；已确认目录直接保存，拒绝渲染器路径', async()=>{
  const { DownloadActions }=require('../desktop/downloads.cjs');
  const calls=[];let cancelled=true,confirmed=false;
  const worker={request:async(command,args)=>{
    calls.push({command,args});
    return {result:command==='prepare_download_directory'?{revision:confirmed?null:7,path:'/default'}
      :command==='complete_download_directory'?args.path:{taskId:1}};
  }};
  const dialog={showOpenDialog:async(_window,options)=>{calls.push({command:'dialog',options});return {canceled:cancelled,filePaths:cancelled?[]:['/chosen']};}};
  const actions=new DownloadActions({worker,dialog,window:{},current:()=>true});
  await assert.rejects(actions.request('choose_download_directory',{path:'/renderer'}),{code:'invalid_input'});
  assert.equal(calls.length,0);
  await assert.rejects(actions.request('save_post_sample',{token:'1-yandere-9',path:'/renderer'}),{code:'invalid_input'});
  await assert.rejects(actions.request('save_post_sample',{token:'1-yandere-9'}),{code:'download_directory_cancelled'});
  assert.deepEqual(calls.map(c=>c.command),['prepare_download_directory','dialog']);
  cancelled=false;calls.length=0;
  assert.deepEqual(await actions.request('save_post_sample',{token:'1-yandere-9'}),{taskId:1});
  assert.deepEqual(calls.map(c=>c.command),['prepare_download_directory','dialog','complete_download_directory','save_post_sample']);
  assert.deepEqual(calls[1].options,{properties:['openDirectory'],defaultPath:'/default'});
  assert.deepEqual(calls[2].args,{revision:7,path:'/chosen'});
  confirmed=true;calls.length=0;
  await actions.request('save_post_original',{token:'1-konachan-9'});
  assert.deepEqual(calls.map(c=>c.command),['prepare_download_directory','save_post_original']);
});
test('目录选择串行且窗口／原frame失效后拒绝迟到路径；失败后可显式重试', async()=>{
  const { DownloadActions }=require('../desktop/downloads.cjs');
  let finish,frame=true;const calls=[];
  const actions=new DownloadActions({worker:{request:async(command)=>{calls.push(command);return {result:{revision:1,path:'/default'}};}},
    dialog:{showOpenDialog:()=>new Promise(resolve=>finish=resolve)},window:{},current:()=>true});
  const pending=actions.request('choose_download_directory',undefined,()=>frame);
  for(let i=0;i<10&&!finish;i++)await delay(1);
  await assert.rejects(actions.request('save_post_preview',{token:'lease'}),{code:'download_busy'});
  const rejected=assert.rejects(pending,{code:'cancelled'});frame=false;
  finish({canceled:false,filePaths:['/late']});await rejected;
  assert.deepEqual(calls,['prepare_download_directory']);
  frame=true;const retry=actions.request('choose_download_directory');
  await delay(1);finish({canceled:true,filePaths:[]});assert.equal(await retry,null);
});
test('异常原生目录响应不落库、不启动任务，也不保留忙状态',async()=>{
  const { DownloadActions }=require('../desktop/downloads.cjs');
  for(const filePaths of [[],['/a','/b'],['relative'],['/bad\0path']]) {
    const calls=[];
    const actions=new DownloadActions({worker:{request:async command=>{calls.push(command);return {result:{revision:1,path:'/default'}};}},
      dialog:{showOpenDialog:async()=>({canceled:false,filePaths})},window:{},current:()=>true});
    await assert.rejects(actions.request('save_post_jpeg',{token:'lease'}),{code:'download_directory_failed'});
    assert.deepEqual(calls,['prepare_download_directory']);assert.equal(actions.busy,false);
  }
});
test('统一桌面桥接仅接受Electron；无宿主时拒绝调用', async t => {
  const previous = global.window, previousTauri = global.isTauri;
  t.after(() => { if (previous === undefined) delete global.window; else global.window = previous;
    if (previousTauri === undefined) delete global.isTauri; else global.isTauri = previousTauri; });
  const bridge = await import('../src/lib/desktop.ts');
  global.window = { animeDesktop: { version: 1, invoke: async (command, args) => ({ command, args, via: 'electron' }) } };
  assert.equal(bridge.isDesktop(), true);
  assert.equal(bridge.supportsDesktopAction('get_download_tasks'), false);
  assert.equal((await bridge.invoke('get_settings')).via, 'electron');
  const reactive = new Proxy({site:'yandere',tags:new Proxy(['blue'],{}),dateRange:new Proxy({from:'2026-11-01',to:null},{})},{});
  assert.throws(()=>structuredClone({spec:reactive}));
  const received=[];
  global.window.animeDesktop.invoke=async(command,args)=>{const plain=structuredClone(args);received.push({command,args:plain});return plain;};
  const original={spec:reactive,generation:7,mode:'live'};
  const cloned=await bridge.invoke('list_posts',original);
  assert.deepEqual(cloned,{spec:{site:'yandere',tags:['blue'],dateRange:{from:'2026-11-01',to:null}},generation:7,mode:'live'});
  assert.notEqual(cloned.spec,reactive);reactive.tags.push('later');assert.deepEqual(cloned.spec.tags,['blue']);
  await bridge.invoke('connect_account_read',{input:new Proxy({site:'yandere',username:'synthetic',password:'synthetic_not_a_secret'},{}),generation:9,remember:false});
  assert.equal(received.at(-1).args.input.password,'synthetic_not_a_secret');
  const before=received.length, cyclic={};cyclic.self=cyclic;
  for(const invalid of [{value:'中'.repeat(6000)},cyclic,{value:1n}])await assert.rejects(bridge.invoke('list_posts',invalid),{code:'invalid_input'});
  assert.equal(received.length,before);
  assert.equal(bridge.convertFileSrc('1-yandere-9~1'), 'preview://image/1-yandere-9~1');
  global.isTauri = true;
  global.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => ({ command, args, via: 'tauri' }), convertFileSrc: (value, scheme) => `${scheme}:${value}` } };
  assert.equal(bridge.isElectron(), false); assert.equal(bridge.isDesktop(), false);
  assert.equal(bridge.supportsDesktopAction('get_download_tasks'), false);
  await assert.rejects(bridge.invoke('save_rating', {rating:'safe'}),{code:'desktop_unavailable'});
  assert.equal(bridge.convertFileSrc('lease'), 'preview://image/lease');
});

test('真实worker未加载主列表也可按ID重开；旧取消不影响新图，后续主查询仍撤销旧资源', {skip:!binary}, async t=>{
  const worker=await start(t),call=async(command,args)=>(await worker.request(command,args)).result;
  const key={site:'yandere',postId:1270237};
  const first=await call('reopen_saved_post',{key,mode:'offline',generation:1});
  const resource=await call('acquire_preview',{token:first.post.previewToken});
  await call('release_preview',{resource});
  await call('cancel_saved_post',{generation:1});
  await assert.rejects(call('acquire_preview',{token:first.post.previewToken}),{code:'resource_denied'});
  const second=await call('reopen_saved_post',{key,mode:'offline',generation:2});
  await call('cancel_saved_post',{generation:1});
  assert.ok(await call('acquire_preview',{token:second.post.previewToken}));
  await call('list_posts',{spec,mode:'offline',generation:3});
  await assert.rejects(call('acquire_preview',{token:second.post.previewToken}),{code:'resource_denied'});
});
test('收藏导出只提交原生选择，取消保留原许可；并发、失效frame及错误后可重试', async()=>{
  const {FavoriteActions}=require('../desktop/favorites.cjs');
  const calls=[];let finish,active=true;
  const worker={request:async(command,args)=>{calls.push({command,args});return {result:command==='prepare_favorite_export_directory'?{revision:3,path:'/default'}:{external:args?.path!==null}};}};
  const actions=new FavoriteActions({worker,dialog:{showOpenDialog:()=>new Promise(resolve=>finish=resolve)},window:{},current:()=>true});
  await assert.rejects(actions.request('choose_favorite_export_directory',{path:'/renderer'}),{code:'invalid_input'});
  const pending=actions.request('choose_favorite_export_directory',undefined,()=>active);
  await delay(1);
  await assert.rejects(actions.request('choose_favorite_export_directory'),{code:'export_busy'});
  finish({canceled:true});await pending;
  assert.deepEqual(calls.at(-1),{command:'complete_favorite_export_directory',args:{revision:3,path:null}});
  const late=actions.request('choose_favorite_export_directory',undefined,()=>active);
  await delay(1);active=false;finish({canceled:false,filePaths:['/late']});
  await assert.rejects(late,{code:'cancelled'});
  assert.equal(calls.filter(c=>c.command==='complete_favorite_export_directory').length,1);
  active=true;const retry=actions.request('choose_favorite_export_directory');await delay(1);
  finish({canceled:false,filePaths:['/chosen']});assert.equal((await retry).external,true);
  assert.deepEqual(calls.at(-1).args,{revision:3,path:'/chosen'});
});
test('收藏文件分片保持Unicode与16KiB请求边界，失败不重放提交且始终释放传输',async()=>{
  const {FavoriteActions}=require('../desktop/favorites.cjs');
  const calls=[];let uploaded='',fail=false,frame=true;
  const worker={request:async(command,args)=>{
    calls.push(command);
    assert.ok(Buffer.byteLength(JSON.stringify({v:1,id:1,command,args}))<=16384);
    if(command==='begin_favorite_import'){uploaded='';return {result:1};}
    if(command==='append_favorite_import'){uploaded+=args.chunk;return {result:null};}
    if(command==='commit_favorite_import'&&fail)throw {code:'import_changed'};
    return {result:{digest:'review'}};
  }};
  const actions=new FavoriteActions({worker,current:()=>true});
  const json='x'.repeat(2047)+'🌸中文'+String.fromCharCode(1).repeat(5000);
  await actions.request('preview_favorite_import',{json});assert.equal(uploaded,json);
  assert.deepEqual(calls.slice(-2),['review_favorite_import','cancel_favorite_import']);
  fail=true;calls.length=0;
  await assert.rejects(actions.request('import_local_favorites',{json,expected:{digest:'a'.repeat(64),total:0,existing:0,added:0}}),{code:'import_changed'});
  assert.equal(calls.filter(c=>c==='commit_favorite_import').length,1);assert.equal(calls.at(-1),'cancel_favorite_import');
  await assert.rejects(actions.request('preview_favorite_import',{json:'x'.repeat(16*1024*1024+1)}),{code:'import_format'});
  await assert.rejects(actions.request('preview_favorite_import',{json,path:'/renderer'}),{code:'import_format'});
  frame=false;
  await assert.rejects(actions.request('preview_favorite_import',{json},()=>frame),{code:'cancelled'});
  assert.equal(actions.importing,false);
});
test('导入正在上传时拒绝并发，frame失效只取消临时内容、不执行确认',async()=>{
  const {FavoriteActions}=require('../desktop/favorites.cjs');
  const calls=[];let release,active=true;
  const actions=new FavoriteActions({current:()=>true,worker:{request:async(command)=>{
    calls.push(command);
    if(command==='begin_favorite_import')return {result:1};
    if(command==='append_favorite_import')await new Promise(resolve=>release=resolve);
    return {result:null};
  }}});
  const pending=actions.request('preview_favorite_import',{json:'sample'},()=>active);
  await delay(1);
  await assert.rejects(actions.request('preview_favorite_import',{json:'second'}),{code:'import_busy'});
  active=false;release();await assert.rejects(pending,{code:'cancelled'});
  assert.deepEqual(calls,['begin_favorite_import','append_favorite_import','cancel_favorite_import']);
});
async function host(flags = [], { recoveryProfile = null, settingsFailure = false, workerMismatch = false, lifecycleFailure = false, profileFailure = false, profileChanged = false, cookieEncryption = 'unknown', safeStorageOverride = null, webpageReader = null, systemTitlebar = false } = {}) {
  const routes = new Map(), handlers = new Map(), events = new Map(), calls = [];
  let instance, mainWindow, next = 0;
  class FakeWorker extends EventEmitter {
    constructor(_binary, _data, options) { super(); instance = this; calls.push({command:'workerOptions',options}); }
    async request(command, args) {
      calls.push({ command, args });
      if (command === 'get_settings' && settingsFailure) throw new Error('fixture_startup_failed');
      if (command === 'get_running_build') return {result:{version:'1.0.3',sha256:(workerMismatch?'b':'a').repeat(64),bytes:1000}};
      if (command === 'open_preview') return { result: { stream: ++next, mime: 'image/svg+xml', size: 3 } };
      if (command === 'read_preview') return { result: { done: true }, body: Buffer.from('svg') };
      return { result: null };
    }
    async stop() { calls.push({ command: 'stop' }); }
  }
  const local = { protocol: { handle: (scheme, fn) => routes.set(scheme, fn) },
    on: (event, fn) => handlers.set(event, fn),
    setPermissionRequestHandler: fn => handlers.set('permission', fn), setPermissionCheckHandler: fn => handlers.set('checkPermission', fn) };
  class Window extends EventEmitter {
    constructor(options) {
      super();
      mainWindow = this;
      handlers.set('options', options);
      this.webContents = { mainFrame: { url: 'app://ui/index.html' },
        setWindowOpenHandler: fn => handlers.set('popup', fn), on: (event, fn) => handlers.set(event, fn) };
    }
    isDestroyed() { return false; }
    getTitle() { return handlers.get('options').title; }
    setTitleBarOverlay(options) { handlers.set('overlay', options); }
    async loadURL(url) { assert.equal(url, 'app://ui/index.html'); }
  }
  const electron = { app: { commandLine: {hasSwitch:flag=>flags.includes(flag)}, enableSandbox:()=>calls.push({command:'enableSandbox'}), setName:name=>calls.push({command:'setName',name}), setDesktopName:name=>calls.push({command:'setDesktopName',name}), setPath() {}, requestSingleInstanceLock: () => true,
    whenReady: () => { calls.push({command:'whenReady'}); return Promise.resolve(); }, on: (event, fn) => events.set(event, fn), quit: () => calls.push({ command: 'quit' }) },
    protocol: { registerSchemesAsPrivileged() {} }, session: { fromPartition: () => local },
    ipcMain: { handle: (channel, fn) => handlers.set(channel, fn), removeHandler: channel => handlers.delete(channel) },
    BrowserWindow: Window, Menu: { setApplicationMenu() {} }, safeStorage: safeStorageOverride ?? {getSelectedStorageBackend:()=> 'kwallet6'},
    nativeTheme: Object.assign(new EventEmitter(), {shouldUseDarkColors:false}),
    net: { fetch: async url => { calls.push({ command: 'file', url }); return new Response('asset'); } } };
  const fakeProcess = new EventEmitter();
  Object.assign(fakeProcess,{env:recoveryProfile?{ANIMEWALLPAPER_ELECTRON_RECOVERY:JSON.stringify(recoveryProfile)}:{},
    execPath:process.execPath,platform:process.platform,connected:true,send:(value,done)=>{calls.push({command:'ready',value});done?.();}});
  if (systemTitlebar) fakeProcess.env.ANIMEWALLPAPER_SYSTEM_TITLEBAR = '1';
  vm.runInNewContext(readFileSync(resolve(__dirname, '../desktop/main.cjs'), 'utf8'), {
    require: name => name === 'electron' ? electron : name === './worker.cjs' ? { Worker: FakeWorker, trusted, COMMANDS: require('../desktop/worker.cjs').COMMANDS, verifyIdentity: require('../desktop/worker.cjs').verifyIdentity }
      : name === './titlebar.cjs' ? require('../desktop/titlebar.cjs')
      : name === './window-state.cjs' ? {prepareWindowState:()=>({options:{width:1358,height:764},attach(){}})}
      : name === './downloads.cjs' ? require('../desktop/downloads.cjs')
      : name === './favorites.cjs' ? require('../desktop/favorites.cjs')
      : name === './recovery.cjs' ? require('../desktop/recovery.cjs')
      : name === './session-policy.cjs' ? require('../desktop/session-policy.cjs')
      : name === './session-profiles.cjs' ? require('../desktop/session-profiles.cjs')
      : name === './account-recovery.cjs' ? require('../desktop/account-recovery.cjs')
      : name === './runtime-security.cjs' ? {inspectCookieEncryption:async(...args)=>{
        assert.equal(args.length,0);calls.push({command:'inspectCookieEncryption'});return cookieEncryption;
      }}
      : name === './profile.cjs' ? {prepareProfile:(trial,id)=>{
        calls.push({command:'prepareProfile',trial,id});
        if(profileFailure)throw new Error('unsafe_desktop_profile');
        let checks=0;
        return {path:id===null?join(trial,'profile'):join(trial,'recovery-ui',id),verify:()=>{
          calls.push({command:'verifyProfile'});
          if(profileChanged&&++checks===2)throw new Error('unsafe_desktop_profile');
        }};
      }}
      : name === './session-lifecycle.cjs' ? {SessionLifecycle:{open:async directory=>{
        calls.push({command:'sessionLifecycle',directory});
        if(lifecycleFailure)throw new Error('unsafe_session_state_directory');
        return {blocked:()=>false,expected:()=>undefined,revoke:async()=>{},cleaned:async()=>{}};
      }}}
      : name === './layout.cjs' ? {loadLayout:root=>({packaged:false,manifest:{version:'1.0.3'},workerSha:'a'.repeat(64),workerBytes:1000,worker:join(root,'.tools/target/release/desktop-worker'),ui:join(root,'.tools/electron-ui'),icon:join(root,'.tools/electron-ui/assets/brand-tile-fixture.png')})}
      : name === './webpages.cjs' ? {validClearRequest:require('../desktop/webpages.cjs').validClearRequest,WebpageRoles: class extends require('../desktop/webpages.cjs').WebpageRoles {
        read(request) { return webpageReader ? webpageReader(request) : super.read(request); }
      }}
      : name === 'node:fs' ? { readdirSync: () => ['index.js'], mkdirSync() {}, readFileSync:()=>assert.fail('普通宿主不得加载DOM提取脚本') } : require(name),
    __dirname: resolve(__dirname, '../desktop'), __filename: resolve(__dirname, '../desktop/main.cjs'),
    process: fakeProcess, URL, Response, Headers, ReadableStream, setTimeout, clearTimeout, console:{error(){}},
  });
  await new Promise(resolve => setImmediate(resolve));
  return { routes, handlers, calls, events, worker: instance, window: mainWindow, process:fakeProcess };
}
test('一体化标题栏只接受可信主frame的主题枚举，原生按钮与系统标题栏回退均保留', async () => {
  const state = await host();
  const invoke = state.handlers.get('desktop:invoke');
  const event = {sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
  assert.equal(state.handlers.get('options').titleBarStyle, 'hidden');
  assert.equal(state.handlers.get('options').titleBarOverlay.height, 48);
  assert.ok(Array.from(state.handlers.get('options').webPreferences.additionalArguments).includes('--animewallpaper-custom-titlebar'));
  assert.equal((await invoke(event,'set_window_theme',{theme:'dark'})).result.title, state.handlers.get('options').title);
  assert.equal(state.handlers.get('overlay').symbolColor, '#e1eaf5');
  assert.equal((await invoke({sender:{},senderFrame:{}},'set_window_theme',{theme:'light'})).error.code, 'access_denied');
  for (const args of [null,{},[],{theme:'other'},{theme:'dark',color:'red'},{theme:'light',action:'close'}])
    assert.equal((await invoke(event,'set_window_theme',args)).error.code,'invalid_input');
  assert.equal(state.calls.some(call=>call.command==='set_window_theme'),false);
  const fallback = await host([], {systemTitlebar:true});
  assert.equal(fallback.handlers.get('options').titleBarStyle, undefined);
  assert.equal(fallback.handlers.get('options').titleBarOverlay, undefined);
  assert.equal(Array.from(fallback.handlers.get('options').webPreferences.additionalArguments).includes('--animewallpaper-custom-titlebar'),false);
  const recovered = await host([], {recoveryProfile:{id:'recovered-1-2'}});
  const response = await recovered.handlers.get('desktop:invoke')({sender:recovered.window.webContents,senderFrame:recovered.window.webContents.mainFrame},'set_window_theme',{theme:'light'});
  assert.match(response.result.title,/恢复副本 recovered-1-2$/);
});
test('标题栏跟随系统色彩时更新，显式主题不被系统切换覆盖，关闭后移除监听', () => {
  const {overlayStyle,attachTitlebar}=require('../desktop/titlebar.cjs');
  const nativeTheme=Object.assign(new EventEmitter(),{shouldUseDarkColors:false});
  const window=Object.assign(new EventEmitter(),{isDestroyed:()=>false,getTitle:()=> 'title',setTitleBarOverlay:options=>{window.overlay=options;}});
  const setTheme=attachTitlebar(window,nativeTheme);
  setTheme({theme:'system'});assert.equal(window.overlay.symbolColor,'#203345');
  nativeTheme.shouldUseDarkColors=true;nativeTheme.emit('updated');assert.equal(window.overlay.symbolColor,'#e1eaf5');
  setTheme({theme:'light'});nativeTheme.emit('updated');assert.equal(window.overlay.symbolColor,'#203345');
  assert.equal(window.overlay.color,'#00000000');
  assert.equal(overlayStyle('dark',false).height,48);
  window.emit('closed');assert.equal(nativeTheme.listenerCount('updated'),0);
});
test('普通IPC的钱包恢复经账号代次协调，重复或附带身份的请求在worker前拒绝',async()=>{
  const state=await host();
  const invoke=state.handlers.get('desktop:invoke');
  const event={sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
  const args={site:'konachan',generation:3};
  assert.equal((await invoke(event,'restore_account_login',args)).result,null);
  assert.equal((await invoke(event,'restore_account_login',args)).error.code,'cancelled');
  assert.equal((await invoke(event,'restore_account_login',{...args,generation:4,remoteUserId:7})).error.code,'invalid_input');
  assert.equal(state.calls.filter(call=>call.command==='restore_account_login').length,1);
  assert.equal((await invoke(event,'restore_account_login',{site:'yandere',generation:3})).result,null);
});
test('宿主启动先载入独立profile撤权记录，状态目录不安全时不启业务或网页',async()=>{
  const normal=await host(),recovery=await host([],{recoveryProfile:{id:'recovered-1-2'}});
  assert.match(normal.calls.find(c=>c.command==='sessionLifecycle').directory,/profile\/webpage-session-state$/);
  assert.match(recovery.calls.find(c=>c.command==='sessionLifecycle').directory,/recovery-ui\/recovered-1-2\/webpage-session-state$/);
  assert.ok(normal.calls.findIndex(c=>c.command==='sessionLifecycle')<normal.calls.findIndex(c=>c.command==='workerOptions'));
  const failed=await host([],{lifecycleFailure:true});
  assert.equal(failed.worker,undefined);assert.equal(failed.window,undefined);
  assert.equal(failed.calls.some(c=>c.command==='quit'),true);
});
test('恢复宿主先核对业务启动才显示同一界面和确认就绪，独立标题／沙箱及断连失败恢复',async()=>{
  const profile={id:'recovered-1-2'};
  const state=await host([],{recoveryProfile:profile});
  assert.equal(state.calls.find(c=>c.command==='workerOptions').options.recoveryProfile.id,profile.id);
  assert.equal(state.handlers.get('options').title,`animewallpapers 1.0.3 · 恢复副本 ${profile.id}`);
  assert.equal(state.handlers.get('options').webPreferences.sandbox,true);
  assert.deepEqual(Array.from(state.handlers.get('options').webPreferences.additionalArguments),
    ['--animewallpaper-recovery-window', ...(process.platform === 'linux' ? ['--animewallpaper-custom-titlebar'] : [])]);
  const ready=state.calls.find(c=>c.command==='ready');assert.equal(ready.value.id,profile.id);
  const event={sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
  assert.equal((await state.handlers.get('desktop:invoke')(event,'launch_recovery_profile',{expected:profile})).error.code,'recovery_profile_platform');
  state.process.emit('disconnect');assert.equal(state.calls.some(c=>c.command==='quit'),false);
  const failed=await host([],{recoveryProfile:profile,settingsFailure:true});
  assert.equal(failed.window,undefined);assert.equal(failed.calls.some(c=>c.command==='ready'),false);
  assert.equal(failed.calls.some(c=>c.command==='quit'),true);
  const mismatch=await host([],{workerMismatch:true});
  assert.equal(mismatch.window,undefined);
  assert.equal(mismatch.calls.some(c=>c.command==='quit'),true);
});
test('原生下载目录只接受本地主frame，内部目录回执与渲染器路径均拒绝',async()=>{
  const state=await host(),invoke=state.handlers.get('desktop:invoke');
  const event={sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
  for(const command of ['prepare_download_directory','complete_download_directory','prepare_favorite_export_directory','complete_favorite_export_directory',
    'begin_favorite_import','append_favorite_import','review_favorite_import','commit_favorite_import','cancel_favorite_import',
    'restore_webpage_account'])
    assert.equal((await invoke(event,command,{force:true,path:'/renderer',revision:1})).error.code,'access_denied');
  assert.equal((await invoke(event,'choose_download_directory',{path:'/renderer'})).error.code,'invalid_input');
  assert.equal((await invoke({sender:{},senderFrame:event.senderFrame},'choose_download_directory')).error.code,'access_denied');
  assert.equal(state.calls.some(c=>c.command==='prepare_download_directory'||c.command==='complete_download_directory'),false);
});
test('网页窗口关闭与登录保存检查仅限本地主frame，拒绝路径及未知参数',async()=>{
  const state=await host(),invoke=state.handlers.get('desktop:invoke');
  const event={sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
  assert.equal(state.calls.find(c=>c.command==='workerOptions').options.sessionApi,true);
  for(const args of [null,{}, {site:'yandere',action:'open'}, {site:'konachan',action:'open',url:'https://evil.invalid'}])
    assert.equal((await invoke(event,'prepare_site_api',args)).error.code,'invalid_input');
  assert.equal((await invoke({sender:{},senderFrame:event.senderFrame},'prepare_site_api',{site:'konachan',action:'open'})).error.code,'access_denied');
  assert.equal((await invoke(event,'close_webpage_window',{site:'konachan'})).result,null);
  for(const args of [{site:'konachan',path:'/renderer'},{site:'other'},null])
    assert.equal((await invoke(event,'close_webpage_window',args)).error.code,'invalid_input');
  assert.equal((await invoke({sender:{},senderFrame:event.senderFrame},'close_webpage_window',{site:'konachan'})).error.code,'access_denied');
  assert.equal((await invoke(event,'get_webpage_session_security')).result.mode,'memory');
  assert.equal((await invoke(event,'get_webpage_session_security',{site:'konachan'})).error.code,'invalid_input');
  assert.deepEqual((await invoke(event,'get_webpage_account_recovery',{site:'yandere'})).result,
    {site:'yandere',remembered:false,canRemember:false,state:'not_saved'});
  for(const args of [undefined,null,{}, {site:'other'}, {site:'yandere',expectedUserId:7}])
    assert.equal((await invoke(event,'get_webpage_account_recovery',args)).error.code,'invalid_input');
  assert.equal((await invoke({sender:{},senderFrame:event.senderFrame},'get_webpage_account_recovery',{site:'yandere'})).error.code,'access_denied');
  for(const command of ['connect_webpage_account','recheck_webpage_account']) {
    for(const remember of [false,true])
      assert.equal((await invoke(event,command,{site:'yandere',generation:4,remember})).error.code,'access_denied');
  }
  assert.equal(state.calls.some(c=>c.command==='connect_webpage_account'||c.command==='recheck_webpage_account'),false);
  assert.equal(state.calls.some(c=>c.command==='get_webpage_account_recovery'),false);
  assert.equal(state.calls.some(c=>c.command==='close_webpage_window'||c.command==='get_webpage_session_security'),false);
});
test('主窗口与网页窗口同时触发退出时，只排空一次业务进程并持续阻止提前退出', async () => {
  const {events,calls}=await host(); let prevented=0;
  const event={preventDefault:()=>prevented++};
  events.get('before-quit')(event);events.get('before-quit')(event);
  assert.equal(prevented,2);assert.equal(calls.filter(c=>c.command==='stop').length,1);
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls.filter(c=>c.command==='quit').length,1);
  events.get('before-quit')(event);assert.equal(prevented,2);
});

test('普通宿主拒绝双站业务HTML、网页身份及控件写入，仅转交有代次的本站清理', async()=>{
  const forwarded=[];
  const state=await host([],{webpageReader:async request=>{forwarded.push(request);return {kind:'ready',html:''};}});
  const transport=state.calls.find(call=>call.command==='workerOptions').options.webpages;
  for(const site of ['yandere','konachan'])for(const request of [
    {url:'https://yande.re/post?page=1&limit=1'},
    {url:'https://yande.re/user/home'},
    {url:'https://yande.re/user/home',purpose:'identity'},
    {url:'https://yande.re/user/home',purpose:'restore',generation:1},
    {url:'https://yande.re/post/show/42',vote:{postId:42,baseVote:0,targetVote:3}},
    {url:'https://yande.re/tag?name=tat*&limit=8&order=count'},
    {url:'https://yande.re/user/logout'},
    {url:'https://yande.re/user/logout',generation:0},
  ]) {
    const reply=await transport.read({rid:1,site,...request,url:request.url.replace('https://yande.re',site==='yandere'?'https://yande.re':'https://konachan.com')});
    assert.equal(reply.kind,'protocol');assert.equal(reply.html,'');
  }
  assert.equal(typeof transport.api.read,'function');
  assert.equal(typeof transport.cancel,'function');
  assert.equal(typeof transport.close,'function');
  assert.equal(forwarded.length,0);
  assert.equal((await transport.read({rid:2,site:'yandere',url:'https://yande.re/user/logout',generation:1})).kind,'ready');
  assert.equal((await transport.read({rid:3,site:'konachan',url:'https://konachan.com/user/logout',generation:2})).kind,'ready');
  assert.deepEqual(forwarded.map(request=>request.site),['yandere','konachan']);
});
test('Electron 资源协议按需拉取、限制并发、传播取消且拒绝任意路径', async () => {
  const { routes, handlers, calls, worker } = await host();
  assert.ok(calls.some(c=>c.command==='enableSandbox'));
  assert.equal(calls.find(c=>c.command==='setName').name,'animewallpapers');
  if (process.platform === 'linux') {
    assert.equal(calls.find(c=>c.command==='setDesktopName').name,'animewallpapers.desktop');
    assert.ok(calls.findIndex(c=>c.command==='setDesktopName') < calls.findIndex(c=>c.command==='whenReady'));
  }
  assert.match(handlers.get('options').icon,/electron-ui\/assets\/brand-tile-fixture\.png$/);
  for (const flag of ['no-sandbox','remote-debugging-port','remote-debugging-pipe','inspect']) await assert.rejects(host([flag]), /unsafe_runtime_switches/);
  assert.equal(handlers.get('options').webPreferences.sandbox, true);
  assert.equal(handlers.get('options').webPreferences.contextIsolation, true);
  assert.equal(handlers.get('options').webPreferences.nodeIntegration, false);
  assert.equal(handlers.get('checkPermission')(), false);
  assert.equal(handlers.get('popup')().action, 'deny');
  let downloadPrevented = false;
  handlers.get('will-download')({ preventDefault: () => downloadPrevented = true });
  assert.equal(downloadPrevented, true);
  assert.equal((await routes.get('app')(new Request('app://ui/etc/passwd'))).status, 403);
  assert.equal((await routes.get('app')(new Request('app://remote/index.html'))).status, 403);
  const asset = await routes.get('app')(new Request('app://ui/index.html'));
  assert.match(asset.headers.get('Content-Security-Policy'), /frame-src 'none'/);
  assert.match(asset.headers.get('Content-Security-Policy'), /img-src 'self' preview:/);
  const denied = await handlers.get('desktop:invoke')({ sender: {}, senderFrame: {} }, 'get_settings');
  assert.equal(denied.error.code, 'access_denied');
  const open = () => routes.get('preview')(new Request('preview://image/1-yandere-9~1'));
  assert.equal((await routes.get('preview')(new Request('preview://image/etc/passwd'))).status, 403);
  const responses = [];
  for (let i = 0; i < 4; i++) responses.push(await open());
  assert.equal((await open()).status, 403);
  assert.equal(calls.filter(c => c.command === 'read_preview').length, 0);
  assert.equal(await responses.pop().text(), 'svg');
  assert.equal(calls.filter(c => c.command === 'read_preview').length, 1);
  for (const response of responses) await response.body.cancel();
  assert.equal(calls.filter(c => c.command === 'close_preview').length, 3);
  // 读取尚未完成时关闭页面：迟到的打开回执仍须释放。
  const original = worker.request.bind(worker);
  let complete;
  worker.request = (command, args) => command === 'open_preview' ? new Promise(resolve => complete = resolve) : original(command, args);
  const controller = new AbortController();
  const pending = routes.get('preview')(new Request('preview://image/1-yandere-9~1', { signal: controller.signal }));
  controller.abort(); complete({ result: { stream: 99 } });
  assert.equal((await pending).status, 499);
  assert.ok(calls.some(c => c.command === 'close_preview' && c.args.stream === 99));
});
test('预览在进入宿主前已取消时不打开Rust图片流', async () => {
  const {routes,calls}=await host();
  const controller=new AbortController();controller.abort();
  const response=await routes.get('preview')(new Request('preview://image/1-yandere-9~1',{signal:controller.signal}));
  await response.body?.cancel();
  assert.equal(response.status,499);
  assert.equal(calls.some(call=>call.command==='open_preview'),false);
});
test('预览取消后仍在打开或关闭的流占用额度，迟到清理完成后恢复', async t => {
  const {routes,worker}=await host();
  const opens=[],closes=[],controllers=[];
  t.after(async()=>{
    controllers.forEach(controller=>controller.abort());
    opens.forEach((resolve,i)=>resolve({result:{stream:i+1,mime:'image/jpeg',size:3}}));
    await new Promise(resolve=>setImmediate(resolve));
    closes.forEach(entry=>entry.resolve({result:null}));
  });
  worker.request=(command,args)=>{
    if(command==='open_preview')return new Promise(resolve=>opens.push(resolve));
    assert.equal(command,'close_preview');
    return new Promise((resolve,reject)=>closes.push({stream:args.stream,resolve,reject}));
  };
  const open=signal=>{
    if(!signal){const controller=new AbortController();controllers.push(controller);signal=controller.signal;}
    return routes.get('preview')(new Request('preview://image/1-yandere-9~1',{signal}));
  };
  const pending=[];
  for(let i=0;i<4;i++) {
    const controller=new AbortController();pending.push(open(controller.signal));controller.abort();
  }
  const overflow=open();
  assert.equal(opens.length,4);
  assert.equal((await overflow).status,403,'迟到打开尚未返回时不能继续占用Rust流');
  opens.forEach((resolve,i)=>resolve({result:{stream:i+1,mime:'image/jpeg',size:3}}));
  assert.deepEqual((await Promise.all(pending)).map(response=>response.status),[499,499,499,499]);
  assert.equal(closes.length,4);
  assert.equal((await open()).status,403,'关闭命令未完成时保留额度');
  closes[0].reject(new Error('already_closed'));
  await new Promise(resolve=>setImmediate(resolve));
  const next=open();assert.equal(opens.length,5);
  opens[4]({result:{stream:5,mime:'image/jpeg',size:3}});
  const response=await next,cancelling=response.body.cancel();
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(closes.length,5);
  assert.equal((await open()).status,403);
  for(const entry of closes.slice(1))entry.resolve({result:null});
  await cancelling;
  assert.deepEqual(closes.map(entry=>entry.stream),[1,2,3,4,5]);
});
test('预览打开失败归还额度，读取取消后的迟到错误不重复关闭流', async () => {
  const {routes,worker,calls}=await host();
  const original=worker.request.bind(worker);
  const open=()=>routes.get('preview')(new Request('preview://image/1-yandere-9~1'));
  let failedOpens=0;
  worker.request=async command=>{assert.equal(command,'open_preview');failedOpens++;throw new Error('open_failed');};
  for(let i=0;i<5;i++) {
    assert.equal((await open()).status,403);
    await new Promise(resolve=>setImmediate(resolve));
  }
  assert.equal(failedOpens,5);
  let failRead;
  worker.request=(command,args)=>command==='read_preview'
    ? new Promise((_resolve,reject)=>{failRead=reject;}) : original(command,args);
  const response=await open(),reader=response.body.getReader(),reading=reader.read();
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(typeof failRead,'function');
  await reader.cancel();assert.equal((await reading).done,true);
  failRead(new Error('late_read_failure'));
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls.filter(call=>call.command==='close_preview').length,1);
  worker.request=original;
  assert.equal(await (await open()).text(),'svg');
});
async function start(t, data, options) {
  const root = data ?? mkdtempSync(join(tmpdir(), 'anime-desktop-test-'));
  const worker = new Worker(resolve(binary), root, options);
  t.after(async () => { await worker.stop(); if (!data) rmSync(root, { recursive: true, force: true }); });
  return worker;
}
test('普通worker即使收到K受控环境开关也不能开放API写回',{skip:!binary},async t=>{
  const previous=process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL;
  const previousSteps=process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS;
  let worker;
  try {
    process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL='1';
    process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS='1-2';
    worker=await start(t,undefined,{webpages:{api:{read:()=>assert.fail('能力查询不得请求源站')},close(){}},sessionApi:true});
  } finally {
    if(previous===undefined)delete process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL;else process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL=previous;
    if(previousSteps===undefined)delete process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS;else process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS=previousSteps;
  }
  const caps=(await worker.request('get_capabilities')).result;
  assert.equal(caps.sites.find(site=>site.site==='konachan').accountWrite,false);
});
test('真实下载目录打开只传Rust选定路径，系统失败可重试，拒绝路径注入与非法任务', {skip: !binary || process.platform !== 'linux'}, async t => {
  const root = mkdtempSync(join(tmpdir(), 'desktop-open $(literal) '));
  t.after(() => rmSync(root, {recursive:true, force:true}));
  const launcher = join(root, 'xdg-open'), receipt = join(root, 'opened.json'), fail = join(root, 'fail');
  writeFileSync(launcher, `#!/usr/bin/python3
import json, pathlib, sys
root = pathlib.Path(__file__).parent
(root / 'opened.json').write_text(json.dumps(sys.argv[1:]))
sys.exit(1 if (root / 'fail').exists() else 0)
`, {mode:0o700});
  const path = process.env.PATH, marker = process.env.ANIMEWALLPAPER_DESKTOP_ENV_V1;
  let worker;
  try {
    process.env.PATH = root + ':' + path;
    process.env.ANIMEWALLPAPER_DESKTOP_ENV_V1 = '0';
    worker = await start(t, join(root, 'data'));
  } finally {
    if (path === undefined) delete process.env.PATH; else process.env.PATH = path;
    if (marker === undefined) delete process.env.ANIMEWALLPAPER_DESKTOP_ENV_V1; else process.env.ANIMEWALLPAPER_DESKTOP_ENV_V1 = marker;
  }
  const call = async (command, args) => (await worker.request(command, args)).result;
  assert.equal((await call('get_capabilities')).platform.systemOpen, true);
  // 不存在的默认目录不交给系统处理。
  await assert.rejects(call('open_download_directory'), {code:'download_open_denied'});
  assert.throws(() => readFileSync(receipt));
  const directory = await call('use_default_download_directory');
  mkdirSync(directory, {recursive:true});
  assert.equal(await call('open_download_directory'), null);
  assert.deepEqual(JSON.parse(readFileSync(receipt)), [directory]);
  writeFileSync(fail, '');
  await assert.rejects(call('open_download_directory'), {code:'download_open_failed'});
  rmSync(fail);
  assert.equal(await call('open_download_directory'), null);
  for (const taskId of [0, -1])
    await assert.rejects(call('open_download_file', {taskId}), {code:'invalid_input'});
  await assert.rejects(call('open_download_file', {taskId:1}));
  assert.deepEqual(JSON.parse(readFileSync(receipt)), [directory]);
  await call('create_database_snapshot');
  assert.equal(await call('open_database_snapshot_directory'),null);
  assert.deepEqual(JSON.parse(readFileSync(receipt)),[join(root,'data','database-snapshots')]);
  writeFileSync(fail,'');
  await assert.rejects(call('open_database_snapshot_directory'),{code:'download_open_failed'});
  rmSync(fail);
  assert.equal(await call('open_database_snapshot_directory'),null);
  assert.equal((await call('get_settings')).rating, 'all');
  await worker.stop();
});
const postFixture=site=>site==='yandere'
  ? JSON.parse(readFileSync(resolve(__dirname,'../backend/fixtures/yandere-variants.json'),'utf8'))[0]
  : JSON.parse(readFileSync(resolve(__dirname,'../backend/fixtures/konachan-api-synthetic.json'),'utf8')).posts[0];
test('yande.re匿名API入口不再拒绝API连接；非法请求不加载DOM或建立账号许可', {skip:!binary}, async t=>{
  const pages={read:()=>assert.fail('Y匿名请求不得读取业务DOM'),cancel(){},close(){}};
  const worker=await start(t,undefined,{webpages:pages});
  const call=async(command,args)=>(await worker.request(command,args)).result;
  const caps=await call('get_capabilities'),y=caps.sites.find(s=>s.site==='yandere');
  assert.equal(y.api,true);assert.equal(y.webpage,false);
  for(const connection of ['api','auto','webpage']) {
    await assert.rejects(call('list_posts',{spec,mode:'live',connection,generation:0}),{code:'invalid_input'});
    await assert.rejects(call('reopen_saved_post',{key:{site:'yandere',postId:0},mode:'live',connection,generation:1}),{code:'invalid_input'});
    await assert.rejects(call('suggest_tags',{query:{site:'yandere',prefix:'rating:safe',mode:'live',connection,generation:1}}),{code:'invalid_input'});
  }
  await assert.rejects(call('get_uploader_profile',{site:'yandere',name:'invalid rating:safe'}),{code:'invalid_input'});
  assert.equal((await call('get_account_read_status',{site:'yandere'})).identity,null);
  const offline=await start(t);
  await offline.request('list_posts',{spec,mode:'offline',generation:1});
  for(const [command,args] of [
    ['reopen_saved_post',{key:{site:'yandere',postId:1270288},mode:'live',connection:'api',generation:1}],
    ['suggest_tags',{query:{site:'yandere',prefix:'tat',mode:'live',connection:'api',generation:1}}],
    ['get_uploader_profile',{site:'yandere',name:'fixture'}],
  ]) await assert.rejects(offline.request(command,args),{code:'migration_pending'});
});
test('真实下载管道：目录许可、迟到选择、记住／忘记与重启；本地操作不请求网页', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-download-')),chosen=join(root,'chosen');mkdirSync(chosen);
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  const pages={read:()=>{throw new Error('unexpected_webpage');},cancel(){},close(){}};
  let worker=await start(t,root,{webpages:pages});
  const call=async(command,args)=>(await worker.request(command,args)).result;
  const prepare=force=>call('prepare_download_directory',{force});
  assert.deepEqual((await call('get_download_tasks',{before:null})).items,[]);
  assert.deepEqual(await call('get_download_activity'),[]);
  const first=await prepare(false),second=await prepare(true);
  await assert.rejects(call('save_post_preview',{token:'unused'}),{code:'download_directory_cancelled'});
  await assert.rejects(call('complete_download_directory',{revision:first.revision,path:chosen}),{code:'cancelled'});
  assert.equal(await call('complete_download_directory',{revision:second.revision,path:chosen}),chosen);
  assert.equal((await prepare(false)).revision,null);
  assert.deepEqual(await call('remember_download_directory',{remember:true}),{remembered:true,external:true,restoreError:null});
  await worker.stop();worker=await start(t,root,{webpages:pages});
  assert.equal(await call('get_download_directory'),chosen);
  assert.equal((await call('get_download_directory_preferences')).remembered,true);
  await call('remember_download_directory',{remember:false});
  await worker.stop();worker=await start(t,root,{webpages:pages});
  assert.equal(await call('get_download_directory'),join(root,'saved-previews'));
  const stale=await prepare(true);await call('use_default_download_directory');
  await assert.rejects(call('complete_download_directory',{revision:stale.revision,path:chosen}),{code:'cancelled'});
  await assert.rejects(call('complete_download_directory',{revision:stale.revision,path:'relative'}),{code:'invalid_input'});
  assert.deepEqual(await call('get_download_directory_preferences'),{remembered:false,external:false,restoreError:null});
  assert.deepEqual((await call('get_download_tasks',{before:'9223372036854775807'})).items,[]);
  assert.deepEqual((await call('review_download_history',{before:null})).items,[]);
  await assert.rejects(call('clear_download_history',{reviewId:'forged'}),{code:'download_history_stale'});
  await worker.stop();
});
test('真实下载管道：离线图片／任意token不建任务，核验与重试仅接受当前许可', {skip:!binary}, async t=>{
  const worker=await start(t),call=async(command,args)=>(await worker.request(command,args)).result;
  await call('use_default_download_directory');
  const page=await call('list_posts',{spec,mode:'offline',generation:1}),token=page.posts[0].previewToken;
  for(const command of ['save_post_preview','save_post_sample','save_post_jpeg','save_post_original']) {
    await assert.rejects(call(command,{token}),{code:'link_unavailable'});
    await assert.rejects(call(command,{token:'forged'}),{code:'resource_denied'});
  }
  await assert.rejects(call('retry_download',{taskId:1,token:'forged'}));
  assert.deepEqual((await call('get_download_tasks',{before:null})).items,[]);
  assert.equal((await call('get_download_recovery')).incomplete,false);
});
test('真实 Rust 管道：设置、列表、租约、二进制预览与释放', { skip: !binary }, async t => {
  const worker = await start(t);
  assert.equal((await worker.request('get_capabilities')).result.offlineOnly, true);
  assert.equal((await worker.request('get_settings')).result.rating, 'all');
  const page = (await worker.request('list_posts', { spec, generation: 1 })).result;
  assert.ok(page.posts.length > 0); assert.equal(page.mode, 'offline');
  const resource = (await worker.request('acquire_preview', { token: page.posts[0].previewToken, priority: 'visible' })).result;
  const opened = (await worker.request('open_preview', { resource })).result;
  const chunks = []; let done = false;
  while (!done) { const next = await worker.request('read_preview', { stream: opened.stream }); chunks.push(next.body); done = next.result.done; assert.ok(next.body.length <= 65536); }
  const body = Buffer.concat(chunks);
  assert.equal(body.length, opened.size); assert.match(opened.mime, /svg/); assert.match(body.toString(), /<svg/);
  // 在同一事件循环填满所有请求槽，确保释放等待容量后实际到达 Rust。
  const pending = Array.from({ length: 12 }, () => worker.request('get_capabilities'));
  for (let index = 0; index < 4; index++) {
    pending.push(worker.request('release_preview', { resource: `unused-${index}` }));
  }
  assert.equal(worker.pending.size, 16);
  const release = worker.request('release_preview', { resource });
  assert.equal(worker.previewReleases.size, 1);
  await Promise.all([...pending, release]);
  await assert.rejects(worker.request('open_preview', { resource }), { code: 'resource_denied' });
});
test('真实 Rust 管道：取消先到、迟到代次、重试和流容量回收', { skip: !binary }, async t => {
  const worker = await start(t);
  await worker.request('cancel_list_request', { generation: 1 });
  await assert.rejects(worker.request('list_posts', { spec, generation: 1 }), { code: 'cancelled' });
  const page = (await worker.request('list_posts', { spec, generation: 2 })).result;
  await worker.request('cancel_list_request', { generation: 1 });
  const resource = (await worker.request('acquire_preview', { token: page.posts[0].previewToken })).result;
  const streams = [];
  for (let i = 0; i < 4; i++) streams.push((await worker.request('open_preview', { resource })).result.stream);
  await assert.rejects(worker.request('open_preview', { resource }), { code: 'busy' });
  await worker.request('close_preview', { stream: streams.pop() });
  assert.ok((await worker.request('open_preview', { resource })).result.stream);
  await worker.request('list_posts', { spec, generation: 3 });
  await assert.rejects(worker.request('read_preview', { stream: streams[0] }), { code: 'cancelled' });
});
test('原主界面的启动参数、设置／书签／收藏／历史与返回重签发走真实业务进程', { skip: !binary }, async t => {
  const root = mkdtempSync(join(tmpdir(), 'anime-original-ui-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const worker = await start(t, root);
  const call = async (command, args) => (await worker.request(command, args)).result;
  const capabilities = await call('get_capabilities');
  const { validCapabilities } = await import('../src/lib/capabilities.ts');
  assert.equal(validCapabilities(capabilities), true);
  assert.equal(capabilities.sites.find(s => s.site === 'yandere').browsing, true);
  assert.equal(capabilities.sites.every(s => !s.api && !s.accountRead), true);
  await assert.rejects(call('list_posts', { spec, mode:'live', connection:'auto', generation:1, retainTokens:null }), {code:'migration_pending'});
  const page = await call('list_posts', { spec, mode:'offline', connection:'auto', generation:2, retainTokens:null });
  const post = page.posts[0], key = {site:post.site,postId:post.postId};
  assert.ok(post);
  await call('save_search', {spec, generation:3});
  assert.equal((await call('get_search_history', {query:{before:null,limit:20}})).items.length, 1);
  const bookmarks = await call('change_saved_search', {action:{kind:'create',name:'原界面书签',spec}});
  await call('change_saved_search', {action:{kind:'setHome',id:bookmarks[0].id}});
  assert.equal((await call('get_saved_searches'))[0].isHome, true);
  await call('save_display', {display:{showInfo:false,glass:false,theme:'dark',density:'compact'}});
  assert.equal((await call('get_settings')).display.theme, 'dark');
  const history = await call('checkpoint_navigation', {tokens:page.posts.map(p=>p.previewToken),keep:[]});
  assert.equal(await call('add_local_favorite', {token:post.previewToken}), true);
  await call('record_view', {token:post.previewToken});
  assert.equal((await call('get_view_history', {query:{site:'yandere',rating:'all',before:null,limit:20}})).items.length, 1);
  const query = {site:'yandere',rating:'all',before:null,limit:24};
  assert.equal((await call('get_local_favorites', {query})).items.length, 1);
  const session = await call('begin_favorite_previews', {query});
  const preview = await call('load_favorite_preview', {session,key,mode:'offline',connection:'auto'});
  const lease = await call('acquire_preview', {token:preview});
  assert.ok((await call('open_preview', {resource:lease})).size > 0);
  await call('release_preview', {resource:lease});
  await call('cancel_favorite_previews', {session});
  const reopened = await call('reopen_saved_post', {key,mode:'offline',connection:'auto',generation:1});
  assert.equal(reopened.post.postId, key.postId);
  await call('release_saved_post', {token:reopened.post.previewToken});
  assert.equal((await call('get_favorite_export_directory')).canChoose, true);
  assert.equal((await call('export_local_favorites')).count, 1);
  await call('list_posts', {spec,mode:'offline',generation:4});
  const cached = await call('restore_navigation', {id:history,generation:5,preserve:true});
  const restored = await call('restore_navigation', {id:history,generation:6});
  assert.notEqual(cached[0].previewToken,restored[0].previewToken);
  assert.equal(restored[0].postId, post.postId);
  assert.notEqual(restored[0].previewToken, post.previewToken);
  await assert.rejects(call('add_local_favorite', {token:post.previewToken}), {code:'resource_denied'});
  await worker.stop();
  const restarted = await start(t, root);
  const settings = (await restarted.request('get_settings')).result;
  assert.equal(settings.display.theme,'dark');
  assert.equal(settings.display.glass,false);
  assert.equal(settings.homeSearch.site,'yandere');
  assert.equal((await restarted.request('get_local_favorites',{query})).result.items.length,1);
  await restarted.stop();
});
test('真实 Rust 收藏传输：双站审阅与合并、变化拒绝、导出隔离、不覆盖与重启默认目录', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-favorites-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  const external=join(root,'external');mkdirSync(external);
  const worker=await start(t,join(root,'data'));
  const call=async(command,args)=>(await worker.request(command,args)).result;
  const {FavoriteActions}=require('../desktop/favorites.cjs');
  let loseReceipt=true,commits=0;
  const transport={request:async(command,args)=>{
    if(command==='commit_favorite_import')commits++;
    const response=await worker.request(command,args);
    if(command==='commit_favorite_import'&&loseReceipt){loseReceipt=false;throw {code:'desktop_unavailable'};}
    return response;
  }};
  const actions=new FavoriteActions({worker:transport,current:()=>true,window:{},dialog:{showOpenDialog:async()=>({canceled:false,filePaths:[external]})},fallback:call});
  const json=JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:
    ['yandere','konachan'].flatMap(site=>Array.from({length:150},(_,index)=>({site,postId:index+1,width:100,height:100,uploader:'tester',contentRating:'safe',aggregateScore:0,tags:['tag','中文']})))});
  assert.ok(Buffer.byteLength(json)>16384);
  const expected=await actions.request('preview_favorite_import',{json});
  assert.equal(expected.added,300);
  for(const site of ['yandere','konachan'])assert.equal((await call('get_local_favorites',{query:{site,rating:'all',before:null,limit:24}})).items.length,0);
  await assert.rejects(actions.request('import_local_favorites',{json,expected}),{code:'desktop_unavailable'});
  assert.equal(commits,1);
  await assert.rejects(actions.request('import_local_favorites',{json,expected}),{code:'import_changed'});
  const reviewed=await actions.request('preview_favorite_import',{json});assert.equal(reviewed.existing,300);assert.equal(reviewed.added,0);
  for(const site of ['yandere','konachan'])assert.equal((await call('get_local_favorites',{query:{site,rating:'all',before:null,limit:24}})).items.length,24);
  await assert.rejects(actions.request('preview_favorite_import',{json:'{"format":"invalid"}'}),{code:'import_format'});
  const oldDownload=await call('get_download_directory');
  assert.equal((await actions.request('choose_favorite_export_directory')).directory,external);
  assert.equal(await call('get_download_directory'),oldDownload);
  const first=await call('export_local_favorites'),second=await call('export_local_favorites');
  assert.notEqual(first.path,second.path);assert.equal(first.count,300);
  assert.deepEqual(JSON.parse(readFileSync(first.path,'utf8')),JSON.parse(readFileSync(second.path,'utf8')));
  const late=await call('prepare_favorite_export_directory');
  assert.equal((await call('use_default_favorite_export_directory')).external,false);
  await assert.rejects(call('complete_favorite_export_directory',{revision:late.revision,path:external}),{code:'cancelled'});
  assert.equal((await call('get_favorite_export_directory')).external,false);
  await actions.request('choose_favorite_export_directory');
  const cancelled=await call('prepare_favorite_export_directory');
  assert.equal((await call('complete_favorite_export_directory',{revision:cancelled.revision,path:null})).directory,external);
  renameSync(external,join(root,'moved'));mkdirSync(external);
  await assert.rejects(call('export_local_favorites'),{code:'export_directory_changed'});
  assert.equal((await actions.request('choose_favorite_export_directory')).directory,external);
  assert.equal((await call('export_local_favorites')).count,300);
  await worker.stop();
  const restarted=await start(t,join(root,'data'));
  assert.equal((await restarted.request('get_favorite_export_directory')).result.external,false);
  assert.equal((await restarted.request('export_local_favorites')).result.count,300);
  await restarted.stop();
});
test('真实 Rust 进程：单实例、EOF 退出及重启恢复设置', { skip: !binary }, async t => {
  const root = mkdtempSync(join(tmpdir(), 'anime-desktop-lock-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const first = await start(t, root);
  await first.request('get_settings');
  const duplicate = await start(t, root);
  await assert.rejects(duplicate.request('get_settings'));
  await first.stop();
  assert.equal(first.child.exitCode, 0);
  const reopened = await start(t, root);
  assert.equal((await reopened.request('get_settings')).result.rating, 'all');
  await reopened.stop();
});
test('真实 Rust 进程：畸形、超长、未知命令和重复请求 ID 均结束会话', { skip: !binary }, async t => {
  for (const wire of ['x'.repeat(16385) + '\n', '{bad}\n',
    ...[
      {command:'connect_webpage_account',args:{site:'yandere',generation:1,remember:true}},
      {command:'connect_webpage_account',args:{site:'yandere',generation:1,password:'synthetic'}},
      {command:'confirm_account_vote',args:{query:{site:'yandere',sessionGeneration:1,reviewId:2,confirmedPostId:1000,targetVote:3},generation:3}},
      {command:'review_recovery_selection',args:{profileId:null,discardPending:false,path:'/renderer'}},
      {command:'confirm_recovery_selection',args:{token:'synthetic',profileId:null}},
      {command:'get_recovery_selection',args:{root:'/renderer'}},
      {command:'get_preview_cache_status',args:{path:'/renderer'}},
      {command:'open_database_snapshot_directory',args:{path:'/renderer'}},
      {command:'get_database_snapshots',args:{root:'/renderer'}},
      {command:'create_database_snapshot',args:{path:'/renderer'}},
      {command:'verify_database_snapshot',args:{expected:{id:'../escape'}}},
      {command:'open_download_directory',args:{path:'/renderer'}},
      {command:'open_download_file',args:{taskId:1,path:'/renderer'}},
      {command:'open_download_file',args:{taskId:1.5}},
      {command:'open_download_file',args:{taskId:'9223372036854775808'}},
    ].map(request=>JSON.stringify({v:1,id:1,...request})+'\n'),
    JSON.stringify({ v: 1, id: 1, command: 'exec', args: { path: '/etc/passwd' } }) + '\n',
    JSON.stringify({ v: 2, id: 1, command: 'get_settings' }) + '\n',
    JSON.stringify({ v: 1, id: 1, command: 'get_settings', path: '/etc/passwd' }) + '\n',
    JSON.stringify({ v: 1, id: 1, command: 'get_settings', args: { path: '/etc/passwd' } }) + '\n',
    [1, 1].map(id => JSON.stringify({ v: 1, id, command: 'get_settings' }) + '\n').join('')]) {
    const worker = await start(t);
    const exited = once(worker, 'exit');
    worker.child.stdin.write(wire);
    await exited;
    assert.notEqual(worker.child.exitCode, 0);
  }
});
test('Rust 异常退出终结在途请求，不自动重启或重放', { skip: !binary }, async t => {
  const worker = await start(t);
  await worker.request('get_settings');
  const exited = once(worker, 'exit');
  worker.child.kill('SIGKILL');
  const pending = worker.request('get_settings');
  await assert.rejects(pending); await exited;
  await assert.rejects(worker.request('get_settings'));
});
test('父进程强杀后业务进程释放数据库锁', { skip: !binary, timeout: 10000 }, async t => {
  const root = mkdtempSync(join(tmpdir(), 'anime-desktop-parent-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const source = `import subprocess,os,time,struct,json\np=subprocess.Popen([${JSON.stringify(resolve(binary ?? '.'))}],stdin=subprocess.PIPE,stdout=subprocess.PIPE,env={**os.environ,'ANIMEWALLPAPER_DESKTOP_DATA':${JSON.stringify(root)}})\np.stdin.write(b'{"v":1,"id":1,"command":"get_settings"}\\n');p.stdin.flush()\nsize=struct.unpack('>I',p.stdout.read(4))[0];p.stdout.read(size)\nprint(p.pid,flush=True)\ntime.sleep(30)\n`;
  const parent = spawn('python3', ['-c', source], { stdio: ['ignore', 'pipe', 'inherit'] });
  t.after(() => parent.kill('SIGKILL'));
  await once(parent.stdout, 'data');
  const exited = once(parent, 'exit'); parent.kill('SIGKILL'); await exited;
  const next = await start(t, root);
  await next.request('get_settings'); await next.stop();
});

test('真实快照管道：双站数据、清单变更拒绝、隔离演练、副本与重启核验', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-snapshot-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  let worker=await start(t,root);
  const call=async(command,args)=>(await worker.request(command,args)).result;
  const {FavoriteActions}=require('../desktop/favorites.cjs');
  const actions=new FavoriteActions({worker,current:()=>true,fallback:call});
  const json=JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:
    ['yandere','konachan'].map(site=>({site,postId:1,width:100,height:100,uploader:'tester',contentRating:'safe',aggregateScore:0,tags:['tag']}))});
  const review=await actions.request('preview_favorite_import',{json});
  await actions.request('import_local_favorites',{json,expected:review});
  assert.equal((await call('get_database_snapshots')).items.length,0);
  assert.equal((await call('get_recovery_profiles')).items.length,0);
  const validators=await import('../src/lib/snapshots.ts');
  const snapshot=await call('create_database_snapshot');
  assert.equal(validators.validSnapshot(snapshot),true);
  validators.validateSnapshots(await call('get_database_snapshots'));
  const {path:ignored,summary:ignoredSummary,...expected}=snapshot;
  const verified=await call('verify_database_snapshot',{expected});
  assert.equal(verified.summary.localFavorites,2);
  await assert.rejects(call('verify_database_snapshot',{expected:{...expected,sha256:'0'.repeat(64)}}),{code:'snapshot_changed'});
  const report=await call('rehearse_database_snapshot',{expected});
  assert.equal(validators.validRehearsal(report,snapshot),true);
  assert.equal(report.summary.localFavorites,2);
  assert.equal(report.sessionsRevoked,true);assert.equal(report.workPaused,true);assert.equal(report.temporaryCopyRemoved,true);
  const backup=await call('create_snapshot_preview_backup',{expected});
  assert.equal(validators.validPreviewBackup(backup,snapshot),true);
  assert.equal(backup.includedCount,0);
  assert.equal((await call('verify_snapshot_preview_backup',{expected})).id,snapshot.id);
  assert.equal((await call('rehearse_snapshot_preview_backup',{expected})).restoredCount,0);
  await assert.rejects(call('create_snapshot_preview_backup',{expected}),{code:'snapshot_backup_exists'});
  const profile=await call('create_database_recovery_profile',{expected});
  const {path:profilePath,...manifest}=profile;
  assert.equal(validators.validRecoveryProfile(profile),true);
  validators.validateRecoveryProfiles(await call('get_recovery_profiles'));
  assert.equal(profile.includeImages,false);assert.equal(profile.summary.localFavorites,2);
  assert.equal(profile.sessionsRevoked,true);assert.equal(profile.workPaused,true);
  assert.equal((await call('verify_recovery_profile',{expected:manifest})).id,profile.id);
  await assert.rejects(call('verify_recovery_profile',{expected:{...manifest,databaseSha256:'0'.repeat(64)}}),{code:'recovery_profile_changed'});
  const withImages=await call('create_recovery_profile',{expected});
  assert.equal(withImages.sourceId,snapshot.id);
  await call('remove_local_favorite',{key:{site:'konachan',postId:1}});
  assert.equal((await call('verify_database_snapshot',{expected})).summary.localFavorites,2);
  await worker.stop();worker=await start(t,root);
  assert.equal((await call('get_database_snapshots')).items.length,1);
  assert.equal((await call('get_recovery_profiles')).items.length,2);
  assert.equal((await call('verify_database_snapshot',{expected})).summary.localFavorites,2);
  const query={site:'konachan',rating:'all',before:null,limit:24};
  assert.equal((await call('get_local_favorites',{query})).items.length,0);
  writeFileSync(snapshot.path,Buffer.from('corrupt'));
  await assert.rejects(call('verify_database_snapshot',{expected}));
  assert.equal((await call('get_recovery_profiles')).items.length,2);
  assert.equal((await call('get_local_favorites',{query:{...query,site:'yandere'}})).items.length,1);
});

test('真实启动选择：审阅取消／替换、确认未知只读核对、重启副本隔离与切回原库', {skip:!binary||process.platform!=='linux'}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-selection-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  let worker=await start(t,root);
  const call=async(command,args)=>(await worker.request(command,args)).result;
  const selection=await import('../src/lib/recovery-selection.ts');
  assert.equal((await call('get_capabilities')).platform.recoverySelection,true);
  const initial=await call('get_recovery_selection');
  assert.equal(selection.validSelectionStatus(initial),true);
  assert.equal(initial.currentProfileId,null);assert.equal(initial.nextProfileId,null);
  await call('save_rating',{rating:'safe'});
  const {path,summary,...expected}=await call('create_database_snapshot');
  const profile=await call('create_database_recovery_profile',{expected});
  await call('save_rating',{rating:'explicit'});
  const prepare=()=>call('review_recovery_selection',{profileId:profile.id,discardPending:false});
  const cancelled=await prepare();
  assert.equal(selection.validSelectionReview(cancelled,profile.id,false,initial),true);
  await call('cancel_recovery_selection',{token:cancelled.token});
  await assert.rejects(call('confirm_recovery_selection',{token:cancelled.token}),{code:'recovery_selection_stale'});
  const stale=await prepare(),review=await prepare();
  await assert.rejects(call('confirm_recovery_selection',{token:stale.token}),{code:'recovery_selection_stale'});
  let submissions=0;
  const result=await selection.confirmSelection(review,async token=>{
    submissions++;await call('confirm_recovery_selection',{token});throw {code:'desktop_unavailable'};
  },()=>call('get_recovery_selection'));
  assert.equal(submissions,1);assert.equal(result.status.nextProfileId,profile.id);
  assert.equal(result.status.currentProfileId,null);assert.equal((await call('get_settings')).rating,'explicit');
  await worker.stop();worker=await start(t,root);
  assert.equal((await call('get_recovery_selection')).currentProfileId,profile.id);
  assert.equal((await call('get_settings')).rating,'safe');
  assert.deepEqual(await call('get_preview_cache_status'),{persistent:true});
  const copyIndex=join(profile.path,'..','..','cache','io.github.ChasYuan.animewallpaper','previews-v1','index.sqlite3');
  assert.equal(readFileSync(copyIndex).subarray(0,15).toString(),'SQLite format 3');
  const originalCacheFile=join(root,'preview-cache','previews-v1','original-user-file.txt');
  writeFileSync(originalCacheFile,'preserve-original-cache');
  await call('clear_preview_cache');
  assert.equal(readFileSync(originalCacheFile,'utf8'),'preserve-original-cache');
  assert.equal((await call('get_account_read_status',{site:'yandere'})).identity,null);
  assert.equal((await call('get_account_read_status',{site:'konachan'})).identity,null);
  assert.equal((await call('get_download_directory')),join(profile.path,'saved-previews'));
  assert.equal((await call('get_database_snapshots')).items.length,1);
  assert.equal((await call('get_recovery_profiles')).items.length,1);
  await call('save_rating',{rating:'questionable'});
  const back=await call('review_recovery_selection',{profileId:null,discardPending:false});
  await call('confirm_recovery_selection',{token:back.token});
  assert.equal((await call('get_settings')).rating,'questionable');
  await worker.stop();worker=await start(t,root);
  assert.equal((await call('get_settings')).rating,'explicit');
  assert.equal((await call('get_recovery_selection')).currentProfileId,null);
  // 第二次进入同一副本允许已确认的业务修改，不恢复旧快照覆盖它。
  const again=await prepare();await call('confirm_recovery_selection',{token:again.token});
  await worker.stop();worker=await start(t,root);
  assert.equal((await call('get_settings')).rating,'questionable');
  await worker.stop();
  // 同ID／同内容的新目录不能代替已绑定的恢复副本；拒绝后保留原库。
  const bytes=readFileSync(join(profile.path,'wallpaper.sqlite3'));
  const preserved=profile.path+'-preserved';renameSync(profile.path,preserved);
  mkdirSync(join(profile.path,'saved-previews'),{recursive:true});
  writeFileSync(join(profile.path,'wallpaper.sqlite3'),bytes);
  worker=await start(t,root);
  assert.equal((await call('get_recovery_selection')).blocked,true);
  await assert.rejects(call('get_settings'),{code:'recovery_selection_changed'});
  await worker.stop();
  rmSync(profile.path,{recursive:true});renameSync(preserved,profile.path);
  worker=await start(t,root);
  assert.equal((await call('get_settings')).rating,'questionable');
});

test('真实选择损坏／遗留提交：不打开业务库，只读材料、显式审阅修复及重启', {skip:!binary||process.platform!=='linux'}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-selection-invalid-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  const webCalls=[];
  const webpages={read:async request=>{webCalls.push(request);return {kind:'challenge',html:''};},cancel(){},close(){}};
  let worker=await start(t,root,{webpages});
  const call=async(command,args)=>(await worker.request(command,args)).result;
  await call('save_rating',{rating:'safe'});
  const {path,summary,...expected}=await call('create_database_snapshot');
  const profile=await call('create_database_recovery_profile',{expected});
  await worker.stop();
  const original=readFileSync(join(root,'wallpaper.sqlite3'));
  writeFileSync(join(root,'recovery-selection.json'),'preserve-invalid-choice');
  writeFileSync(join(root,'recovery-selection.pending'),'preserve-pending-choice');
  worker=await start(t,root,{webpages});
  let state=await call('get_recovery_selection');
  assert.equal(state.blocked,true);assert.equal(state.nextKnown,false);assert.equal(state.pending,true);
  await assert.rejects(call('get_settings'),{code:'recovery_selection_file'});
  await assert.rejects(call('save_rating',{rating:'explicit'}),{code:'recovery_selection_file'});
  await assert.rejects(call('list_posts',{spec,mode:'offline',generation:1}),{code:'recovery_selection_file'});
  await assert.rejects(call('list_posts',{spec,mode:'live',generation:2}),{code:'recovery_selection_file'});
  await assert.rejects(call('connect_account_read',{input:{site:'yandere',username:'synthetic',password:'synthetic'},generation:3,remember:false}),{code:'recovery_selection_file'});
  assert.equal(webCalls.length,0);
  assert.deepEqual(readFileSync(join(root,'wallpaper.sqlite3')),original);
  assert.equal((await call('verify_database_snapshot',{expected})).id,expected.id);
  assert.equal((await call('get_recovery_profiles')).items[0].id,profile.id);
  const pending=await call('review_recovery_selection',{profileId:null,discardPending:true});
  await call('confirm_recovery_selection',{token:pending.token});
  assert.equal((await call('get_recovery_selection')).pending,false);
  assert.equal(readFileSync(join(root,'recovery-selection.json'),'utf8'),'preserve-invalid-choice');
  const repaired=await call('review_recovery_selection',{profileId:profile.id,discardPending:false});
  assert.equal(repaired.preservesInvalidSelection,true);
  await call('confirm_recovery_selection',{token:repaired.token});
  state=await call('get_recovery_selection');
  assert.equal(state.nextKnown,true);assert.equal(state.nextProfileId,profile.id);assert.equal(state.blocked,true);
  // 修复选择不会让当前进程偷偷打开原库，须正常退出后重启。
  await assert.rejects(call('get_settings'),{code:'recovery_selection_file'});
  assert.deepEqual(readFileSync(join(root,'wallpaper.sqlite3')),original);
  await worker.stop();worker=await start(t,root,{webpages});
  assert.equal((await call('get_settings')).rating,'safe');
  assert.equal((await call('get_recovery_selection')).blocked,false);
});

test('真实磁盘缓存启动：状态核对、配额持久化、重启及清理不触及业务文件', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-cache-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  let worker=await start(t,root);
  const call=async(command,args)=>(await worker.request(command,args)).result;
  assert.deepEqual(await call('get_preview_cache_status'),{persistent:true});
  const page=await call('list_posts',{spec,mode:'offline',generation:1});
  await call('add_local_favorite',{token:page.posts[0].previewToken});
  await call('record_view',{token:page.posts[0].previewToken});
  await call('save_cache_limit',{limitGib:7});
  await assert.rejects(call('save_cache_limit',{limitGib:0}),{code:'invalid_input'});
  const files=[join(root,'saved-previews','user-image.jpg'),join(root,'preview-cache','previews-v1','user-file.txt')];
  for(const file of files){mkdirSync(require('node:path').dirname(file),{recursive:true});writeFileSync(file,'preserve-user-data');}
  assert.equal(await call('clear_preview_cache'),null);
  for(const file of files)assert.equal(readFileSync(file,'utf8'),'preserve-user-data');
  assert.deepEqual(await call('get_preview_cache_status'),{persistent:true});
  await worker.stop();worker=await start(t,root);
  assert.deepEqual(await call('get_preview_cache_status'),{persistent:true});
  assert.equal((await call('get_settings')).cacheLimitGib,7);
  assert.equal((await call('get_local_favorites',{query:{site:'yandere',rating:'all',before:null,limit:24}})).items.length,1);
  assert.equal((await call('get_view_history',{query:{site:'yandere',rating:'all',before:null,limit:24}})).items.length,1);
  for(const file of files)assert.equal(readFileSync(file,'utf8'),'preserve-user-data');
  const cache=join(root,'preview-cache','previews-v1'),preserved=join(root,'preview-cache','preserved-cache');
  renameSync(cache,preserved);mkdirSync(cache);writeFileSync(join(cache,'foreign.txt'),'preserve-replacement');
  await assert.rejects(call('get_preview_cache_status'),{code:'preview_cache'});
  assert.equal((await call('get_settings')).cacheLimitGib,7);
  assert.equal(readFileSync(join(cache,'foreign.txt'),'utf8'),'preserve-replacement');
});

test('真实缓存失败可读业务：外来路径不覆盖、状态未知与清理失败明确回执', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-cache-failed-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  writeFileSync(join(root,'preview-cache'),'preserve-foreign-file');
  let worker=await start(t,root);
  const call=async(command,args)=>(await worker.request(command,args)).result;
  await assert.rejects(call('get_preview_cache_status'),{code:'preview_cache'});
  assert.equal((await call('get_settings')).rating,'all');
  await call('save_rating',{rating:'safe'});
  await assert.rejects(call('clear_preview_cache'),{code:'preview_cache'});
  assert.equal(readFileSync(join(root,'preview-cache'),'utf8'),'preserve-foreign-file');
  assert.equal((await call('list_posts',{spec:{...spec,rating:'safe'},mode:'offline',generation:10})).posts.length>0,true);
  await worker.stop();worker=await start(t,root);
  assert.equal((await call('get_settings')).rating,'safe');
  await assert.rejects(call('get_preview_cache_status'),{code:'preview_cache'});
});


test('真实损坏选择不创建缓存、业务库或下载恢复目录', {skip:!binary||process.platform!=='linux'}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-desktop-cache-blocked-'));
  t.after(()=>rmSync(root,{recursive:true,force:true}));
  writeFileSync(join(root,'recovery-selection.json'),'invalid-preserve');
  const worker=await start(t,root);
  const call=async(command,args)=>(await worker.request(command,args)).result;
  assert.equal((await call('get_recovery_selection')).blocked,true);
  await assert.rejects(call('get_settings'),{code:'recovery_selection_file'});
  await assert.rejects(call('get_preview_cache_status'),{code:'recovery_selection_file'});
  for(const path of ['preview-cache','wallpaper.sqlite3','saved-previews'])assert.equal(existsSync(join(root,path)),false);
  assert.equal(readFileSync(join(root,'recovery-selection.json'),'utf8'),'invalid-preserve');
});

test('profile在浏览器与worker之前准备和复核；不安全目录及异步期间目录替换阻止启动', async()=>{
  const normal=await host(), recovery=await host([],{recoveryProfile:{id:'recovered-1-2'}});
  assert.equal(normal.calls.find(c=>c.command==='prepareProfile').id,null);
  assert.equal(recovery.calls.find(c=>c.command==='prepareProfile').id,'recovered-1-2');
  assert.equal(normal.calls.filter(c=>c.command==='verifyProfile').length,2);
  assert.ok(normal.calls.findIndex(c=>c.command==='verifyProfile')<normal.calls.findIndex(c=>c.command==='sessionLifecycle'));
  assert.ok(normal.calls.findLastIndex(c=>c.command==='verifyProfile')<normal.calls.findIndex(c=>c.command==='workerOptions'));
  await assert.rejects(host([],{profileFailure:true}),/unsafe_desktop_profile/);
  const replaced=await host([],{profileChanged:true});
  assert.equal(replaced.worker,undefined);assert.equal(replaced.window,undefined);
  assert.equal(replaced.calls.some(c=>c.command==='quit'),true);
});

test('首屏不扫描运行时，按需诊断共享一次检查且不能解锁持久化', async()=>{
  const {sessionSecurity}=require('../desktop/session-policy.cjs');
  const {webpageSecurityReason}=await import('../src/lib/account-session.ts');
  const wallet={getSelectedStorageBackend:()=> 'kwallet6'};
  for(const [cookieEncryption,reason] of [['disabled','runtime_unprotected'],['unknown','runtime_unverified'],['enabled','profile_unverified']]) {
    const state=await host([],{cookieEncryption}),invoke=state.handlers.get('desktop:invoke');
    const event={sender:state.window.webContents,senderFrame:state.window.webContents.mainFrame};
    assert.equal(state.calls.some(c=>c.command==='inspectCookieEncryption'),false);
    const responses=await Promise.all(Array.from({length:3},()=>invoke(event,'get_webpage_session_security')));
    for(const {result:status} of responses) {
      assert.equal(status.reason,reason);assert.equal(status.mode,'memory');assert.ok(webpageSecurityReason(status));
    }
    assert.equal(state.calls.filter(c=>c.command==='inspectCookieEncryption').length,1);
    for(const args of [{executable:'/renderer'},{cookieEncryption:'enabled'},{profileVerified:true}])
      assert.equal((await invoke(event,'get_webpage_session_security',args)).error.code,'invalid_input');
    const status=(await invoke(event,'get_webpage_account_recovery',{site:'yandere'})).result;
    assert.equal(status.canRemember,false);
    assert.equal(sessionSecurity(wallet,cookieEncryption).reason,reason);
  }
  for(const value of [undefined,null,true,'future'])assert.equal(sessionSecurity(wallet,value).reason,'runtime_unverified');
  assert.equal(sessionSecurity({getSelectedStorageBackend(){throw new Error('must_not_call');}},'disabled').reason,'runtime_unprotected');

  // 真实 Electron 43 os_crypt_async 提供 v11 密文时解锁受控持久化，v10 弱后端保持内存降级。
  const v11State = await host([], {
    cookieEncryption: 'enabled',
    safeStorageOverride: {
      getSelectedStorageBackend: () => 'basic_text',
      isAsyncEncryptionAvailable: async () => true,
      encryptStringAsync: async () => Buffer.from('v11-verified'),
    },
  });
  const v11Invoke = v11State.handlers.get('desktop:invoke');
  const v11Event = { sender: v11State.window.webContents, senderFrame: v11State.window.webContents.mainFrame };
  assert.equal(v11State.calls.some(c => c.command === 'inspectCookieEncryption'), false);
  const v11Status = (await v11Invoke(v11Event, 'get_webpage_session_security')).result;
  assert.deepEqual(v11Status, { mode: 'persistent', reason: 'verified' });
  assert.equal(webpageSecurityReason(v11Status), 'webpageStorageVerified');

  const v10State = await host([], {
    cookieEncryption: 'enabled',
    safeStorageOverride: {
      getSelectedStorageBackend: () => 'kwallet6',
      isAsyncEncryptionAvailable: async () => true,
      encryptStringAsync: async () => Buffer.from('v10-peanuts'),
    },
  });
  const v10Invoke = v10State.handlers.get('desktop:invoke');
  const v10Event = { sender: v10State.window.webContents, senderFrame: v10State.window.webContents.mainFrame };
  assert.deepEqual((await v10Invoke(v10Event, 'get_webpage_session_security')).result, { mode: 'memory', reason: 'weak_backend' });
});

test('真实Rust管道标签批量删除与完整排序保持原子性，删除主页同步清理引用', {skip:!binary},async t=>{
  const worker=await start(t),call=async(action)=>(await worker.request('change_saved_search',{action})).result;
  const first=(await call({kind:'create',name:'批量甲',spec}))[0];
  const rows=await call({kind:'create',name:'批量乙',spec});
  await call({kind:'setHome',id:first.id});
  await assert.rejects(call({kind:'deleteMany',ids:[first.id,999999]}));
  assert.equal((await worker.request('get_saved_searches')).result.length,2);
  const reordered=await call({kind:'reorder',ids:rows.map(item=>item.id).reverse()});
  assert.deepEqual(reordered.map(item=>item.id),rows.map(item=>item.id).reverse());
  assert.deepEqual(await call({kind:'deleteMany',ids:rows.map(item=>item.id)}),[]);
  assert.equal((await worker.request('get_settings')).result.homeSearch,null);
});


test('真实Rust管道保存双站纯评分与组合查询，重启后保留条件和主页', {skip:!binary}, async t=>{
  const root=mkdtempSync(join(tmpdir(),'anime-search-bookmark-'));
  let worker=new Worker(resolve(binary),root);
  t.after(async()=>{await worker.stop();rmSync(root,{recursive:true,force:true});});
  for(const site of ['yandere','konachan']) {
    const query={...spec,site,aggregateScore:{min:31,max:null},tags:[],excludedTags:[],sort:'latest',direction:'desc',discovery:{kind:'latest'}};
    await worker.request('change_saved_search',{action:{kind:'create',name:site+' · score:>30',spec:query}});
    await worker.request('change_saved_search',{action:{kind:'create',name:site+' · 组合',spec:{...query,tags:['sky'],excludedTags:['monochrome'],width:{min:1920,max:null},sort:'score'}}});
  }
  const before=(await worker.request('get_saved_searches')).result;
  assert.equal(before.length,4);
  await worker.request('change_saved_search',{action:{kind:'setHome',id:before[2].id}});
  await worker.stop();worker=new Worker(resolve(binary),root);
  const after=(await worker.request('get_saved_searches')).result;
  for(let i=0;i<after.length;i++) {
    assert.deepEqual(after[i].spec,before[i].spec);
    assert.deepEqual(after[i].spec.aggregateScore,{min:31,max:null});
    assert.equal(after[i].spec.site,i<2?'yandere':'konachan');
    assert.deepEqual(after[i].spec.tags,i%2?['sky']:[]);
  }
  assert.equal(after[2].isHome,true);
  assert.deepEqual((await worker.request('get_settings')).result.homeSearch,after[2].spec);
});

const previousBinary = process.env.DESKTOP_PREVIOUS_WORKER_BINARY;
if (previousBinary) {
  test('正式旧版数据升级', async t => {
    assert.ok(binary, '请同时提供当前 worker');
    const { DatabaseSync } = require('node:sqlite');
    const root = mkdtempSync(join(tmpdir(), 'anime-worker-upgrade-'));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const upgradeSpec = { ...spec, rating: 'safe' };
    const query = { site: spec.site, rating: 'all', before: null, limit: 20 };

    async function run(workerBinary, inspect) {
      const worker = new Worker(resolve(workerBinary), root);
      try { return await inspect(async (command, args) => (await worker.request(command, args)).result); }
      finally { await worker.stop(); }
    }
    function schema() {
      const db = new DatabaseSync(join(root, 'wallpaper.sqlite3'), { readOnly: true });
      try { return db.prepare('PRAGMA user_version').get().user_version; }
      finally { db.close(); }
    }
    async function state(call) {
      return {
        settings: await call('get_settings'),
        downloadPreference: await call('get_download_preference'),
        bookmarks: await call('get_saved_searches'),
        favorites: await call('get_local_favorites', { query }),
        viewed: await call('get_view_history', { query }),
        history: await call('get_search_history', { query: { before: null, limit: 20 } }),
        cache: await call('get_preview_cache_status'),
      };
    }

    const before = await run(previousBinary, async call => {
      const build = await call('get_running_build');
      const { display } = await call('get_settings');
      await call('save_display', { display: { ...display, theme: 'dark', density: 'compact', showInfo: false } });
      await call('save_rating', { rating: 'safe' });
      await call('save_cache_limit', { limitGib: 7 });
      await call('save_download_preference', { variant: 'original' });
      await call('save_search', { spec: upgradeSpec, generation: 1 });
      const [bookmark] = await call('change_saved_search', {
        action: { kind: 'create', name: '升级测试', spec: { ...upgradeSpec, tags: ['sky'] } },
      });
      await call('change_saved_search', { action: { kind: 'setHome', id: bookmark.id } });
      const page = await call('list_posts', { spec: upgradeSpec, mode: 'offline', generation: 2, connection: 'auto' });
      const token = page.posts[0].previewToken;
      await call('add_local_favorite', { token });
      await call('record_view', { token });
      const { path, summary, ...snapshot } = await call('create_database_snapshot');
      return { build, snapshot, state: await state(call) };
    });

    const oldSchema = schema();
    await run(binary, async call => {
      const build = await call('get_running_build');
      assert.notEqual(build.sha256, before.build.sha256);
      if (oldSchema < 22) before.state.settings.display.glass = true;
      assert.deepEqual(await state(call), before.state);
      assert.equal((await call('verify_database_snapshot', { expected: before.snapshot })).summary.localFavorites, 1);
      await call('save_cache_limit', { limitGib: 9 });
      t.diagnostic(`${before.build.version} → ${build.version}`);
    });
    before.state.settings.cacheLimitGib = 9;
    const newSchema = schema();
    assert.ok(newSchema >= oldSchema && newSchema >= 22);
    await run(binary, async call => assert.deepEqual(await state(call), before.state));
    if (newSchema === oldSchema) {
      await run(previousBinary, async call => assert.deepEqual(await state(call), before.state));
    }
    t.diagnostic(`SQLite schema ${oldSchema} → ${newSchema}`);
  });
}
