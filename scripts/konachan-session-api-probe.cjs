// A1只读诊断：复用生产Session选择器、安全窗口与API传输，不读取DOM或Cookie。
const {app, BrowserWindow, session} = require('electron');
const {mkdtempSync, rmSync,readFileSync,copyFileSync,chmodSync,statSync,mkdirSync,writeFileSync} = require('node:fs');
const {join,relative} = require('node:path');
const {tmpdir} = require('node:os');
const {createInterface} = require('node:readline');
const {SessionProfiles} = require('../desktop/session-profiles.cjs');
const {WebpageRoles} = require('../desktop/webpages.cjs');
const {Worker,verifyIdentity} = require('../desktop/worker.cjs');
const {API_AUTHORIZATION_URL} = require('../backend/src/site_access/browser_role.cjs');
const apiPage = process.argv.includes('--api-page');
const manualSession=process.argv.includes('--manual-session');
if(manualSession&&process.argv.some(arg=>['--once','--account-login','--account-reads','--native-body','--native-headers','--reads','--typed-api','--jpeg-headers','--jpeg-stream'].includes(arg)))throw new Error('conflicting_manual_session');
const nativeHeaders = process.argv.includes('--native-headers');
const nativeBody = process.argv.includes('--native-body');
const identityHeaders = process.argv.includes('--identity-headers');
const isolatedApi = process.argv.includes('--isolated-api');
const typedApi = process.argv.includes('--typed-api');
const jpegHeaders = process.argv.includes('--jpeg-headers');
const jpegStream = process.argv.includes('--jpeg-stream');
const reads = process.argv.includes('--reads');
const queries = process.argv.includes('--queries');
if(queries&&!reads)throw new Error('reads_required');
const accountNegative=process.argv.includes('--account-negative');
const accountLogin=process.argv.includes('--account-login');
const accountReads=process.argv.includes('--account-reads');
const accountVote=process.argv.includes('--account-vote');
const inspectVoteDir=process.argv.find(arg=>arg.startsWith('--inspect-vote-dir='))?.split('=')[1];
const accountInspection=inspectVoteDir!==undefined;
if(accountInspection&&(!/^konachan-vote-[A-Za-z0-9]{6}$/.test(inspectVoteDir)||accountVote||accountReads||!accountLogin))throw new Error('invalid_inspection_scope');
const voteSteps=process.argv.find(arg=>arg.startsWith('--vote-steps='))?.split('=')[1]??'3';
if(!['3','1-2'].includes(voteSteps)||voteSteps!=='3'&&!accountVote)throw new Error('vote_trial_not_approved');
const votePost=Number(process.argv.find(arg=>arg.startsWith('--vote-post-id='))?.split('=')[1]);
if(accountInspection&&(!Number.isSafeInteger(votePost)||votePost<1))throw new Error('invalid_inspection_scope');
if(accountVote&&(!accountLogin||accountReads||!process.argv.includes('--approved-vote-test')||!Number.isSafeInteger(votePost)||votePost<1))throw new Error('vote_trial_not_approved');
if(accountReads&&!accountLogin)throw new Error('account_login_required');
if(accountLogin&&(!isolatedApi||!apiPage||reads||typedApi||jpegHeaders||jpegStream||nativeHeaders||nativeBody||accountNegative))throw new Error('conflicting_account_login');
if(accountNegative&&(!isolatedApi||!apiPage||reads||typedApi||jpegHeaders||jpegStream||nativeHeaders||nativeBody))throw new Error('conflicting_account_probe');
if (typedApi && (!isolatedApi || reads)) throw new Error('conflicting_typed_probe');
if((jpegHeaders||jpegStream) && (!isolatedApi || reads || typedApi || jpegHeaders&&jpegStream))throw new Error('conflicting_jpeg_probe');
const uploaderApi = process.argv.includes('--uploader-api');
const tagApi = process.argv.includes('--tag-api');
if(queries&&(uploaderApi||tagApi))throw new Error('conflicting_query_probe');
if ((uploaderApi || tagApi) && !reads) throw new Error('reads_required');
if (reads && !isolatedApi) throw new Error('isolated_api_required');
if (isolatedApi && (!apiPage || nativeBody || nativeHeaders)) throw new Error('conflicting_transport');
if (identityHeaders && !nativeHeaders) throw new Error('native_headers_required');
if ((nativeHeaders || nativeBody) && !apiPage) throw new Error('api_page_required');
if (nativeHeaders && nativeBody) throw new Error('conflicting_transport');
if (apiPage && process.argv.includes('--once')) throw new Error('manual_authorization_required');
if (['no-sandbox','remote-debugging-port','remote-debugging-pipe','inspect','inspect-brk','enable-automation']
  .some(flag => app.commandLine.hasSwitch(flag))) throw new Error('unsafe_runtime_switches');
