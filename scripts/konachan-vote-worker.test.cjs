// 必须显式提供实际account-write worker；隔离世界fetch为本地合成响应，不访问源站。
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {mkdtempSync,rmSync}=require('node:fs');
const {join}=require('node:path');
const {tmpdir}=require('node:os');
const vm=require('node:vm');
const {Worker}=require('../desktop/worker.cjs');
const {SessionApi}=require('../desktop/session-api.cjs');
const {FrameApi}=require('../desktop/frame-api.cjs');
const {runKonachanVoteTrial}=require('./konachan-vote-trial.cjs');

for(const steps of ['3','1-2'])test(`实际受控worker经SessionApi／隔离世界完成${steps}往返，禁止越界图与评分`,async()=>{
  assert.ok(process.env.KONACHAN_VOTE_WORKER_BINARY,'必须提供实际account-write worker');
  const root=mkdtempSync(join(tmpdir(),'anime-k-vote-worker-'));
  let score=0;
  const writes=[];
  const post={id:410399,width:800,height:600,author:'fixture',score:9,rating:'s',tags:'landscape',
    preview_url:'https://konachan.com/data/preview/01/23/0123456789abcdef0123456789abcdef.jpg'};
  const isolated={},context=vm.createContext({URL,TextEncoder,TextDecoder,AbortController,setTimeout,clearTimeout,
    location:{origin:'https://konachan.com'},fetch:async(raw,options)=>{
      const url=new URL(raw);let body;
      assert.equal(url.origin,'https://konachan.com');
      if(url.pathname==='/user/check.json'){
        assert.equal(options.method,'POST');
        body={success:true,response:'success',exists:true,id:7,name:'fixture',pass_hash:'a'.repeat(40)};
      }else if(url.pathname==='/user.json')body=[{id:7,name:'fixture'}];
      else if(url.pathname==='/post/vote.json'){
        assert.equal(options.method,'POST');
        const form=new URLSearchParams(options.body);
        assert.equal(form.get('id'),'410399');assert.equal(form.get('login'),'fixture');
        const target=Number(form.get('score'));
        assert.deepEqual([score,target],steps==='3'?(score===0?[0,3]:[3,0]):[[0,1],[1,2],[2,0]][writes.length]);
        writes.push(target);score=target;body={success:true};
      }else{
        assert.equal(url.pathname,'/post.json');assert.equal(options.method,'GET');
        const tags=url.searchParams.get('tags')??'';
        const match=/vote:([123]):fixture/.exec(tags);
        const found=tags.includes('-vote:fixture')?score===0:match?score===Number(match[1]):true;
        body={posts:found?[post]:[],tags:{landscape:'general'}};
      }
      return new Response(JSON.stringify(body),{headers:{'content-type':'application/json'}});
    }});
  const window={isDestroyed:()=>false,webContents:{session:isolated,
    getURL:()=> 'https://konachan.com/post.json?page=1&limit=1',isLoadingMainFrame:()=>false,
    executeJavaScriptInIsolatedWorld:async(_world,scripts)=>vm.runInContext(scripts[0].code,context)}};
  const api=new SessionApi({sessionForSite:()=>isolated,allowVotes:true,
    transport:new FrameApi({windowForSite:()=>window,allowVotes:true})});
  const changes={ANIMEWALLPAPER_K_API_WRITE_TRIAL:'1',ANIMEWALLPAPER_K_API_VOTE_STEPS:steps,ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID:'410399'};
  const previous=Object.fromEntries(Object.keys(changes).map(key=>[key,process.env[key]]));
  let worker;
  try{
    Object.assign(process.env,changes);
    worker=new Worker(process.env.KONACHAN_VOTE_WORKER_BINARY,root,{webpages:{api,
      read:()=>assert.fail('禁止DOM'),cancel:request=>api.cancel(request),close:()=>api.close()},sessionApi:true});
  }finally{
    for(const [key,value] of Object.entries(previous))if(value===undefined)delete process.env[key];else process.env[key]=value;
  }
  const call=async(command,args)=>(await worker.request(command,args)).result;
  try{
    const login=await call('connect_account_read',{input:{site:'konachan',username:'fixture',password:'synthetic'},generation:1,remember:false});
    assert.equal(login.identity.remoteUserId,7);
    const result=await runKonachanVoteTrial(call,{approved:true,postId:410399,sessionGeneration:1,steps});
    assert.equal(result.kind,'ready');assert.equal(result.restoreRequired,false);assert.equal(score,0);
    assert.deepEqual(writes,steps==='3'?[3,0]:[1,2,0]);
    for(const [postId,targetVote,generation] of [[410400,steps==='3'?3:1,20],[410399,steps==='3'?1:3,21]]){
      await assert.rejects(call('review_account_vote',{query:{site:'konachan',sessionGeneration:1,postId,targetVote},generation}),{code:'vote_scope_denied'});
    }
    const history=await call('get_account_sync_history',{query:{site:'konachan',sessionGeneration:1,confirmedOnly:false,postId:410399}});
    assert.equal(history.page.items.length,writes.length);
    assert.ok(history.page.items.every(item=>item.state==='confirmed'));
  }finally{await worker.stop();rmSync(root,{recursive:true,force:true});}
});
