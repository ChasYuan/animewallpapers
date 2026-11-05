// 匿名只读诊断复用普通worker；不另建HTTP、账号或图片传输实现。
const {mkdtempSync, rmSync, mkdirSync, writeFileSync, readFileSync, lstatSync} = require('node:fs');
const {join, resolve} = require('node:path');
const {tmpdir} = require('node:os');
const {performance} = require('node:perf_hooks');
const {once} = require('node:events');
const {createHash} = require('node:crypto');
const {setTimeout:delay} = require('node:timers/promises');
const {Worker, verifyIdentity} = require('../desktop/worker.cjs');
const {loadLayout} = require('../desktop/layout.cjs');

// 只输出本地固定分类，不能把远端错误正文带入报告。
const ERRORS = new Set(['challenge','access_restricted','rate_limited','login_required',
  'endpoint_unavailable','http_error','unexpected_response','response_too_large',
  'network','contract','popular_contract','ranking_contract','date_contract','aspect_contract',
  'dimensions_contract','score_contract','order_contract','query_unverified','uploader_unavailable',
  'cancelled','busy','migration_pending','probe_timeout','download_completed_before_cancel']);
const contract = () => { throw {code:'contract'}; };
function apiResult(value) {
  if (!value || value.connection !== 'api' || value.fallbackReason !== null) contract();
  return value;
}
// 固定已结束的日期便于复验；只表达现有SearchSpec，不自行拼URL或解析源站字段。
function queryCases() {
  const date = {year:2026,month:10,day:1};
  return [
    ['page_two',{page:2}],
    ['tags_include_exclude',{tags:['hatsune_miku'],excludedTags:['comic']}],
    ['combined_ranges',{width:{min:800,max:4000},height:{min:600,max:4000},
      aspectRatio:{min:0.5,max:2},aggregateScore:{min:10,max:1000}}],
    ['date_range',{dateRange:{min:date,max:{year:2026,month:10,day:2}}}],
    ...['latest','score','area'].flatMap(sort => ['asc','desc'].map(direction =>
      [`sort_${sort}_${direction}`,{sort,direction}])),
    // 既有能力明确关闭比例升序，不能为诊断绕过其精确排序保护。
    ['sort_ratio_desc',{sort:'ratio',direction:'desc'}],
    ['random',{discovery:{kind:'random'}}],
    ...['day','week','month','year'].map(period => [`ranked_${period}`,{
      sort:'score',discovery:{kind:'rankedPeriod',period,date}}]),
    ['legacy_recent',{limit:40,discovery:{kind:'recent',hours:24}}],
    ...['day','week','month'].map(period => [`legacy_${period}`,{
      limit:40,discovery:{kind:'calendar',period,date}}]),
  ];
}
function checkPage(value, spec) {
  apiResult(value);
  if (!Array.isArray(value.posts) || value.posts.length > spec.limit || value.posts.some(post =>
    post.site !== 'yandere' || !Number.isSafeInteger(post.postId) || post.postId < 1
    || post.contentRating !== 'safe')
    || new Set(value.posts.map(post => post.postId)).size !== value.posts.length) contract();
  return value.posts.length;
}
async function readImage(worker, token, sample = false) {
  const resource = (await worker.request(sample?'acquire_viewer_sample':'acquire_preview',
    sample?{token}:{token,priority:'visible'})).result;
  let stream;
  try {
    const opened = (await worker.request('open_preview',{resource})).result;
    stream = opened.stream;
    if (!Number.isSafeInteger(stream) || stream < 1 || !Number.isSafeInteger(opened.size)
      || opened.size < 1 || opened.size > 8*1024*1024 || opened.mime !== 'image/jpeg') contract();
    const hash = createHash('sha256');
    let bytes = 0;
    for (let i=0;i<129;i++) {
      const next = await worker.request('read_preview',{stream});
      if (!Buffer.isBuffer(next.body) || next.body.length < 1 || next.body.length > 65536
        || typeof next.result?.done !== 'boolean') contract();
      bytes += next.body.length;
      if (bytes > opened.size) contract();
      hash.update(next.body);
      if (next.result.done) {
        if (bytes !== opened.size) contract();
        stream = undefined;
        return {bytes,digest:hash.digest('hex')};
      }
    }
    contract();
  } finally {
    try { if (stream !== undefined) await worker.request('close_preview',{stream}); }
    finally { await worker.request('release_preview',{resource}); }
  }
}
async function waitDownload(worker, id) {
  for (let i=0;i<100;i++) {
    const page = (await worker.request('get_download_tasks',{before:null})).result;
    if (!Array.isArray(page?.items)) contract();
    const task = page.items.find(task => task.taskId === id);
    if (!task) contract();
    if (task.state !== 'transferring') return task;
    await delay(100);
  }
  throw {code:'probe_timeout'};
}
async function downloadProbe(worker, post, directory) {
  // 目标仅来自本次mkdtemp；不使用远端或worker返回的路径读取文件。
  const target = join(directory,'probe-downloads');
  mkdirSync(target);
  const selection = (await worker.request('prepare_download_directory',{force:true})).result;
  await worker.request('complete_download_directory',{path:target,revision:selection.revision});
  const sample = (await worker.request('save_post_sample',{token:post.previewToken})).result;
  const done = await waitDownload(worker,sample.taskId);
  const path = join(target,`yandere-${post.postId}-sample.jpg`);
  if (done.state !== 'completed' || done.needsVerification || done.site !== 'yandere'
    || done.postId !== post.postId || done.variant !== 'sample' || done.destination !== path) contract();
  const stat = lstatSync(path);
  if (!stat.isFile() || stat.isSymbolicLink() || stat.size < 1 || stat.size > 8*1024*1024
    || stat.size !== done.committedBytes) contract();
  if (createHash('sha256').update(readFileSync(path)).digest('hex') !== done.sha256) contract();
  // 用本次新建的占位文件验证不覆盖；失败记录只读检查，不自动重试。
  const collision = join(target,`yandere-${post.postId}-preview.jpg`), sentinel = Buffer.from('probe-preserve');
  writeFileSync(collision,sentinel,{flag:'wx',mode:0o600});
  const blocked = (await worker.request('save_post_preview',{token:post.previewToken})).result;
  const rejected = await waitDownload(worker,blocked.taskId);
  if (rejected.state !== 'paused' || rejected.errorCode !== 'download_exists'
    || !readFileSync(collision).equals(sentinel)) contract();
  return {taskId:done.taskId,bytes:stat.size};
}
async function verifyRestart(worker, taskId, directory) {
  let idle = false;
  for (let i=0;i<100;i++) {
    const recovery = (await worker.request('get_download_recovery')).result;
    if (recovery?.running === false) { idle = true; break; }
    await delay(100);
  }
  if (!idle) throw {code:'probe_timeout'};
  const page = (await worker.request('get_download_tasks',{before:null})).result;
  const pending = page.items.find(task => task.taskId === taskId);
  if (!pending?.needsVerification) contract();
  // 此目录未选择“记住”，重启必须重新授予同一目录；不绕过原许可检查。
  const selection = (await worker.request('prepare_download_directory',{force:true})).result;
  await worker.request('complete_download_directory',{path:join(directory,'probe-downloads'),revision:selection.revision});
  const checked = (await worker.request('verify_download',{taskId})).result;
  if (checked.state !== 'completed' || checked.needsVerification) contract();
}
async function variantDownloads(worker, posts, directory, steps) {
  const target = join(directory,'variant-downloads');
  mkdirSync(target);
  const selection = (await worker.request('prepare_download_directory',{force:true})).result;
  await worker.request('complete_download_directory',{path:target,revision:selection.revision});
  for (const kind of ['jpeg','original']) {
    const post = posts.find(post => post.imageVariants?.some(variant => variant.kind === kind
      && variant.downloadAvailable === true && ['jpeg','png'].includes(variant.format)
      && variant.sizeBytes > 0 && variant.sizeBytes <= 8*1024*1024));
    if (!post) { steps.push({name:`${kind}_download`,kind:'limited_no_bounded_sample',maxBytes:8*1024*1024}); continue; }
    const variant = post.imageVariants.find(item => item.kind === kind);
    const started = performance.now();
    try {
      const task = (await worker.request(`save_post_${kind}`,{token:post.previewToken})).result;
      const done = await waitDownload(worker,task.taskId);
      const path = join(target,`yandere-${post.postId}-${kind}.${variant.format === 'jpeg'?'jpg':'png'}`);
      if (done.state !== 'completed' || done.needsVerification || done.destination !== path
        || done.variant !== kind || done.postId !== post.postId) contract();
      const stat = lstatSync(path);
      if (!stat.isFile() || stat.isSymbolicLink() || stat.size !== done.committedBytes
        || stat.size < 1 || stat.size > 8*1024*1024
        || createHash('sha256').update(readFileSync(path)).digest('hex') !== done.sha256) contract();
      steps.push({name:`${kind}_download`,kind:'ready',bytes:stat.size,elapsedMs:Math.round(performance.now()-started)});
    } catch(error) {
      steps.push({name:`${kind}_download`,kind:ERRORS.has(error?.code)?error.code:'probe_failed',elapsedMs:Math.round(performance.now()-started)});
      throw error;
    }
  }
}
async function grantDirectory(worker, target) {
  const selection = (await worker.request('prepare_download_directory',{force:true})).result;
  await worker.request('complete_download_directory',{path:target,revision:selection.revision});
}
function checkedSample(task, postId, target) {
  const path=join(target,`yandere-${postId}-sample.jpg`);
  if(task.state!=='completed'||task.needsVerification||task.destination!==path||task.variant!=='sample'
    ||task.site!=='yandere'||task.postId!==postId)contract();
  const stat=lstatSync(path);
  if(!stat.isFile()||stat.isSymbolicLink()||stat.size<1||stat.size>8*1024*1024||stat.size!==task.committedBytes
    ||createHash('sha256').update(readFileSync(path)).digest('hex')!==task.sha256)contract();
  return stat.size;
}
async function cancelRetryProbe(worker, post, directory) {
  const target=join(directory,'cancel-downloads');mkdirSync(target);
  await grantDirectory(worker,target);
  const initial=(await worker.request('save_post_sample',{token:post.previewToken})).result;
  await worker.request('cancel_download',{taskId:initial.taskId});
  const cancelled=await waitDownload(worker,initial.taskId);
  if(cancelled.state==='completed')throw {code:'download_completed_before_cancel'};
  if(cancelled.state!=='paused'||!['cancelled','interrupted'].includes(cancelled.errorCode))contract();
  // 显式重试仍由产品协调器先核验缺失；保留原任务，不复用历史URL。
  const retried=(await worker.request('retry_download',{taskId:initial.taskId,token:post.previewToken})).result;
  if(retried.taskId===initial.taskId)contract();
  const done=await waitDownload(worker,retried.taskId);
  const bytes=checkedSample(done,post.postId,target);
  const rows=(await worker.request('get_download_tasks',{before:null})).result.items;
  if(!rows.some(row=>row.taskId===initial.taskId&&row.state==='paused'))contract();
  return {bytes,previousTaskRetained:true};
}
async function crashedDownload(worker, post, directory) {
  const target=join(directory,'crash-downloads');mkdirSync(target);
  await grantDirectory(worker,target);
  const task=(await worker.request('save_post_sample',{token:post.previewToken})).result;
  if(task.state!=='transferring')contract();
  const exited=once(worker.child,'exit');
  if(!worker.child.kill('SIGKILL'))contract();
  await exited;
  return {taskId:task.taskId,postId:post.postId};
}
async function recoverCrashedDownload(worker, crash, directory) {
  let idle=false;
  for(let i=0;i<100;i++){
    if((await worker.request('get_download_recovery')).result.running===false){idle=true;break;}
    await delay(100);
  }
  if(!idle)throw {code:'probe_timeout'};
  const rows=(await worker.request('get_download_tasks',{before:null})).result.items;
  if(rows.length!==3||rows.some(row=>row.state==='transferring')||!rows.some(row=>row.taskId===crash.taskId))contract();
  const target=join(directory,'crash-downloads');await grantDirectory(worker,target);
  const checked=(await worker.request('verify_download',{taskId:crash.taskId})).result;
  if(checked.state==='completed')return {bytes:checkedSample(checked,crash.postId,target),outcome:'committed_before_kill_read_only_verified'};
  if(checked.state!=='paused'||checked.needsVerification||checked.errorCode!=='file_missing')contract();
  const detail=(await worker.request('reopen_saved_post',{
    key:{site:'yandere',postId:crash.postId},mode:'live',connection:'api',generation:1,
  })).result;
  apiResult(detail);
  if(detail.post?.site!=='yandere'||detail.post.postId!==crash.postId)contract();
  const retry=(await worker.request('retry_download',{taskId:crash.taskId,token:detail.post.previewToken})).result;
  if(retry.taskId===crash.taskId)contract();
  const done=await waitDownload(worker,retry.taskId);
  return {bytes:checkedSample(done,crash.postId,target),outcome:'missing_verified_then_explicit_retry'};
}
async function probe(worker, mode = false, context = {}) {
  const queries = mode === true || mode === 'queries', remaining = mode === 'remaining', media = mode === 'media', downloads = mode === 'downloads', variants = mode === 'variants';
  const steps = [];
  let webpageRequests = 0;
  const report = {probe:queries?'yandere_query_api':remaining?'yandere_remaining_api':media?'yandere_media_api':downloads?'yandere_download_api':variants?'yandere_variant_api':mode==='recovery'?'yandere_download_recovery':'yandere_anonymous_api',passed:false,identityVerified:false,steps};
  // Worker只需启用实时入口；任何误入网页的调用都拒绝，并使整个诊断失败。
  worker.webpages = {read:async () => { webpageRequests++; throw new Error('unexpected_webpage'); },
    api:{read:async () => { webpageRequests++; throw new Error('unexpected_session_api'); }},
    cancel(){},close(){}};
  async function step(name, command, args, check) {
    const started = performance.now();
    try {
      const value = command === null ? args : (await worker.request(command, args)).result;
      const count = check(value);
      steps.push({name,kind:'ready',count,elapsedMs:Math.round(performance.now()-started)});
      return value;
    } catch (error) {
      steps.push({name,kind:ERRORS.has(error?.code) ? error.code : 'probe_failed',
        elapsedMs:Math.round(performance.now()-started)});
      throw error;
    }
  }
  try {
    const page = await step('list','list_posts',{
      spec:{site:'yandere',rating:'safe',page:1,limit:24},mode:'live',connection:'api',generation:1,
    }, value => {
      apiResult(value);
      if (!Array.isArray(value.posts) || value.posts.length > 24 || value.posts.some(post =>
        post.site !== 'yandere' || !Number.isSafeInteger(post.postId) || post.postId < 1)) contract();
      return value.posts.length;
    });
    await step('completion','suggest_tags',{query:{site:'yandere',prefix:'tat',mode:'live',connection:'api',generation:1}}, value => {
      apiResult(value); if (!Array.isArray(value.items) || value.items.length > 8) contract();
      return value.items.length;
    });
    if (page.posts.length) {
      const postId = page.posts[0].postId;
      const detail = await step('detail','reopen_saved_post',{
        key:{site:'yandere',postId},mode:'live',connection:'api',generation:1,
      }, value => {
        apiResult(value);
        if (value.post?.site !== 'yandere' || value.post.postId !== postId) contract();
        return 1;
      });
      await worker.request('release_saved_post',{token:detail.post.previewToken});
    } else steps.push({name:'detail',kind:'skipped_empty_list'});
    if (remaining) {
      await step('tag_types',null,page, () => {
        let count = 0;
        for (const post of page.posts) {
          if (!Array.isArray(post.tags) || !post.tagTypes || typeof post.tagTypes !== 'object') contract();
          for (const [tag,kind] of Object.entries(post.tagTypes)) {
            if (!post.tags.includes(tag) || typeof kind !== 'string' || !/^[a-z_]{1,32}$/.test(kind)) contract();
            count++;
          }
        }
        if (!count) contract();
        return count;
      });
      const uploader = page.posts.find(post => typeof post.uploader === 'string'
        && post.uploader.length > 0 && post.uploader.length <= 128
        && !/^[-~]/.test(post.uploader) && !/[\s:*~"\\]/.test(post.uploader))?.uploader;
      if (!uploader) contract();
      await step('uploader_profile','get_uploader_profile',{site:'yandere',name:uploader}, value => {
        if (!Number.isSafeInteger(value?.id) || value.id < 1 || value.name !== uploader) contract();
        return 1;
      });
      await step('uploader_posts','list_posts',{
        spec:{site:'yandere',rating:'safe',page:1,limit:24,uploader},mode:'live',connection:'api',generation:2,
      }, value => {
        checkPage(value,{limit:24});
        if (!value.posts.length || value.posts.some(post => post.uploader !== uploader)) contract();
        return value.posts.length;
      });
      const seen = new Set();
      for (const index of [1,2]) {
        await step(`fixed_page_${index}`,'list_posts',{
          spec:{site:'yandere',rating:'safe',page:index,limit:24,direction:'asc',
            dateRange:{min:{year:2026,month:10,day:1},max:{year:2026,month:10,day:7}}},
          mode:'live',connection:'api',generation:index+2,
        }, value => {
          checkPage(value,{limit:24});
          // 分级过滤后，后页可以为空；这不是网络失败或分页契约错误。
          if (index === 1 && !value.posts.length || value.posts.some(post => seen.has(post.postId))) contract();
          for (const post of value.posts) seen.add(post.postId);
          return value.posts.length;
        });
      }
      await step('empty_page','list_posts',{
        spec:{site:'yandere',rating:'safe',page:1,limit:24,
          dateRange:{min:{year:1970,month:1,day:1},max:{year:1970,month:1,day:1}}},
        mode:'live',connection:'api',generation:5,
      }, value => { checkPage(value,{limit:24}); if (value.posts.length) contract(); return 0; });
    }
    if (media) {
      const post = page.posts.find(post => post.imageVariants?.some(variant => variant.kind === 'sample'
        && variant.view?.available === true && variant.sizeBytes > 0 && variant.sizeBytes <= 8*1024*1024));
      if (!post) contract();
      let cold;
      // 走生产二进制资源流；只保留计数，摘要仅在内存中比较冷／热结果。
      for (const name of ['preview_cold','preview_warm','sample']) {
        const started = performance.now();
        try {
          const value = await readImage(worker,post.previewToken,name === 'sample');
          if (name === 'preview_cold') cold = value;
          if (name === 'preview_warm' && (value.bytes !== cold.bytes || value.digest !== cold.digest)) contract();
          steps.push({name,kind:'ready',bytes:value.bytes,elapsedMs:Math.round(performance.now()-started)});
        } catch (error) {
          steps.push({name,kind:ERRORS.has(error?.code)?error.code:'probe_failed',elapsedMs:Math.round(performance.now()-started)});
          throw error;
        }
      }
    }
    if (downloads) {
      const post = page.posts.find(post => post.imageVariants?.some(variant => variant.kind === 'sample'
        && variant.downloadAvailable === true && variant.format === 'jpeg'
        && variant.sizeBytes > 0 && variant.sizeBytes <= 8*1024*1024));
      const started = performance.now();
      try {
        if (!post || typeof context.directory !== 'string') contract();
        const result = await downloadProbe(worker,post,context.directory);
        context.downloadTask = result.taskId;
        steps.push({name:'sample_download_and_no_overwrite',kind:'ready',bytes:result.bytes,
          elapsedMs:Math.round(performance.now()-started)});
      } catch(error) {
        steps.push({name:'sample_download_and_no_overwrite',kind:ERRORS.has(error?.code)?error.code:'probe_failed',
          elapsedMs:Math.round(performance.now()-started)});
        throw error;
      }
    }
    if (variants) await variantDownloads(worker,page.posts,context.directory,steps);
    if(mode==='recovery'){
      const post=page.posts.find(post=>post.imageVariants?.some(variant=>variant.kind==='sample'
        &&variant.downloadAvailable===true&&variant.format==='jpeg'&&variant.sizeBytes>0&&variant.sizeBytes<=8*1024*1024));
      if(!post)contract();
      const started=performance.now();
      try{
        const result=await cancelRetryProbe(worker,post,context.directory);
        steps.push({name:'cancel_then_explicit_retry',kind:'ready',...result,elapsedMs:Math.round(performance.now()-started)});
        context.recoveryPost=post;
      }catch(error){steps.push({name:'cancel_then_explicit_retry',kind:ERRORS.has(error?.code)?error.code:'probe_failed'});throw error;}
    }
    if (queries) {
      let generation = 1;
      for (const [name, fields] of queryCases()) {
        const spec = {site:'yandere',rating:'safe',page:1,limit:24,...fields};
        await step(name,'list_posts',{spec,mode:'live',connection:'api',generation:++generation},
          value => checkPage(value,spec));
      }
    }
    await step('anonymous_status','get_account_read_status',{site:'yandere'}, status => {
      if (status?.identity !== null || status.sessionGeneration !== null || status.pending !== false) contract();
      return 0;
    });
    report.passed = page.posts.length > 0 && webpageRequests === 0;
  } catch { /* 首次失败即停止，不重试、切换适配器或继续请求。 */ }
  return {...report,webpageRequests,...(queries ? {queryCoverage:{
    planned:queryCases().length,
    completed:steps.filter(item => queryCases().some(([name]) => name === item.name) && item.kind === 'ready').length,
    empty:steps.filter(item => queryCases().some(([name]) => name === item.name) && item.kind === 'ready' && item.count === 0).map(item => item.name),
  }} : {})};
}

async function run(root = resolve(__dirname,'..'), mode = false) {
  const layout = loadLayout(root,'debug');
  const directory = mkdtempSync(join(tmpdir(),'anime-yandere-api-'));
  let worker, timer;
  try {
    worker = new Worker(layout.worker,directory,{webpages:{read:async()=>{throw new Error('unexpected_webpage');},cancel(){},close(){}}});
    timer = setTimeout(() => { void worker.stop(); },mode?180_000:75_000);
    const identity = await verifyIdentity(worker,{version:layout.manifest.version,sha256:layout.workerSha,bytes:layout.workerBytes});
    const context = {directory}, report = await probe(worker,mode,context);
    if (report.passed && mode === 'downloads') {
      const started = performance.now();
      try {
        await worker.stop();
        worker = new Worker(layout.worker,directory);
        await verifyIdentity(worker,{version:layout.manifest.version,sha256:layout.workerSha,bytes:layout.workerBytes});
        await verifyRestart(worker,context.downloadTask,directory);
        report.steps.push({name:'restart_read_only_verify',kind:'ready',count:1,elapsedMs:Math.round(performance.now()-started)});
      } catch {
        report.passed = false;
        report.steps.push({name:'restart_read_only_verify',kind:'probe_failed',elapsedMs:Math.round(performance.now()-started)});
      }
    }
    if(report.passed&&mode==='recovery'){
      const started=performance.now();
      try{
        const crash=await crashedDownload(worker,context.recoveryPost,directory);
        worker=new Worker(layout.worker,directory,{webpages:{
          read:async()=>{report.webpageRequests++;throw new Error('unexpected_webpage');},cancel(){},close(){}}});
        await verifyIdentity(worker,{version:layout.manifest.version,sha256:layout.workerSha,bytes:layout.workerBytes});
        const recovered=await recoverCrashedDownload(worker,crash,directory);
        if(report.webpageRequests!==0)contract();
        report.steps.push({name:'sigkill_restart_verify_and_retry',kind:'ready',...recovered,elapsedMs:Math.round(performance.now()-started)});
      }catch(error){report.passed=false;report.steps.push({name:'sigkill_restart_verify_and_retry',kind:ERRORS.has(error?.code)?error.code:'probe_failed'});}
    }
    return {...report,worker:identity};
  } finally {
    clearTimeout(timer);
    await worker?.stop();
    rmSync(directory,{recursive:true,force:true});
  }
}
module.exports = {probe,run,queryCases,readImage,downloadProbe,verifyRestart,variantDownloads,cancelRetryProbe,crashedDownload,recoverCrashedDownload};
if (require.main === module) {
  if (process.argv.length !== 2 && !(process.argv.length === 3 && ['--queries','--remaining','--media','--downloads','--variants','--recovery'].includes(process.argv[2]))) {
    process.stderr.write('用法：node scripts/yandere-api-read-probe.cjs [--queries|--remaining|--media|--downloads|--variants|--recovery]\n'); process.exitCode=1;
  }
  else run(resolve(__dirname,'..'),process.argv[2]?.slice(2) ?? false).then(report => { process.stdout.write(JSON.stringify(report)+'\n'); process.exitCode=report.passed?0:1; })
    .catch(() => { process.stderr.write('yandere_api_probe_unavailable\n'); process.exitCode=1; });
}