app.enableSandbox();
if(accountVote)mkdirSync(join(__dirname,'../.tools/validation'),{recursive:true,mode:0o700});
const directory = mkdtempSync(accountVote?join(__dirname,'../.tools/validation/konachan-vote-'):join(tmpdir(), 'animewallpaper-session-api-'));
app.setPath('userData', directory);
app.setPath('sessionData', join(directory, 'session'));
let roles, worker, win, bodyTransport, closing = false;
async function close() {
  if (closing) return;
  closing = true; roles?.close();
  await worker?.stop();
  if (win && !win.isDestroyed()) win.destroy();
  app.quit();
}
app.on('window-all-closed', close);
app.on('will-quit', () => {if(!accountVote)rmSync(directory, {recursive:true, force:true});});
app.whenReady().then(async () => {
  const profiles = new SessionProfiles({session, security:{mode:'memory'}});
  roles = new WebpageRoles({BrowserWindow, session, profiles, apiAuthorization:apiPage,isolatedApi,apiVotes:accountVote});
  const role = roles.role('konachan');
  win = roles.browser(role);
  win.on('closed', close);
  if (win.webContents.session !== profiles.get('konachan')) throw new Error('session_mismatch');
  if (nativeBody) {
    const {KonachanApiBody} = require('./konachan-api-body.cjs');
    const {configureSession} = require('../backend/src/site_access/browser_role.cjs');
    const {memoryPartition} = require('../desktop/session-policy.cjs');
    bodyTransport = new KonachanApiBody(win,directory);
    roles.api.close(); roles.api = bodyTransport;
    configureSession(win.webContents.session,{site:'konachan',partition:memoryPartition('konachan'),
      paused:()=>closing || role.paused,onDownload:(item,contents)=>bodyTransport.accept(item,contents)});
  }
  let accountCredential;
  if(accountLogin) {
    const {FrameApi}=require('../desktop/frame-api.cjs');
    roles.api.transport=new FrameApi({windowForSite:()=>win,allowVotes:accountVote,takeAccountCredential:()=>{
      const value=accountCredential;accountCredential=undefined;return value;
    }});
  }
  const accountTrace=[];
  if(accountReads) {
    const read=roles.api.read.bind(roles.api);
    roles.api.read=async(request,credential)=>{
      const result=await read(request,credential);
      if(accountTrace.length<64) {
        const route=new URL(request.url).pathname;
        const entry={route,kind:result.kind};
        if(route==='/user/check.json'&&result.kind==='ready') {
          try {const value=JSON.parse(result.body);entry.authAccepted=value.success===true&&value.response==='success';}catch{}
        }
        accountTrace.push(entry);
      }
      return result;
    };
  }
  let apiRequests=0,webpageRequests=0;
  if (reads) {
    const read=roles.api.read.bind(roles.api);
    roles.api.read=request=>{apiRequests++;return read(request);};
    roles.read=async()=>{webpageRequests++;return {kind:'protocol',html:''};};
  }
  if (!nativeHeaders && !manualSession) {
    // 共享Cargo路径可能被全特性构建覆盖；先固定副本并核对普通debug清单，再允许用户输入。
    const voteBuild=voteSteps==='1-2'?'konachan-api-vote-scores-fixed-trial':'konachan-api-vote-trial';
    const layout=JSON.parse(readFileSync(join(__dirname,accountVote?`../.tools/${voteBuild}/worker.json`:'../.tools/desktop-build-debug.json'),'utf8'));
    const binary=join(directory,'desktop-worker');
    copyFileSync(join(__dirname,accountVote?`../.tools/${voteBuild}/desktop-worker`:'../.tools/target/debug/desktop-worker'),binary);chmodSync(binary,0o700);
    const previousFlag=process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL,previousPost=process.env.ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID;
    const previousSteps=process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS;
    try {
      if(accountVote){process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL='1';process.env.ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID=String(votePost);process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS=voteSteps;}
      if(accountInspection)process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL='0';
      const data=accountInspection?join(__dirname,'../.tools/validation',inspectVoteDir,'data'):join(directory,'data');
      if(accountInspection&&!statSync(join(data,'wallpaper.sqlite3')).isFile())throw new Error('invalid_inspection_scope');
      worker=new Worker(binary,data,{webpages:roles,sessionApi:isolatedApi});
    } finally {
      if(previousFlag===undefined)delete process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL;else process.env.ANIMEWALLPAPER_K_API_WRITE_TRIAL=previousFlag;
      if(previousPost===undefined)delete process.env.ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID;else process.env.ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID=previousPost;
      if(previousSteps===undefined)delete process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS;else process.env.ANIMEWALLPAPER_K_API_VOTE_STEPS=previousSteps;
    }
    await verifyIdentity(worker,{version:layout.version,sha256:accountVote?layout.sha256:layout.files['.tools/target/debug/desktop-worker'],bytes:statSync(binary).size});
  }
  let running = false, attempted = false;
  async function probe(expectedName) {
    if (running || closing || attempted) return;
    attempted = true;
    running = true; roles.api.resume('konachan');
    try {
      const started = Date.now();
      if(manualSession) {
        const {FrameApi}=require('../desktop/frame-api.cjs');const cases=[];
        for(const xhr of [false,true]) {
          const controller=new AbortController(),timer=setTimeout(()=>controller.abort('timeout'),22_000);
          let result;
          try{result=await new FrameApi({windowForSite:()=>win,xhr}).read({rid:cases.length+1,site:'konachan',url:'https://konachan.com/post/vote.json?id=410399'},
            {isolated:profiles.get('konachan'),signal:controller.signal});}
          finally{clearTimeout(timer);}
          cases.push({xhr,kind:result.kind,jsonBytes:result.kind==='ready'?Buffer.byteLength(result.body):0});
          if(result.kind!=='restricted')break;
        }
        console.log(JSON.stringify({probe:'konachan_official_session_access',sameSession:true,cases,identityVerified:false,applicationLogin:false,bodyDiskWrites:0}));return;
      }
      if(accountLogin) {
        if(accountReads||accountVote||accountInspection) {
          let stage='login';
          try {
            let credential=accountCredential;accountCredential=undefined;
            const pending=worker.request('connect_account_read',{input:{site:'konachan',...credential},generation:1,remember:false});credential=undefined;
            const login=(await pending).result;
            if(!login.identity||login.identity.site!=='konachan'||login.identity.applicationLogin!==true)throw {code:'identity_unverified'};
            if(accountInspection) {
              const {inspectKonachanVoteTrial}=require('./konachan-vote-trial.cjs');
              stage='inspect';
              const result=await inspectKonachanVoteTrial(async(command,args)=>(await worker.request(command,args)).result,
                {postId:votePost,sessionGeneration:1});
              console.log(JSON.stringify({...result,sameSession:win.webContents.session===profiles.get('konachan')}));return;
            }
            if(accountVote) {
              const {runKonachanVoteTrial}=require('./konachan-vote-trial.cjs');
              const result=await runKonachanVoteTrial(async(command,args)=>(await worker.request(command,args)).result,
                {approved:true,postId:votePost,sessionGeneration:1,steps:voteSteps});
              const report={...result,sameSession:win.webContents.session===profiles.get('konachan'),dataRetained:true,dataDirectory:relative(join(__dirname,'..'),directory)};
              writeFileSync(join(directory,'vote-result.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx',mode:0o600});
              console.log(JSON.stringify(report));return;
            }
            stage='favorites';
            const mirror=(await worker.request('refresh_account_mirror',{site:'konachan',sessionGeneration:1,generation:2})).result;
            const page=(await worker.request('list_posts',{spec:{site:'konachan',rating:'safe',page:1,limit:1},mode:'live',connection:'api',generation:1})).result;
            const id=page.posts[0]?.postId;if(!Number.isSafeInteger(id))throw {code:'contract'};
            stage='personal_score';
            const personal=(await worker.request('probe_account_post',{query:{site:'konachan',sessionGeneration:1,postId:id},generation:3})).result;
            if(!Number.isInteger(personal.observation?.score)||personal.observation.score<0||personal.observation.score>3)throw {code:'contract'};
            console.log(JSON.stringify({probe:'konachan_account_read',kind:'ready',sameSession:win.webContents.session===profiles.get('konachan'),
              identityVerified:true,applicationLogin:true,mirrorSeen:mirror.progress?.seen??0,mirrorState:mirror.progress?.state??null,personalScoreRead:true,bodyDiskWrites:0,trace:accountTrace}));
          }catch(error){console.log(JSON.stringify({probe:accountInspection?'konachan_vote_inspection':accountVote?'konachan_account_vote':'konachan_account_read',kind:['trial_scope','trial_unknown','challenge','network','load_timeout','credentials_rejected','identity_mismatch','login_required','contract','collection_session_unverified','storage_busy'].includes(error?.code)?error.code:'probe_failed',stage,identityVerified:false,applicationLogin:false,...(accountVote?{dataRetained:true,dataDirectory:relative(join(__dirname,'..'),directory)}:{})}));}
          return;
        }
        try {const result=(await worker.request('probe_session_account_identity',{site:'konachan',name:expectedName})).result;
          console.log(JSON.stringify({probe:'konachan_account_login',kind:'ready',sameSession:win.webContents.session===profiles.get('konachan'),...result,apiRequests:1,bodyDiskWrites:0}));
        }catch(error){console.log(JSON.stringify({probe:'konachan_account_login',kind:error?.code??'probe_failed',identityVerified:false,applicationLogin:false}));}
        finally{accountCredential=undefined;}
        return;
      }
      if(accountNegative) {
        try {const result=(await worker.request('probe_session_account_negative',{site:'konachan'})).result;
          console.log(JSON.stringify({probe:'konachan_account_negative',kind:'ready',sameSession:win.webContents.session===profiles.get('konachan'),...result,apiRequests:1,bodyDiskWrites:0}));
        }catch(error){console.log(JSON.stringify({probe:'konachan_account_negative',kind:error?.code??'probe_failed',identityVerified:false}));}
        return;
      }
      if (reads) {
        const result=await require('./konachan-api-reads.cjs').probe(worker,{uploaderApi,tagApi,queries});
        console.log(JSON.stringify({probe:'konachan_api_reads',...result,apiRequests,webpageRequests,transport:'isolated_api_stream',diskWrites:0}));
        return;
      }
      let result, kind = 'ready', metadata;
      if(jpegHeaders||jpegStream) {
        let reopened;
        const probeName=jpegStream?'konachan_jpeg_session_body':'konachan_jpeg_native_headers';
        try {
          reopened=(await worker.request('reopen_saved_post',{key:{site:'konachan',postId:410399},mode:'live',connection:'api',generation:1})).result;
          const source=(await worker.request('probe_jpeg_source',{token:reopened.post.previewToken})).result;
          if(jpegStream) {
            const result=(await worker.request('probe_session_jpeg',{token:reopened.post.previewToken})).result;
            console.log(JSON.stringify({probe:probeName,kind:'ready',sameSession:win.webContents.session===profiles.get('konachan'),
              ...result,apiRequests:1,mediaRequests:1,bodyDiskWrites:0,transport:'isolated_jpeg_binary_chunks'}));return;
          }
          metadata=await require('./konachan-jpeg-headers.cjs').probe(win,source);
          console.log(JSON.stringify({probe:'konachan_jpeg_native_headers',sameSession:win.webContents.session===profiles.get('konachan'),
            ...metadata,apiRequests:1,mediaRequests:metadata.requestAttempted?1:0,bodyDiskWrites:0,identityVerified:false}));
        } catch(error) {console.log(JSON.stringify({probe:probeName,kind:error?.code??'probe_failed',...(jpegStream?{bodyComplete:false}:{bodyRead:false}),identityVerified:false}));}
        finally {if(reopened?.post?.previewToken)await worker.request('release_saved_post',{token:reopened.post.previewToken}).catch(()=>{});}
        return;
      }
      if (nativeHeaders) {
        // 只在固定API已经作为顶层页面加载完后开始，保留Chromium原生上下文。
        if (win.webContents.getURL() !== API_AUTHORIZATION_URL || win.webContents.isLoadingMainFrame()) kind = 'authorization_pending';
        else {
          metadata = await probeNativeHeaders(win);
          kind = metadata.kind;
        }
      } else {
        try { result = (await worker.request('probe_session_api',{site:'konachan',...(typedApi?{typed:true}:{})})).result; }
        catch (error) { kind = typeof error?.code === 'string' ? error.code : 'probe_failed'; }
      }
      // 日志只记录分类与计数，不保存账号、作品内容或远端正文。
      console.log(JSON.stringify({probe:'konachan_session_api',sameSession:win.webContents.session === profiles.get('konachan'),
        authorizationTarget:apiPage ? 'api' : 'home', kind, count:result?.count ?? null, elapsedMs:Date.now()-started,
        ...(nativeHeaders ? {transport:'native_download_headers',status:metadata?.status ?? null,
          declaredBytes:metadata?.declaredBytes ?? null,bodyRead:false} : {}),
        ...(identityHeaders ? {identityRequested:true,identityEncoding:metadata?.identityEncoding ?? false,
          transferEncoded:metadata?.transferEncoded ?? false} : {}),
        ...(nativeBody ? {transport:'native_download_body',bodyRead:bodyTransport.bytes > 0,bytes:bodyTransport.bytes} : {}),
        ...(isolatedApi ? {transport:'isolated_api_stream',diskWrites:0} : {}),
        identityVerified:false}));
      if (typedApi) console.log(JSON.stringify({probe:'konachan_typed_metadata',kind,count:result?.count ?? null,
        tagCount:result?.tagCount ?? null,classifiedTags:result?.classifiedTags ?? null,identityVerified:false}));
    } finally { running = false; await close(); }
  }
  if (process.argv.includes('--once')) {
    // 单次读取只证明公开API；不等待／自动处理挑战，也不声称登录成功。
    await probe(); return;
  }
  const input = createInterface({input:process.stdin});
  input.on('line', line => {
    if(accountLogin&&line.trim()!=='quit') {
      if(running||attempted||Buffer.byteLength(line)>8192)return;
      try {
        const value=JSON.parse(line);
        if(!value||Object.keys(value).sort().join()!=='password,username'||typeof value.username!=='string'
          ||!value.username||Buffer.byteLength(value.username)>128||value.username.trim()!==value.username||/\p{Cc}/u.test(value.username)
          ||typeof value.password!=='string'||!value.password||Buffer.byteLength(value.password)>1024||value.password.includes('\0'))throw new Error();
        accountCredential=value;void probe(value.username);
      }catch{console.log('invalid_local_credentials_input');void close();}
    }
    else if (line.trim() === 'probe') void probe();
    else if (line.trim() === 'quit') void close();
  });
  console.log(manualSession
    ? '请在固定官网登录窗口正常登录，仅在官网输入密码。完成后输入probe，对固定Safe图片的post/vote只读POST最多比较普通头与XHR头两次，不读DOM／Cookie、不授予应用身份、不落正文或修改评分。'
    : accountLogin
    ? accountVote ? '受控K写回：仅在已确认账号／图片／所选评分步骤及恢复方案后启动。Safe且权威原评分为0才按所选步骤提交，每步确认后继续并最终恢复0；失败或未知立即停，不重发，业务队列与脱敏结果保留。请完成官网验证后在本机终端输入账号及隐藏密码，不在聊天或参数中提供凭据。' : accountReads ? '请完成官网API验证后，在本机终端输入账号及隐藏密码；本轮先核对凭据，再显式建立Session，最后复用普通worker读取收藏和个人评分。仅临时登录，不记住或写入源站。' : '专用临时K认证验证：请完成API页官网验证后，在本机终端输入账号和隐藏密码。仅认证一次，不授予应用账号许可、不保存登录、不写收藏或评分。凭据不经参数／环境变量／文件／聊天，响应只输出脱敏结果。'
    : accountNegative
    ? '请完成固定API页官网验证，等JSON加载结束；不要登录。输入probe仅向固定认证API提交一次不存在账号与空密码，16KiB上限，不使用真实凭据、不改当前开发Session、不读取DOM／Cookie、不写收藏或评分；quit退出。'
    : jpegStream
    ? '请在固定API页面完成官网验证，等待JSON加载结束；无需登录。确认后只读Safe #410399的JPEG，8MiB／声明大小双上限、64KiB二进制分块交原Rust完整解码，不落图片文件。输入 probe 后退出；quit 退出。'
    : jpegHeaders
    ? '请在固定API页面完成官网验证，等待JSON加载结束；无需登录。确认后由Rust核验Safe #410399的JPEG声明，再发一次同Session原生JPEG请求，收到头立即取消；不读取图片正文／DOM／Cookie，不写文件。输入 probe 后退出；quit 退出。'
    : typedApi
    ? '请在固定API页面完成官网验证，等待JSON加载结束；无需登录。确认后只读一次Safe单条v2图片／标签元数据，2MiB上限；不读DOM／Cookie或写账号。输入 probe 后退出；quit 退出。'
    : queries
    ? '请在固定API页面完成官网验证，等待JSON加载结束；无需登录。输入 probe 先核验原4项读取，再核验日／周／月／年排行、组合筛选、升序和随机，共最多11次元数据读取；首错即停，空页单列。不读图片／DOM／Cookie，不写账号或正文；quit 退出。'
    : uploaderApi || tagApi
    ? `请在固定API页面完成官网验证并等待JSON加载结束；无需登录。输入 probe 读取Safe相邻两页、补全、详情${tagApi?'、首项补全标签的精确类型':''}${uploaderApi?'及首项公开投稿者':''}，最多${4+Number(tagApi)+Number(uploaderApi)}次API元数据读取，首错即停；不读图片／DOM，不写账号；quit 退出。`
    : reads
    ? '请在固定API页面手动完成官网验证并等待JSON加载结束；无需登录。输入 probe 核验Safe相邻两页、ta补全与首项详情，最多4次API元数据读取，首错即停；不读图片／DOM，不落正文或写账号；quit 退出。'
    : nativeBody
    ? '请在固定API页面手动完成官网验证，等待JSON显示且加载结束；无需登录。输入 probe 后临时启用8MiB文件限制，只读一次原生API正文交Rust核验，解析上限2MiB；结束恢复限制并清理，不改日常数据；quit 退出。'
    : nativeHeaders
    ? '请在固定API页面手动完成官网验证，等待JSON显示且加载结束；无需登录。输入 probe 只发一次原生API请求，收到响应头即取消，不落盘／不读正文；quit 退出。'
    : apiPage
    ? '请在固定API地址的官网窗口手动完成验证；无需登录，不复制正文。完成后输入 probe 仅请求一次同Session API并退出；quit 退出。公开JSON不代表身份认证成功。'
    : '请在Konachan官网窗口手动验证／登录。完成后输入 probe 仅请求一次只读API并退出；quit 退出。公开JSON不代表身份认证成功。');
  win.show();
  void win.loadURL(manualSession ? 'https://konachan.com/user/login' : apiPage ? API_AUTHORIZATION_URL : 'https://konachan.com/user/home')
    .catch(() => { console.log('authorization_navigation_failed'); void close(); });
}).catch(() => { console.error('session_api_probe_unavailable'); app.exit(1); });
setTimeout(() => { console.error('session_api_probe_deadline'); void close(); }, 5 * 60_000).unref();

