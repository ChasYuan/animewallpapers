const { ORIGINS } = require('./browser-role.cjs');
const {validJpegRequest}=require('./frame-jpeg.cjs');

const MAX_BYTES = 2 * 1024 * 1024;
function literalTagName(name) {
  return typeof name === 'string' && name.length > 0 && Buffer.byteLength(name) <= 128
    && !/^[-~]/.test(name) && !/[\s*~"\\\p{Cc}]/u.test(name)
    && !/^(ratio|unlocked|deleted|ext|user|sub|vote|fav|md5|rating|width|height|mpixels|score|source|id|date|pool|parent|order|change|holds|pending|shown|limit):/i.test(name);
}
const KINDS = new Set(['ready', 'challenge', 'login', 'session_reset', 'restricted', 'rate_limited', 'redirect',
  'http', 'unexpected_response', 'contract', 'limit', 'busy', 'cancelled', 'timeout', 'network', 'protocol']);
// 只接受Rust固定元数据接口及宿主账号契约诊断；普通账号许可／写回另行核验。
function validApiRequest(request) {
  if (!request || Object.keys(request).sort().join() !== (request.generation!==undefined?'generation,rid,site,url':request.purpose==='account_read'?'purpose,rid,site,url':'rid,site,url')
    || !Number.isSafeInteger(request.rid) || request.rid < 1
    || !Object.hasOwn(ORIGINS, request.site) || typeof request.url !== 'string'
    || Buffer.byteLength(request.url) > 4096) return false;
  try {
    const url = new URL(request.url), keys = [...url.searchParams.keys()];
    if(request.generation!==undefined&&(!Number.isSafeInteger(request.generation)||request.generation<1||request.site!=='konachan'||url.pathname!=='/user/check.json'))return false;
    if (url.origin !== ORIGINS[request.site] || url.username || url.password || url.hash
      || request.url !== url.href || new Set(keys).size !== keys.length) return false;
    if(request.purpose!==undefined&&(request.site!=='konachan'||request.purpose!=='account_read'||!['/post.json','/user.json'].includes(url.pathname)))return false;
    // 仅宿主负例诊断：固定空密码／不存在账号，不接收任何认证输入。
    if (url.pathname === '/user/check.json') return request.site === 'konachan' && keys.length === 0;
    if(url.pathname==='/post/vote.json')return request.site==='konachan'&&keys.length===1&&keys[0]==='id'&&/^[1-9][0-9]*$/.test(url.searchParams.get('id')??'')&&Number.isSafeInteger(Number(url.searchParams.get('id')));
    if (url.pathname === '/post.json') {
      return keys.length >= 2 && keys.every(key => ['page', 'limit', 'tags', 'api_version', 'include_tags', 'include_votes'].includes(key))
        && (!url.searchParams.has('api_version') && !url.searchParams.has('include_tags')
          || request.site === 'konachan' && url.searchParams.get('api_version') === '2' && url.searchParams.get('include_tags') === '1')
        && (!url.searchParams.has('include_votes') || request.site==='konachan' && url.searchParams.get('include_votes')==='1' && url.searchParams.get('api_version')==='2' && url.searchParams.get('include_tags')==='1')
        && /^[1-9][0-9]{0,3}$/.test(url.searchParams.get('page') ?? '')
        && /^[1-9][0-9]?$/.test(url.searchParams.get('limit') ?? '')
        && Number(url.searchParams.get('limit')) <= 48
        && Buffer.byteLength(url.searchParams.get('tags') ?? '') <= 2048
        && !/\p{Cc}/u.test(url.searchParams.get('tags') ?? '');
    }
    if (url.pathname === '/tag.json') {
      const name = url.searchParams.get('name') ?? '', prefix = name.slice(0, -1);
      return keys.length === 3 && keys.every(key => ['name', 'limit', 'order'].includes(key))
        && url.searchParams.get('order') === 'count'
        && (url.searchParams.get('limit') === '8' && name.endsWith('*') && [...prefix].length >= 2
          && literalTagName(prefix)
          || request.site === 'konachan' && ['1','100'].includes(url.searchParams.get('limit'))
          && literalTagName(name));
    }
    if (url.pathname === '/user.json' && request.site === 'konachan') {
      const name = url.searchParams.get('name') ?? '';
      return keys.length === 2 && keys.every(key => ['name','limit'].includes(key))
        && url.searchParams.get('limit') === '100' && name.length > 0 && Buffer.byteLength(name) <= 128
        && !/^[-~]/.test(name) && !/[\s:*~"\\\p{Cc}]/u.test(name);
    }
    return false;
  } catch { return false; }
}
function validApiVoteRequest(request) {
  const positive=value=>Number.isSafeInteger(value)&&value>0;
  const vote=request?.vote;
  return !!request&&Object.keys(request).sort().join()==='generation,purpose,rid,site,url,vote'
    &&request.site==='konachan'&&request.url==='https://konachan.com/post/vote.json'
    &&request.purpose==='account_vote'&&positive(request.rid)&&positive(request.generation)
    &&!!vote&&Object.keys(vote).sort().join()==='accountId,baseVote,postId,sessionGeneration,targetVote'
    &&positive(vote.accountId)&&positive(vote.postId)&&vote.sessionGeneration===request.generation
    &&Number.isInteger(vote.baseVote)&&vote.baseVote>=0&&vote.baseVote<=3
    &&Number.isInteger(vote.targetVote)&&vote.targetVote>=0&&vote.targetVote<=3&&vote.baseVote!==vote.targetVote;
}
const failure = kind => ({kind, body: ''});
const accountRead = request => request.site==='konachan'&&(request.purpose==='account_read'||new URL(request.url).pathname==='/post/vote.json'||new URL(request.url).searchParams.get('include_votes')==='1');
const bodyLimit = request => ['/user/check.json','/post/vote.json'].includes(new URL(request.url).pathname) ? 16384
  : (request.purpose==='account_read'&&new URL(request.url).pathname==='/post.json'||new URL(request.url).searchParams.has('include_votes')) ? 256*1024
  : ['/user.json','/tag.json'].includes(new URL(request.url).pathname) ? 65536 : MAX_BYTES;
class SessionApi {
  requests = new Map();
  paused = new Map();
  stopped = false;
  constructor({sessionForSite, sameSession, prepareSite, blocked = () => false, timeout = 20_000, transport, jpegTransport, accountAllowed = () => true, allowVotes = false, onChallenge = () => {}}) {
    this.sessionForSite = sessionForSite;
    this.sameSession = sameSession ?? ((site, isolated) => this.sessionForSite(site) === isolated);
    this.prepareSite = prepareSite; this.blocked = blocked; this.timeout = timeout;
    this.transport = transport;
    this.jpegTransport=jpegTransport;
    this.accountAllowed=accountAllowed;
    this.allowVotes=allowVotes===true;
    this.onChallenge=onChallenge;
  }
  pauseSite(site,rid,kind) {
    if(!['challenge','login','restricted','rate_limited','unexpected_response'].includes(kind))return;
    this.paused.set(site,kind);
    if(kind==='challenge')this.onChallenge(site);
    for(const [id,active] of this.requests)if(id!==rid&&active.site===site)active.controller.abort('cancelled');
  }
  async readJpeg(request,onChunk) {
    if(!validJpegRequest(request)||this.requests.has(request.rid)||this.stopped||!this.jpegTransport)return {kind:'protocol'};
    const {site,rid}=request;
    if(this.blocked(site))return {kind:'busy'};
    if(this.paused.has(site)) {
      if(this.paused.get(site)==='challenge')this.onChallenge(site);
      return {kind:this.paused.get(site)};
    }
    if(this.requests.size>=4||[...this.requests.values()].filter(value=>value.site===site).length>=2)return {kind:'busy'};
    const controller=new AbortController(),{signal}=controller;
    const entry={site,controller,warming:false};
    this.requests.set(rid,entry);
    let abort,timer,inflight;
    const aborted=()=>({kind:signal.reason==='timeout'?'timeout':'cancelled'});
    const cancelled=new Promise(resolve=>{
      abort=()=>resolve(aborted());
      signal.addEventListener('abort',abort,{once:true});
      timer=setTimeout(()=>controller.abort('timeout'),this.timeout);
    });
    try {
      const work=async()=>{
        entry.warming = true;
        const preparing = this.prepareSite?.(site, { signal });
        if (preparing) {
          const prepared = await preparing;
          entry.warming = false;
          if (signal.aborted) return aborted();
          if (this.stopped || this.blocked(site)) return { kind: 'cancelled' };
          if (prepared?.kind && prepared.kind !== 'ready') {
            this.pauseSite(site, rid, prepared.kind);
            return { kind: prepared.kind };
          }
          if (this.paused.has(site)) return { kind: 'cancelled' };
        } else {
          entry.warming = false;
        }
        const isolated=this.sessionForSite(site);
        const current=()=>!signal.aborted&&!this.stopped&&!this.blocked(site)&&!this.paused.has(site)&&this.sameSession(site,isolated);
        const result=await this.jpegTransport.read(request,{isolated,signal,onChunk:async chunk=>{
          if(!current())throw new Error('cancelled');await onChunk(chunk);
        }});
        if(!current())return signal.aborted?aborted():{kind:'cancelled'};
        if(!result||Object.keys(result).join()!=='kind'||!KINDS.has(result.kind))return {kind:'protocol'};
        this.pauseSite(site,rid,result.kind);return result;
      };
      inflight=work().catch(()=>signal.aborted?aborted():{kind:'network'})
        .finally(()=>this.requests.delete(rid));
      return await Promise.race([inflight,cancelled]);
    }catch{return {kind:'protocol'};}
    finally{
      clearTimeout(timer);signal.removeEventListener('abort',abort);
      controller.abort('cancelled');
      if(!inflight)this.requests.delete(rid);
    }
  }
  resume(site) {
    if (!Object.hasOwn(ORIGINS, site) || this.blocked(site) || this.stopped) return false;
    this.paused.delete(site); return true;
  }
  cancel(request) {
    const active = this.requests.get(request?.rid);
    if (active?.site === request.site) active.controller.abort('cancelled');
  }
  cancelSite(site, { keepWarming = false, preserveLogin = false } = {}) {
    if(site==='konachan'){
      if (preserveLogin && (this.accountBinding || this.accountReset)) this.accountReset = true;
      else this.accountReset = false;
      this.accountBinding=undefined;this.accountIdentity=undefined;
    }
    for (const active of this.requests.values()) {
      if (active.site === site && !(keepWarming && active.warming)) active.controller.abort('cancelled');
    }
  }
  close() {
    this.stopped = true;
    for (const active of this.requests.values()) active.controller.abort('cancelled');
  }
  async read(request, accountCredential, { bypassPause = false } = {}) {
    const voteWrite=validApiVoteRequest(request);
    if (!(validApiRequest(request)||voteWrite&&this.allowVotes) || this.requests.has(request.rid) || this.stopped) return failure('protocol');
    const {site, rid} = request;
    if(accountCredential&&(!this.accountAllowed(site)||request.url!=='https://konachan.com/user/check.json'))return failure('protocol');
    const maxBytes = bodyLimit(request);
    if (this.blocked(site)) return failure('busy');
    if (this.paused.has(site) && !bypassPause) {
      if (accountCredential && this.paused.get(site) === 'login') {
        this.paused.delete(site);
      } else {
        if(this.paused.get(site)==='challenge')this.onChallenge(site);
        return failure(this.paused.get(site));
      }
    }
    if (this.requests.size >= 4
      || [...this.requests.values()].filter(active => active.site === site).length >= 2) return failure('busy');
    const controller = new AbortController(), {signal} = controller;
    const entry = {site, controller, warming: false};
    this.requests.set(rid, entry);
    let abort, timer, inflight;
    const aborted = () => failure(signal.reason === 'timeout' ? 'timeout' : 'cancelled');
    const cancelled = new Promise(resolve => {
      abort = () => resolve(aborted());
      signal.addEventListener('abort', abort, {once: true});
      timer = setTimeout(() => controller.abort('timeout'), this.timeout);
    });
    try {
      const missingAccountKind = this.accountReset ? 'session_reset' : 'login';
      if (voteWrite && (accountCredential || !this.accountBinding
        || this.accountIdentity?.id !== request.vote.accountId || this.accountIdentity?.generation !== request.generation))
        return failure(!this.accountBinding ? missingAccountKind : 'login');
      if (accountRead(request) && !this.accountBinding) return failure(missingAccountKind);
      const work = async () => {
        if (!bypassPause) {
          entry.warming = true;
          const preparing = this.prepareSite?.(site, { signal });
          if (preparing) {
            const prepared = await preparing;
            entry.warming = false;
            if (signal.aborted) return aborted();
            if (this.stopped || this.blocked(site)) return failure('cancelled');
            if (prepared?.kind && prepared.kind !== 'ready') {
              this.pauseSite(site, rid, prepared.kind);
              return failure(prepared.kind);
            }
            if (this.paused.has(site)) return failure('cancelled');
          } else {
            entry.warming = false;
          }
        }
        let isolated;
        try { isolated = this.sessionForSite(site); } catch { return failure('protocol'); }
        if(voteWrite&&(accountCredential||this.accountBinding!==isolated
          ||this.accountIdentity?.id!==request.vote.accountId||this.accountIdentity?.generation!==request.generation))
          return failure(!this.accountBinding && this.accountReset ? 'session_reset' : 'login');
        if(accountRead(request)&&this.accountBinding!==isolated)
          return failure(!this.accountBinding && this.accountReset ? 'session_reset' : 'login');
        const current = () => !signal.aborted && !this.stopped && !this.blocked(site)
          && (bypassPause || !this.paused.has(site)) && this.sameSession(site, isolated);
        const pause = kind => {
          if(current() && !bypassPause)this.pauseSite(site,rid,kind);
        };
        if ((voteWrite || new URL(request.url).pathname === '/user/check.json') && !this.transport) return failure('protocol');
        if (this.transport && site === 'konachan') {
          const result = await this.transport.read(request,{isolated,signal,accountCredential});
          if (!current()) return signal.aborted ? aborted() : failure('cancelled');
          if(accountCredential&&result.kind==='ready') {
            const value=JSON.parse(result.body);
            if(value.success===true&&value.response==='success'&&value.exists===true&&Number.isSafeInteger(value.id)&&value.id>0&&value.name===accountCredential.username){
              this.accountBinding=isolated;this.accountIdentity={id:value.id,generation:request.generation};this.accountReset=false;
            }
          }
          pause(result.kind); return result;
        }
        // redirect:error在网络层阻断下一跳；不能依靠Electron已知不准确的Response.url。
        const response = await isolated.fetch(request.url, {method:'GET', credentials:'include',
          redirect:'error', cache:'no-store', headers:{Accept:'application/json'}, signal});
        let reader, cleanup;
        // fetch的signal未必会唤醒已挂起的read；主动取消reader，并复用同一清理任务。
        const cancelReader = () => cleanup ??= Promise.resolve().then(() => reader?.cancel()).catch(() => {});
        const abortReader = () => { void cancelReader(); };
        const reject = async kind => {
          pause(kind);
          try { await response.body?.cancel(); } catch { /* 已关闭流无需再次清理。 */ }
          return failure(kind);
        };
        if (!current()) return reject(signal.aborted ? aborted().kind : 'cancelled');
        if (response.headers.get('cf-mitigated') === 'challenge') return reject('challenge');
        if (response.status === 401) return reject('login');
        if (response.status === 403) return reject('restricted');
        if ([429, 421].includes(response.status)) return reject('rate_limited');
        if (response.status >= 300 && response.status < 400) return reject('redirect');
        if (!response.ok) return reject('http');
        if (response.headers.get('content-type')?.split(';')[0].trim().toLowerCase() !== 'application/json')
          return reject('unexpected_response');
        const length = response.headers.get('content-length');
        if (length !== null && (!/^[0-9]+$/.test(length) || Number(length) > maxBytes)) return reject('limit');
        if (!response.body) return reject('contract');
        try {
          reader = response.body.getReader();
          signal.addEventListener('abort', abortReader, {once:true});
          if (signal.aborted) abortReader();
          // 固定缓冲避免微小分块放大数组／Buffer对象数量。
          const bytes = Buffer.allocUnsafe(maxBytes); let size = 0;
          for (;;) {
            const {done, value} = await reader.read();
            if (!current()) return signal.aborted ? aborted() : failure('cancelled');
            if (done) break;
            size += value.byteLength;
            if (size > maxBytes) return failure('limit');
            bytes.set(value, size - value.byteLength);
          }
          const body = new TextDecoder('utf-8', {fatal:true}).decode(bytes.subarray(0, size));
          // 结构与字段由Rust Provider校验；传输层只保证有界、完整JSON。
          const parsed = JSON.parse(body);
          if (!parsed || typeof parsed !== 'object') return failure('contract');
          return current() ? {kind:'ready', body} : failure('cancelled');
        } catch { return signal.aborted ? aborted() : failure('contract'); }
        finally {
          signal.removeEventListener('abort', abortReader);
          await cancelReader();
          try { reader?.releaseLock(); } catch { /* 清理失败不覆盖业务结果。 */ }
        }
      };
      // 取消只结束调用方等待；底层fetch／流清理结束前仍占额度，避免连续重试积累迟到任务。
      inflight = work().catch(() => signal.aborted ? aborted() : failure('network'))
        .finally(() => this.requests.delete(rid));
      return await Promise.race([inflight, cancelled]);
    } catch { return failure('protocol'); }
    finally {
      clearTimeout(timer); signal.removeEventListener('abort', abort);
      // 中止流读取与迟到fetch；请求退出后不可重新占用账号许可。
      controller.abort('cancelled');
      if (!inflight) this.requests.delete(rid);
    }
  }
}
module.exports = {SessionApi, validApiRequest, validApiVoteRequest, MAX_BYTES, KINDS, bodyLimit};
