// 仅诊断：Rust许可的Safe JPEG，原生主frame请求收到响应头即取消，不读取正文或Cookie。
const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
function validSource(source) {
  if(!source || Object.keys(source).sort().join()!=='bytes,postId,site,url' || source.site!=='konachan'
    || !Number.isSafeInteger(source.postId) || source.postId<1 || !Number.isSafeInteger(source.bytes)
    || source.bytes<1 || source.bytes>8*1024*1024 || typeof source.url!=='string' || Buffer.byteLength(source.url)>4096) return false;
  try {
    const url=new URL(source.url),parts=url.pathname.split('/');
    return url.origin==='https://konachan.com' && !url.username && !url.password && !url.search && !url.hash
      && url.href===source.url && parts.length===4 && parts[1]==='jpeg' && /^[a-f0-9]{32}$/.test(parts[2])
      && parts[3].startsWith(`Konachan.com%20-%20${source.postId}%20`) && parts[3].endsWith('.jpg')
      && !/%(?:2f|5c|00|0d|0a)/i.test(parts[3]);
  } catch {return false;}
}
async function probe(win,source,{timeout=20_000}={}) {
  if(!validSource(source))return {kind:'protocol',bodyRead:false,requestAttempted:false};
  if(win.isDestroyed() || win.webContents.getURL()!==API_AUTHORIZATION_URL || win.webContents.isLoadingMainFrame())
    return {kind:'authorization_pending',bodyRead:false,requestAttempted:false};
  let timer,attempted=false;
  try {
    return await new Promise(resolve=>{
      let settled=false;
      const finish=result=>{if(!settled){settled=true;resolve({...result,bodyRead:false,requestAttempted:attempted});}};
      timer=setTimeout(()=>finish({kind:'timeout'}),timeout);
      win.webContents.session.webRequest.onHeadersReceived({urls:[source.url]},(details,callback)=>{
        // 保留钩子直到独立Session退出；超时后的迟到头也必须取消。
        callback({cancel:true});
        if(details.url!==source.url)return;
        const header=name=>{
          const entries=Object.entries(details.responseHeaders??{}).filter(([key])=>key.toLowerCase()===name);
          return entries.length===1 && Array.isArray(entries[0][1]) && entries[0][1].length===1 ? entries[0][1][0] : null;
        };
        const status=details.statusCode,length=header('content-length'),encoding=header('content-encoding');
        const declaredBytes=length!==null && /^[0-9]{1,9}$/.test(length)?Number(length):null;
        const identityEncoding=encoding===null || encoding.trim().toLowerCase()==='identity';
        const kind=header('cf-mitigated')==='challenge'?'challenge'
          :status===401?'login':status===403?'restricted':[421,429].includes(status)?'rate_limited'
          :status>=300&&status<400?'redirect':status!==200?'http'
          :header('content-type')?.split(';')[0].trim().toLowerCase()!=='image/jpeg'?'unexpected_response'
          :declaredBytes!==source.bytes || !identityEncoding || header('transfer-encoding')!==null?'unbounded_headers':'image_headers';
        finish({kind,status,declaredBytes,identityEncoding});
      });
      attempted=true;win.webContents.downloadURL(source.url,{headers:{Accept:'image/jpeg','Accept-Encoding':'identity'}});
    });
  } catch {return {kind:'network',bodyRead:false,requestAttempted:attempted};}
  finally {clearTimeout(timer);}
}
module.exports={probe,validSource};
