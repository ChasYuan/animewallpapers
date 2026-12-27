const {ORIGINS} = require('./browser-role.cjs');
const {validApiRequest, validApiVoteRequest, bodyLimit, KINDS} = require('./session-api.cjs');
const WORLD = 1002; // 与旧DOM兼容脚本1001及官网主世界隔离；无preload／IPC。

// 此函数只能使用浏览器原生API；不访问DOM、Cookie或本地桥接。
async function apiWorld({request, operation, expiresAt, accountCredential, establishSession=false, xhr=false, allowVotes=false}) {
  const fail = kind => ({kind,body:''});
  const origins = {konachan:'https://konachan.com',yandere:'https://yande.re'};
  const encoder = new TextEncoder();
  const literalTagName = name => name.length > 0 && encoder.encode(name).length <= 128
    && !/^[-~]/.test(name) && !/[\s*~"\\\p{Cc}]/u.test(name)
    && !/^(ratio|unlocked|deleted|ext|user|sub|vote|fav|md5|rating|width|height|mpixels|score|source|id|date|pool|parent|order|change|holds|pending|shown|limit):/i.test(name);
  if (!request || !Object.hasOwn(origins,request.site) || location.origin !== origins[request.site]
    || !Number.isSafeInteger(request.rid) || request.rid < 1 || !Number.isSafeInteger(expiresAt)
    || !['read','cancel'].includes(operation)) return fail('protocol');
  const url = new URL(request.url), keys = [...url.searchParams.keys()];
  if (url.origin !== origins[request.site] || url.username || url.password || url.hash
    || url.href !== request.url || encoder.encode(request.url).length > 4096
    || new Set(keys).size !== keys.length) return fail('protocol');
  const post = url.pathname === '/post.json' && keys.length >= 2
    && keys.every(key=>['page','limit','tags','api_version','include_tags','include_votes'].includes(key))
    && (!url.searchParams.has('api_version') && !url.searchParams.has('include_tags')
      || request.site === 'konachan' && url.searchParams.get('api_version') === '2' && url.searchParams.get('include_tags') === '1')
    && (!url.searchParams.has('include_votes') || request.site==='konachan' && url.searchParams.get('include_votes')==='1' && url.searchParams.get('api_version')==='2' && url.searchParams.get('include_tags')==='1')
    && /^[1-9][0-9]{0,3}$/.test(url.searchParams.get('page') ?? '')
    && /^[1-9][0-9]?$/.test(url.searchParams.get('limit') ?? '') && Number(url.searchParams.get('limit')) <= 48
    && encoder.encode(url.searchParams.get('tags') ?? '').length <= 2048 && !/\p{Cc}/u.test(url.searchParams.get('tags') ?? '');
  const name = url.searchParams.get('name') ?? '', prefix = name.slice(0,-1);
  const tag = url.pathname === '/tag.json' && keys.length === 3 && keys.every(key=>['name','limit','order'].includes(key))
    && url.searchParams.get('order') === 'count'
    && (url.searchParams.get('limit') === '8' && name.endsWith('*') && [...prefix].length >= 2
      && literalTagName(prefix)
      || request.site === 'konachan' && ['1','100'].includes(url.searchParams.get('limit'))
      && literalTagName(name));
  const user = request.site === 'konachan' && url.pathname === '/user.json' && keys.length === 2
    && keys.every(key=>['name','limit'].includes(key)) && url.searchParams.get('limit') === '100'
    && name.length > 0 && encoder.encode(name).length <= 128
    && !/^[-~]/.test(name) && !/[\s:*~"\\\p{Cc}]/u.test(name);
  const accountNegative = request.site === 'konachan' && url.pathname === '/user/check.json' && keys.length === 0;
  if(typeof xhr!=='boolean'||typeof establishSession!=='boolean'||establishSession&&(!accountNegative||!accountCredential))return fail('protocol');
  if(accountCredential!==undefined && (!accountNegative||!accountCredential
    ||Object.keys(accountCredential).sort().join()!=='password,username'
    ||typeof accountCredential.username!=='string'||!accountCredential.username||encoder.encode(accountCredential.username).length>128
    ||accountCredential.username.trim()!==accountCredential.username||/\p{Cc}/u.test(accountCredential.username)
    ||typeof accountCredential.password!=='string'||!accountCredential.password||encoder.encode(accountCredential.password).length>1024
    ||accountCredential.password.includes('\0')))return fail('protocol');
  const voteRead=request.site==='konachan'&&url.pathname==='/post/vote.json'&&keys.length===1&&keys[0]==='id'&&/^[1-9][0-9]*$/.test(url.searchParams.get('id')??'')&&Number.isSafeInteger(Number(url.searchParams.get('id')));
  const positive=value=>Number.isSafeInteger(value)&&value>0;
  const vote=request.vote;
  const voteWrite=request.site==='konachan'&&request.url==='https://konachan.com/post/vote.json'&&request.purpose==='account_vote'
    &&Object.keys(request).sort().join()==='generation,purpose,rid,site,url,vote'&&positive(request.generation)
    &&vote&&Object.keys(vote).sort().join()==='accountId,baseVote,postId,sessionGeneration,targetVote'
    &&positive(vote.accountId)&&positive(vote.postId)&&vote.sessionGeneration===request.generation
    &&[vote.baseVote,vote.targetVote].every(value=>Number.isInteger(value)&&value>=0&&value<=3)&&vote.baseVote!==vote.targetVote;
  if(voteWrite&&!allowVotes)return fail('protocol');
  if (!post && !tag && !user && !accountNegative && !voteRead && !voteWrite) return fail('protocol');
  if(!voteWrite&&request.generation!==undefined&&(!accountNegative||!positive(request.generation)))return fail('protocol');
  if(request.purpose!==undefined&&!voteWrite&&(request.site!=='konachan'||request.purpose!=='account_read'||!['/post.json','/user.json'].includes(url.pathname)))return fail('protocol');
  const maxBytes = accountNegative || voteRead || voteWrite ? 16384 : request.purpose==='account_read'&&post||url.searchParams.has('include_votes') ? 256*1024 : user || tag ? 65536 : 2*1024*1024;
  const key = '__animewallpaperApiV1';
  if (!Object.getOwnPropertyDescriptor(globalThis,key))
    Object.defineProperty(globalThis,key,{value:new Map(),configurable:false,writable:false});
  const state = globalThis[key];
  const alreadyCompleted = rid => rid <= (state.completedRid ?? 0) || !!state.completedAhead?.has(rid);
  const markCompleted = rid => {
    state.completedAhead ??= new Set();
    if (rid === (state.completedRid ?? 0) + 1) {
      state.completedRid = rid;
      while (state.completedAhead.delete(state.completedRid + 1)) state.completedRid++;
    } else if (rid > (state.completedRid ?? 0)) {
      if (state.completedAhead.size >= 8) {
        const oldest = Math.min(...state.completedAhead);
        state.completedAhead.delete(oldest);
        state.completedRid = Math.max(state.completedRid ?? 0, oldest);
      }
      state.completedAhead.add(rid);
      while (state.completedAhead.delete((state.completedRid ?? 0) + 1)) state.completedRid = (state.completedRid ?? 0) + 1;
    }
  };
  for (const [id,value] of state) if (!value.controller && value.expiresAt < Date.now()) state.delete(id);
  if (operation === 'cancel') {
    const previous = state.get(request.rid);
    if (previous) previous.controller?.abort('cancelled');
    else if (!alreadyCompleted(request.rid) && state.size < 8 && expiresAt > Date.now())
      state.set(request.rid,{expiresAt,cancelled:true});
    return fail('cancelled');
  }
  if (state.get(request.rid)?.cancelled) { state.delete(request.rid); return fail('cancelled'); }
  if (alreadyCompleted(request.rid)) return fail('cancelled');
  if (expiresAt <= Date.now()) return fail('timeout');
  if (expiresAt - Date.now() > 20_000 || state.has(request.rid) || state.size >= 8
    || [...state.values()].filter(value=>value.controller).length >= 2) return fail('busy');
  const proof=state.account;
  if(voteWrite&&(!proof||proof.id!==vote.accountId||proof.generation!==request.generation))return fail('login');
  if(accountNegative&&accountCredential)state.account=undefined;
  const controller = new AbortController(), {signal} = controller;
  state.set(request.rid,{controller,expiresAt});
  const timer = setTimeout(()=>controller.abort('timeout'),expiresAt-Date.now());
  let reader, response, cleanup, bytes;
  const cancelled = () => fail(signal.reason === 'timeout' ? 'timeout' : 'cancelled');
  const cancelReader = () => cleanup ??= Promise.resolve().then(()=>reader?.cancel()).catch(()=>{});
  const abortReader = () => { void cancelReader(); };
  try {
    response = await fetch(request.url,{method:accountNegative||voteRead||voteWrite?'POST':'GET',credentials:'include',redirect:'error',cache:'no-store',
      headers:{Accept:'application/json',...(accountNegative||voteWrite?{'Content-Type':'application/x-www-form-urlencoded'}:{}),...(xhr?{'X-Requested-With':'XMLHttpRequest'}:{})},
      ...(accountNegative?{body:accountCredential
        ?`username=${encodeURIComponent(accountCredential.username)}&password=${encodeURIComponent(accountCredential.password)}`
        :'username=__animewallpaper_missing_account_probe_20261104__&password='}:voteWrite?{body:`id=${vote.postId}&score=${vote.targetVote}&login=${encodeURIComponent(proof.name)}&password_hash=${encodeURIComponent(proof.hash)}`} :{}),signal});
    if (signal.aborted) return cancelled();
    if (response.headers.get('cf-mitigated') === 'challenge') return fail('challenge');
    if (response.status === 401) return fail('login');
    if (response.status === 403) return fail('restricted');
    if ([421,429].includes(response.status)) return fail('rate_limited');
    if (response.status >= 300 && response.status < 400) return fail('redirect');
    if (!response.ok) return fail('http');
    if (response.headers.get('content-type')?.split(';')[0].trim().toLowerCase() !== 'application/json')
      return fail('unexpected_response');
    const length = response.headers.get('content-length');
    if (length !== null && (!/^[0-9]+$/.test(length) || Number(length)>maxBytes)) return fail('limit');
    if (!response.body) return fail('contract');
    reader = response.body.getReader();
    signal.addEventListener('abort',abortReader,{once:true});
    if (signal.aborted) abortReader();
    bytes = new Uint8Array(maxBytes); let size = 0;
    for (;;) {
      const {done,value} = await reader.read();
      if (signal.aborted) return cancelled();
      if (done) break;
      if (value.byteLength > bytes.length-size) return fail('limit');
      bytes.set(value,size); size += value.byteLength;
    }
    const body = new TextDecoder('utf-8',{fatal:true}).decode(bytes.subarray(0,size));
    const parsed = JSON.parse(body);
    if (!parsed || typeof parsed !== 'object') return fail('contract');
    if(voteWrite){
      if(typeof parsed.success!=='boolean')return fail('contract');
      return {kind:'ready',body:JSON.stringify({success:parsed.success})};
    }
    // 意外的成功／已有账号／额外字段均停止，不让认证材料跨出隔离世界。
    if(accountNegative&&accountCredential) {
      if(['unknown-user','wrong-password'].includes(parsed.response))
        return {kind:'ready',body:JSON.stringify({success:false,response:'credentials_rejected'})};
      if(!Object.keys(parsed).every(key=>['success','response','exists','id','name','pass_hash','user_info','no_email'].includes(key))
        ||parsed.success!==true||parsed.response!=='success'||parsed.exists!==true
        ||!Number.isSafeInteger(parsed.id)||parsed.id<1||parsed.name!==accountCredential.username
        ||typeof parsed.pass_hash!=='string'||!/^[a-fA-F0-9]{40}$/.test(parsed.pass_hash))return fail('contract');
      if(establishSession) {
        // 凭据核验与显式建立Session分开；只在成功后执行固定认证步骤，不以失败换路。
        await cancelReader();try{reader.releaseLock();}catch{}reader=undefined;cleanup=undefined;
        if(signal.aborted)return cancelled();
        response=await fetch('https://konachan.com/user/authenticate.json',{
          method:'POST',credentials:'include',redirect:'error',cache:'no-store',signal,
          headers:{Accept:'application/json','Content-Type':'application/x-www-form-urlencoded',...(xhr?{'X-Requested-With':'XMLHttpRequest'}:{})},
          body:`user%5Bname%5D=${encodeURIComponent(accountCredential.username)}&user%5Bpassword%5D=${encodeURIComponent(accountCredential.password)}`,
        });
        if(signal.aborted)return cancelled();
        if(response.headers.get('cf-mitigated')==='challenge')return fail('challenge');
        if(response.status===401)return fail('login');
        if(response.status===403)return fail('restricted');
        if([421,429].includes(response.status))return fail('rate_limited');
        if(response.status>=300&&response.status<400)return fail('redirect');
        if(!response.ok)return fail('http');
        if(response.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='application/json')return fail('unexpected_response');
        const declared=response.headers.get('content-length');
        if(declared!==null&&(!/^[0-9]+$/.test(declared)||Number(declared)>16384))return fail('limit');
        if(!response.body)return fail('contract');
        reader=response.body.getReader();bytes.fill(0);let authSize=0;
        for(;;){const {done,value}=await reader.read();if(signal.aborted)return cancelled();if(done)break;
          if(value.byteLength>16384-authSize)return fail('limit');bytes.set(value,authSize);authSize+=value.byteLength;}
        const auth=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes.subarray(0,authSize)));
        if(!auth||auth.success!==true||!Object.keys(auth).every(key=>['success','response','reason','location'].includes(key)))return fail('contract');
      }
      // 写回候选所需派生秘密只留当前隔离世界，按认证代次绑定；不跨IPC或落盘。
      if(allowVotes&&positive(request.generation))state.account={id:parsed.id,name:parsed.name,hash:parsed.pass_hash,generation:request.generation};
      // 原始认证响应不离开本次隔离世界；只返回规范身份。
      return {kind:'ready',body:JSON.stringify({success:true,response:'success',exists:true,id:parsed.id,name:parsed.name})};
    }
    if(accountNegative && (Object.keys(parsed).sort().join()!=='exists,name,response,success'
      ||parsed.success!==true||parsed.response!=='unknown-user'||parsed.exists!==false
      ||parsed.name!=='__animewallpaper_missing_account_probe_20261104__'))return fail('contract');
    return signal.aborted ? cancelled() : {kind:'ready',body};
  } catch { return signal.aborted ? cancelled() : fail(response ? 'contract' : 'network'); }
  finally {
    clearTimeout(timer); signal.removeEventListener('abort',abortReader);
    if (accountNegative && bytes) bytes.fill(0);
    if (reader) { await cancelReader(); try { reader.releaseLock(); } catch {} }
    else { try { await response?.body?.cancel(); } catch {} }
    markCompleted(request.rid); state.delete(request.rid);
  }
}