async function probeNativeHeaders(win) {
  const isolated = win.webContents.session;
  let timer;
  try {
    return await new Promise(resolve => {
      let settled = false;
      const finish = result => { if (!settled) { settled = true; resolve(result); } };
      timer = setTimeout(() => finish({kind:'timeout'}), 20_000);
      // 此钩子只存在于独立诊断Session；响应头一律取消，下载默认拒绝策略仍保留。
      isolated.webRequest.onHeadersReceived({urls:[API_AUTHORIZATION_URL]}, (details, callback) => {
        if (details.url !== API_AUTHORIZATION_URL) { callback({cancel:true}); return; }
        const header = name => {
          const entries = Object.entries(details.responseHeaders ?? {}).filter(([key]) => key.toLowerCase() === name);
          return entries.length === 1 && Array.isArray(entries[0][1]) && entries[0][1].length === 1
            ? entries[0][1][0] : null;
        };
        const status = details.statusCode, length = header('content-length');
        const declaredBytes = length !== null && /^[0-9]{1,9}$/.test(length) ? Number(length) : null;
        const kind = header('cf-mitigated') === 'challenge' ? 'challenge'
          : status === 401 ? 'login' : status === 403 ? 'restricted'
          : [421,429].includes(status) ? 'rate_limited' : status >= 300 && status < 400 ? 'redirect'
          : status !== 200 ? 'http'
          : header('content-type')?.split(';')[0].trim().toLowerCase() !== 'application/json' ? 'unexpected_response'
          : 'json_headers';
        callback({cancel:true});
        const encoding = header('content-encoding');
        finish({kind,status,declaredBytes,identityEncoding:encoding === null || encoding.trim().toLowerCase() === 'identity',
          transferEncoded:header('transfer-encoding') !== null});
      });
      // 不添加Cookie／Origin／UA等头；官方原生方法由主frame创建请求。
      win.webContents.downloadURL(API_AUTHORIZATION_URL,identityHeaders
        ? {headers:{Accept:'application/json','Accept-Encoding':'identity'}} : undefined);
    });
  } catch { return {kind:'network'}; }
  finally {
    clearTimeout(timer);
    // 不移除钩子，直到临时Session随进程退出；迟到响应同样取消，不能落盘。
  }
}
