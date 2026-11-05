// 默认生产worker的普通命令，经固定隔离API传输；所有源站响应均为本地合成。
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {mkdtempSync,rmSync}=require('node:fs');
const {join}=require('node:path');
const {tmpdir}=require('node:os');
const vm=require('node:vm');
const {Worker}=require('../desktop/worker.cjs');
const {SessionApi}=require('../desktop/session-api.cjs');
const {FrameApi}=require('../desktop/frame-api.cjs');

for(const enabled of [false,true])test(`普通K评分入口：显式写回${enabled?'开启':'关闭'}、审阅不写入、未知只读恢复`,async()=>{
  assert.ok(process.env.DESKTOP_WORKER_BINARY,'必须提供默认配置实际worker');
  const root=mkdtempSync(join(tmpdir(),'anime-k-product-vote-'));
  let score=0,loseReceipt=false,metadataReads=0;
  const writes=[],isolated={};
  const post={id:410399,width:800,height:600,author:'fixture',score:9,rating:'s',tags:'landscape',
    preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg'};
  const context=vm.createContext({URL,TextEncoder,TextDecoder,AbortController,setTimeout,clearTimeout,
    location:{origin:'https://konachan.com'},fetch:async(raw,options)=>{
      const url=new URL(raw);let body;
      assert.equal(url.origin,'https://konachan.com');
      if(url.pathname==='/user/check.json')body={success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:'a'.repeat(40)};
      else if(url.pathname==='/user.json')body=[{id:7,name:'fixture'}];
      else if(url.pathname==='/post/vote.json'){
        assert.equal(enabled,true);assert.equal(options.method,'POST');
        const form=new URLSearchParams(options.body);
        assert.equal(form.get('id'),'410399');assert.equal(form.get('login'),'fixture');
        score=Number(form.get('score'));writes.push(score);
        if(loseReceipt){loseReceipt=false;throw new Error('synthetic lost response');}
        body={success:true};
      }else{
        metadataReads++;
        assert.equal(url.pathname,'/post.json');assert.equal(options.method,'GET');
        const tags=url.searchParams.get('tags')??'',match=/vote:([123]):fixture/.exec(tags);
        const found=tags.includes('-vote:fixture')?score===0:match?score===Number(match[1]):true;
        body={posts:found?[post]:[],tags:{landscape:'general'}};
      }
      return new Response(JSON.stringify(body),{headers:{'content-type':'application/json'}});
    }});
  const window={isDestroyed:()=>false,webContents:{session:isolated,
    getURL:()=> 'https://konachan.com/post.json?page=1&limit=1',isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:async(_world,scripts)=>vm.runInContext(scripts[0].code,context)}};
  const api=new SessionApi({sessionForSite:()=>isolated,allowVotes:enabled,
    transport:new FrameApi({windowForSite:()=>window,allowVotes:enabled})});
  // 旧受控开关不能解锁默认构建；普通写回使用独立显式入口。
  const changes={ANIMEWALLPAPER_K_API_WRITE:enabled?'1':'0',ANIMEWALLPAPER_K_API_WRITE_TRIAL:'1'};
  const previous=Object.fromEntries(Object.keys(changes).map(key=>[key,process.env[key]]));
  let worker;
  try{
    Object.assign(process.env,changes);
    worker=new Worker(process.env.DESKTOP_WORKER_BINARY,root,{webpages:{api,
      read:request=>{
        assert.equal(request.url,'https://konachan.com/user/logout','禁止业务HTML');
        return Promise.reject(new Error('synthetic session cleanup failure'));
      },cancel:request=>api.cancel(request),close:()=>api.close()},sessionApi:true});
  }finally{
    for(const [key,value] of Object.entries(previous))if(value===undefined)delete process.env[key];else process.env[key]=value;
  }
  const call=async(command,args)=>{
    try{return (await worker.request(command,args)).result;}
    catch(error){throw Object.assign(new Error(`${command}: ${error.code}`),{code:error.code});}
  };
  const query={site:'konachan',sessionGeneration:1,postId:410399};
  let generation=2;
  const review=targetVote=>call('review_account_vote',{query:{...query,targetVote},generation:generation++});
  const confirm=review=>call('confirm_account_vote',{query:{site:'konachan',sessionGeneration:1,reviewId:review.reviewId,confirmedPostId:410399},generation:generation++});
  try{
    await call('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic'},generation:1,remember:false});
    const caps=await call('get_capabilities');
    assert.equal(caps.sites.find(s=>s.site==='konachan').accountWrite,enabled);
    const availability=()=>call('get_account_vote_availability',{query});
    assert.equal((await availability()).availability,enabled?'ready':'contractPending');
    if(!enabled){await assert.rejects(review(3),{code:'vote_unverified'});assert.deepEqual(writes,[]);return;}
    assert.deepEqual((await call('get_account_vote_scope',{postId:410399})).targets,[0,1,2,3]);
    const observation=await call('probe_account_post',{query,generation:generation++});
    assert.equal(observation.observation.score,0);
    for(const target of [1,2,3,0]){
      const before=writes.length,readBefore=metadataReads,prepared=await review(target);
      assert.equal(metadataReads,readBefore,'详情已读，点击评分的审阅不再读取源站');
      assert.equal(writes.length,before,'审阅只读');
      assert.equal(prepared.baseVote,score);
      assert.equal((await confirm(prepared)).outcome,'confirmed');
      assert.equal(metadataReads-readBefore,6,'仅保留写后六条互斥与稳定性评分查询，无写前重复读取');
      assert.equal(score,target);
    }
    const prepared=await review(3);loseReceipt=true;
    await assert.rejects(confirm(prepared));
    assert.equal((await availability()).availability,'readbackRequired');
    const before=writes.length;
    await assert.rejects(review(0));
    const history=await call('get_account_sync_history',{query:{site:'konachan',sessionGeneration:1,confirmedOnly:false,unresolvedOnly:true}});
    assert.equal(history.page.items.length,1);
    const item=history.page.items[0];assert.equal(item.state,'unknown');
    const inspected=await call('inspect_account_sync',{query:{site:'konachan',sessionGeneration:1,operationId:item.operationId},generation:generation++});
    assert.equal(inspected.outcome,'confirmed');assert.equal(writes.length,before,'核验不得重发');
    assert.equal((await availability()).availability,'ready');
    const stale=await review(0);
    // 模拟宿主清理失败：撤权仍须先完成，不能让旧审阅复活。
    await assert.rejects(call('disconnect_account_read',{site:'konachan',generation:generation++}),{code:'contract'});
    await assert.rejects(confirm(stale));assert.equal(writes.length,before,'退出撤销旧审阅');
    assert.deepEqual(writes,[1,2,3,0,3]);
  }finally{await worker.stop();rmSync(root,{recursive:true,force:true});}
});