class FrameApi {
  nextRequest = 0;
  constructor({windowForSite, authorizationRequired = ()=>{}, takeAccountCredential, xhr=false, establishSession=false, diagnostic, allowVotes=false, cleanupTimeout=3000}) {
    this.windowForSite = windowForSite; this.authorizationRequired = authorizationRequired;
    this.takeAccountCredential=takeAccountCredential;
    this.xhr=xhr;this.establishSession=establishSession;
    this.diagnostic=diagnostic;
    this.allowVotes=allowVotes===true;
    this.cleanupTimeout=cleanupTimeout;
  }
  async read(request,{isolated,signal,accountCredential:providedCredential}) {
    if (!(validApiRequest(request)||this.allowVotes&&validApiVoteRequest(request))) return {kind:'protocol',body:''};
    const win = this.windowForSite(request.site);
    if (!win || win.isDestroyed() || win.webContents.session !== isolated) return {kind:'cancelled',body:''};
    const contents = win.webContents;
    let origin;
    try { origin = new URL(contents.getURL()).origin; } catch {}
    const frameReady=origin === ORIGINS[request.site] && !contents.isLoadingMainFrame();
    this.diagnostic?.('frame',request.site,isolated,{sameSession:contents.session===isolated,frameReady,login:providedCredential!==undefined});
    if (!frameReady) {
      this.authorizationRequired(request.site); return {kind:'challenge',body:''};
    }
    // Rust业务请求与宿主验证请求共用隔离世界，统一编号避免验证污染完成水位。
    request = {...request, rid: ++this.nextRequest};
    const expiresAt = Date.now()+20_000;
    // 仅显式诊断入口可提供单次凭据；普通宿主不注入此回调。
    let accountCredential=new URL(request.url).pathname==='/user/check.json'?(providedCredential??this.takeAccountCredential?.()):undefined;
    const execute = operation => contents.executeJavaScriptInIsolatedWorld(WORLD,[{
      code:`(${apiWorld.toString()})(${JSON.stringify({request,operation,expiresAt,xhr:this.xhr,allowVotes:this.allowVotes,...(operation==='read'&&accountCredential?{accountCredential,establishSession:this.establishSession}:{})})})`,
    }],false);
    let cancellation, graceTimer, onAbort;
    // 取消后先发隔离世界 cancel 并保留短背压等待清理；若跨文档导航导致 execute 永不 settle，超时脱钩归还并发槽位。
    const abortGrace = new Promise(resolve => {
      onAbort = () => {
        cancellation ??= Promise.resolve().then(() => execute('cancel')).catch(() => {});
        if (!graceTimer) {
          graceTimer = setTimeout(() => resolve({ __detached: true }), this.cleanupTimeout);
          graceTimer.unref?.();
        }
      };
      signal.addEventListener('abort', onAbort, { once: true });
    });
    try {
      if (signal.aborted) return {kind:signal.reason==='timeout'?'timeout':'cancelled',body:''};
      const result = await Promise.race([execute('read'), abortGrace]);
      if (result?.__detached) return {kind:signal.reason==='timeout'?'timeout':'cancelled',body:''};
      if (!result || Object.keys(result).sort().join() !== 'body,kind' || !KINDS.has(result.kind)
        || typeof result.body !== 'string' || Buffer.byteLength(result.body)>bodyLimit(request)
        || result.kind !== 'ready' && result.body !== '') return {kind:'protocol',body:''};
      this.diagnostic?.('response',request.site,isolated,{kind:result.kind,login:providedCredential!==undefined});
      return result;
    } catch { return {kind:signal.aborted?(signal.reason==='timeout'?'timeout':'cancelled'):'network',body:''}; }
    finally {
      accountCredential=undefined;
      if (onAbort) signal.removeEventListener('abort', onAbort);
      clearTimeout(graceTimer);
      if (cancellation) {
        let timer;
        await Promise.race([cancellation, new Promise(resolve => { timer = setTimeout(resolve, 1500); timer.unref?.(); })]);
        clearTimeout(timer);
      }
    }
  }
}
module.exports = {FrameApi,apiWorld,WORLD};
