const {ORIGINS}=require('./browser-role.cjs');
const LIMIT=20*1024*1024,CHUNK=64*1024,WORLD=1002;
function validJpegRequest(request) {
  if(!request || Object.keys(request).sort().join()!=='bytes,rid,site,url' || request.site!=='konachan'
    || !Number.isSafeInteger(request.rid)||request.rid<1||!Number.isSafeInteger(request.bytes)||request.bytes<1||request.bytes>LIMIT
    || typeof request.url!=='string'||Buffer.byteLength(request.url)>4096)return false;
  try {
    const url=new URL(request.url),parts=url.pathname.split('/');
    const id=/^Konachan\.com%20-%20([1-9][0-9]*)%20/.exec(parts[3]??'');
    return url.origin===ORIGINS.konachan&&!url.username&&!url.password&&!url.search&&!url.hash&&url.href===request.url
      &&parts.length===4&&parts[1]==='jpeg'&&/^[a-f0-9]{32}$/.test(parts[2])&&!!id&&Number.isSafeInteger(Number(id[1]))
      &&parts[3].endsWith('.jpg')&&!/%(?:2f|5c|00|0d|0a)/i.test(parts[3]);
  }catch{return false;}
}
// 固定可信传输函数；独立世界不读取DOM／Cookie，不安装页面业务桥接。
async function jpegWorld({request,operation,expiresAt}) {
  const fail=kind=>({kind,done:true,chunk:new Uint8Array(0)});
  if(!request||Object.keys(request).sort().join()!=='bytes,rid,site,url'||request.site!=='konachan'
    ||location.origin!=='https://konachan.com'||!Number.isSafeInteger(request.rid)||request.rid<1
    ||!Number.isSafeInteger(request.bytes)||request.bytes<1||request.bytes>20*1024*1024
    ||typeof request.url!=='string'||new TextEncoder().encode(request.url).length>4096
    ||!Number.isSafeInteger(expiresAt)||!['open','next','cancel'].includes(operation))return fail('protocol');
  const url=new URL(request.url),parts=url.pathname.split('/'),id=/^Konachan\.com%20-%20([1-9][0-9]*)%20/.exec(parts[3]??'');
  if(url.origin!=='https://konachan.com'||url.username||url.password||url.search||url.hash||url.href!==request.url
    ||parts.length!==4||parts[1]!=='jpeg'||!/^[a-f0-9]{32}$/.test(parts[2])||!id||!Number.isSafeInteger(Number(id[1]))
    ||!parts[3].endsWith('.jpg')||/%(?:2f|5c|00|0d|0a)/i.test(parts[3]))return fail('protocol');
  const key='__animewallpaperJpegV1';
  if(!Object.getOwnPropertyDescriptor(globalThis,key))Object.defineProperty(globalThis,key,{value:new Map(),writable:false,configurable:false});
  const state=globalThis[key];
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
  const nowMono = () => (typeof performance !== 'undefined' && typeof performance.now === 'function' ? performance.now() : Date.now());
  for(const [rid,value] of state)if(!value.controller&&value.expiresAt<Date.now())state.delete(rid);
  let entry=state.get(request.rid);
  const finish=async()=>{
    if(!entry)return;
    clearTimeout(entry.timer);
    entry.cleanup??=Promise.resolve().then(()=>entry.reader?.cancel()).catch(()=>{});
    await entry.cleanup;
    try{entry.reader?.releaseLock();}catch{}
    if(state.get(request.rid)===entry)state.delete(request.rid);
    markCompleted(request.rid);
  };
  if(operation==='cancel') {
    if(entry?.controller){entry.controller.abort('cancelled');await finish();}
    else if(!alreadyCompleted(request.rid)&&state.size<4&&expiresAt>Date.now())state.set(request.rid,{expiresAt,cancelled:true});
    return fail('cancelled');
  }
  if(entry?.cancelled){state.delete(request.rid);return fail('cancelled');}
  if(operation==='open') {
    if(expiresAt<=Date.now()) return fail('timeout');
    if(expiresAt-Date.now()>20_000) return fail('protocol');
    if(entry||alreadyCompleted(request.rid))return fail('cancelled');
    if(state.size>=4||[...state.values()].filter(value=>value.controller).length>=2)return fail('busy');
    const remainingMs = Math.min(20_000, expiresAt - Date.now());
    const controller=new AbortController();entry={controller,expiresAt,deadline:nowMono()+remainingMs,url:request.url,bytes:request.bytes,received:0,busy:true};state.set(request.rid,entry);
    const cancelReader=()=>{entry.cleanup??=Promise.resolve().then(()=>entry.reader?.cancel()).catch(()=>{});};
    controller.signal.addEventListener('abort',cancelReader,{once:true});
    entry.timer=setTimeout(()=>controller.abort('timeout'),remainingMs);
    let response;
    try {
      response=await fetch(request.url,{method:'GET',credentials:'include',redirect:'error',cache:'no-store',headers:{Accept:'image/jpeg'},signal:controller.signal});
      let kind=controller.signal.aborted?(controller.signal.reason==='timeout'?'timeout':'cancelled')
        :response.headers.get('cf-mitigated')==='challenge'?'challenge':response.status===401?'login'
        :response.status===403?'restricted':[421,429].includes(response.status)?'rate_limited'
        :response.status>=300&&response.status<400?'redirect':response.status!==200?'http'
        :response.headers.get('content-type')?.split(';')[0].trim().toLowerCase()!=='image/jpeg'?'unexpected_response':null;
      const length=response.headers.get('content-length');
      if(!kind&&length!==null&&(!/^[0-9]+$/.test(length)||Number(length)!==request.bytes))kind='limit';
      if(kind||!response.body){try{await response.body?.cancel();}catch{}await finish();return fail(kind??'contract');}
      entry.reader=response.body.getReader();
      if(controller.signal.aborted){cancelReader();await finish();return fail(controller.signal.reason==='timeout'?'timeout':'cancelled');}
      return {kind:'ready',done:false,chunk:new Uint8Array(0)};
    }catch{await finish();return fail(controller.signal.aborted?(controller.signal.reason==='timeout'?'timeout':'cancelled'):'network');}
    finally{entry.busy=false;}
  }
  if(!entry?.reader||entry.url!==request.url||entry.bytes!==request.bytes||entry.expiresAt!==expiresAt)return fail('protocol');
  if(nowMono()>=entry.deadline){entry.controller.abort('timeout');await finish();return fail('timeout');}
  if(entry.busy)return fail('busy');entry.busy=true;
  try {
    if(entry.controller.signal.aborted){await finish();return fail(entry.controller.signal.reason==='timeout'?'timeout':'cancelled');}
    while(!entry.piece||entry.offset>=entry.piece.byteLength) {
      const value=await entry.reader.read();
      if(entry.controller.signal.aborted||nowMono()>=entry.deadline){await finish();return fail(entry.controller.signal.reason==='cancelled'?'cancelled':'timeout');}
      if(value.done){const valid=entry.received===request.bytes;await finish();return valid?{kind:'ready',done:true,chunk:new Uint8Array(0)}:fail('contract');}
      if(value.value.byteLength>request.bytes-entry.received){await finish();return fail('limit');}
      entry.received+=value.value.byteLength;entry.piece=value.value;entry.offset=0;
    }
    const end=Math.min(entry.offset+64*1024,entry.piece.byteLength),chunk=entry.piece.slice(entry.offset,end);entry.offset=end;
    return {kind:'ready',done:false,chunk};
  }catch{await finish();return fail(entry.controller.signal.aborted?(entry.controller.signal.reason==='timeout'?'timeout':'cancelled'):'network');}
  finally{entry.busy=false;}
}
class FrameJpeg {
  nextRequest = 0;
  constructor({windowForSite,authorizationRequired=()=>{}}){this.windowForSite=windowForSite;this.authorizationRequired=authorizationRequired;}
  async read(request,{isolated,signal,onChunk}) {
    if(!validJpegRequest(request))return {kind:'protocol'};
    const win=this.windowForSite(request.site);
    if(!win||win.isDestroyed()||win.webContents.session!==isolated)return {kind:'cancelled'};
    const contents=win.webContents;
    let origin;try{origin=new URL(contents.getURL()).origin;}catch{}
    if(origin!==ORIGINS.konachan||contents.isLoadingMainFrame()){this.authorizationRequired(request.site);return {kind:'challenge'};}
    const localRequest={...request,rid:++this.nextRequest};
    const expiresAt=Date.now()+20_000;
    const execute=operation=>contents.executeJavaScriptInIsolatedWorld(WORLD,[{code:`(${jpegWorld.toString()})(${JSON.stringify({request:localRequest,operation,expiresAt})})`}],false);
    let cancellation,finished=false,abortWait,onAbort;
    const abort=()=>{cancellation??=Promise.resolve().then(()=>execute('cancel')).catch(()=>{});};
    const cancelled=new Promise(resolve=>{
      abortWait=()=>resolve({__aborted:true});
      onAbort=()=>{abort();abortWait();};
      signal.addEventListener('abort',onAbort,{once:true});
    });
    let received=0;
    try {
      let operation='open';
      while(!signal.aborted) {
        const result=await Promise.race([execute(operation),cancelled]);
        if(result?.__aborted||signal.aborted)return {kind:signal.reason==='timeout'?'timeout':'cancelled'};
        if(!result||Object.keys(result).sort().join()!=='chunk,done,kind'||typeof result.done!=='boolean'
          ||!ArrayBuffer.isView(result.chunk)||result.chunk.BYTES_PER_ELEMENT!==1||result.chunk.byteLength>CHUNK
          ||result.kind!=='ready'&&(!result.done||result.chunk.byteLength))return {kind:'protocol'};
        if(result.kind!=='ready'){finished=true;return {kind:result.kind};}
        if(operation==='open') {if(result.done||result.chunk.byteLength)return {kind:'protocol'};}
        else if(result.done){finished=true;return {kind:received===request.bytes?'ready':'contract'};}
        else {
          if(result.chunk.byteLength===0||result.chunk.byteLength>request.bytes-received)return {kind:'limit'};
          await onChunk(Buffer.from(result.chunk.buffer,result.chunk.byteOffset,result.chunk.byteLength));received+=result.chunk.byteLength;
        }
        operation='next';
      }
      return {kind:signal.reason==='timeout'?'timeout':'cancelled'};
    }catch{return {kind:signal.aborted?(signal.reason==='timeout'?'timeout':'cancelled'):'network'};}
    finally{
      signal.removeEventListener('abort',onAbort);
      if(!finished)abort();
      if(cancellation){
        let timer;
        await Promise.race([cancellation,new Promise(resolve=>{timer=setTimeout(resolve,1500);timer.unref?.();})]);
        clearTimeout(timer);
      }
    }
  }
}
module.exports={FrameJpeg,jpegWorld,validJpegRequest,CHUNK,LIMIT};
