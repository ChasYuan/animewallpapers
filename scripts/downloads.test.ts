import { readFileSync } from 'node:fs';
import { installCapabilities } from '../src/lib/capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
installCapabilities(JSON.parse(readFileSync(new URL('../src/lib/fixtures/backend-contract.json', import.meta.url),'utf8')).capabilities);
import { downloadTaskBefore, downloadFileName, formatDownloadBytes, downloadPhaseLabel } from '../src/lib/download-state.ts';

test('保存文件显示名保留Unicode与POSIX合法反斜杠，不改完整路径', () => {
  assert.equal(downloadFileName('/图片/收藏/原图 1.png'),'原图 1.png');
  assert.equal(downloadFileName('/图片/a  b\nc.jpg'),'a  b\nc.jpg');
  assert.equal(downloadFileName('/图片/a\\b.jpg'),'a\\b.jpg');
  assert.equal(downloadFileName('/tmp/<img>.jpg'),'<img>.jpg');
  assert.equal(downloadFileName('/'),'/' );
  assert.equal(downloadFileName('/tmp/'),'/tmp/');
});

test('详情任务定位使用严格小于游标，保留最大安全ID和非法值边界', () => {
  assert.equal(downloadTaskBefore(1),2);
  assert.equal(downloadTaskBefore(Number.MAX_SAFE_INTEGER-1),Number.MAX_SAFE_INTEGER);
  assert.equal(downloadTaskBefore(Number.MAX_SAFE_INTEGER),'9007199254740992');
  for(const id of [null,0,-1,1.5,Infinity,NaN,Number.MAX_SAFE_INTEGER+1]) assert.equal(downloadTaskBefore(id),null);
});
import type { DownloadTask, DownloadActivity } from '../src/lib/contracts.ts';
import { activityFor, activityDescription, canOpenDownload, canRetryDownload, retryFileMissing, retryVerification, validDownloadPage, downloadStatus, downloadError, recoverySummary, downloadFailureHint, canClearDownloadHistory, validDownloadHistoryReview, downloadHistoryError } from '../src/lib/download-state.ts';
import { text } from '../src/lib/text.ts';
import { validDownloadPreference, preferredDownloadAvailable, preferredDownloadCommand, validDirectoryPreferences } from '../src/lib/download-preference.ts';
import { retryWithSavedPost } from '../src/lib/retry-post.ts';
import { nextSavedPostRequest } from '../src/lib/saved-post-request.ts';
import { validDownloadSubmission, downloadSubmissionError } from '../src/lib/download-state.ts';

test('目录状态只接受明确布尔值，未确认或畸形偏好不能当作未记住', () => {
  for (const external of [false,true]) for (const remembered of [false,true]) {
    assert.equal(validDirectoryPreferences({external,remembered,restoreError:null}),external || !remembered);
  }
  const valid={external:false,remembered:false,restoreError:'download_directory_denied'};
  assert.equal(validDirectoryPreferences(valid),true);
  for (const value of [null,undefined,{}, {...valid,external:'false'}, {...valid,remembered:0}, {...valid,restoreError:undefined}, {...valid,restoreError:'private /path'}, {...valid,restoreError:'a'.repeat(65)}]) {
    assert.equal(validDirectoryPreferences(value),false);
  }
});

test('跨组件重开代次在同毫秒与时钟回退后仍递增', t => {
  const first=nextSavedPostRequest();
  t.mock.method(Date,'now',()=>0);
  const second=nextSavedPostRequest(),third=nextSavedPostRequest();
  assert.ok(second>first && third>second && Number.isSafeInteger(third));
});

test('重试重开迟到且页面关闭时只释放自身token，不提交任务', async () => {
  const pending = Promise.withResolvers<string>();
  let open = true;
  const submitted: string[] = [], released: string[] = [];
  const result = retryWithSavedPost(() => pending.promise, () => open,
    async token => { submitted.push(token); }, async token => { released.push(token); });
  open = false; pending.resolve('lookup-old');
  assert.equal(await result, false);
  assert.deepEqual(submitted, []); assert.deepEqual(released, ['lookup-old']);
});

test('成功移交后前端不释放，失败或丢失回执也交给后端清理', async () => {
  for (const fails of [false,true]) {
    const calls: string[] = [];
    const result = retryWithSavedPost(async () => 'lookup-owned', () => true,
      async token => { calls.push(token); if (fails) throw new Error('unknown-receipt'); },
      async () => { assert.fail('移交后不能撤销活动下载的资源'); });
    if (fails) await assert.rejects(result,/unknown-receipt/);
    else assert.equal(await result,true);
    assert.deepEqual(calls,['lookup-owned']);
  }
});

test('重开失败不释放未知资源，未移交的释放失败可观察', async () => {
  await assert.rejects(retryWithSavedPost(async () => {throw new Error('lookup-failed');}, () => true,
    async () => assert.fail('未成功读取不提交'), async () => assert.fail('未得到token不释放')), /lookup-failed/);
  await assert.rejects(retryWithSavedPost(async () => 'lookup-owned', () => false,
    async () => assert.fail('已关闭不提交'), async () => {throw new Error('release-failed');}), /release-failed/);
});

test('快捷保存只派发明确选择的版本，不可用或离线时不回退', () => {
  const variants = (['preview','sample','jpeg','original'] as const).map(kind=>({kind,width:32,height:24,sizeBytes:100,format:'jpeg',downloadAvailable:kind==='jpeg'})) satisfies import('../src/lib/contracts.ts').ImageVariant[];
  for (const [variant,command] of [['preview','save_post_preview'],['sample','save_post_sample'],['jpeg','save_post_jpeg'],['original','save_post_original']] as const) {
    assert.equal(validDownloadPreference(variant),true);
    assert.equal(preferredDownloadCommand(variant),command);
    assert.equal(preferredDownloadAvailable(variant,variants,'api'),variant==='preview'||variant==='jpeg');
    assert.equal(preferredDownloadAvailable(variant,variants,'webpage'),variant==='preview'||variant==='jpeg');
    assert.equal(preferredDownloadAvailable(variant,variants,'offline'),false);
    assert.equal(preferredDownloadAvailable(variant,variants,null),false);
  }
  for (const invalid of [null,undefined,1,{},'JPEG','automatic','best','']) assert.equal(validDownloadPreference(invalid),false);
});

const task: DownloadTask = { taskId: 1, site: 'yandere', postId: 1000, variant:'preview', format:'jpeg', destination: '/synthetic/preview.jpg', state: 'completed', revision: 0, expectedBytes: 100, committedBytes: 100, sha256: 'a'.repeat(64), width: 32, height: 24, needsVerification: false, errorCode: null };

test('保存回执必须匹配本次站点／图片／版本与安全任务身份',()=>{
  const expected={site:task.site,postId:task.postId,variant:task.variant};
  assert.equal(validDownloadSubmission(task,expected),true);
  for(const change of [{site:'konachan'}, {postId:999}, {variant:'sample'}, {taskId:9007199254740992}, {taskId:0}, {revision:-1}, {destination:null}])
    assert.equal(validDownloadSubmission({...task,...change},expected),false);
  for(const value of [undefined,null,{},true])assert.equal(validDownloadSubmission(value,expected),false);
});

test('保存丢回执／存储／取消／畸形回执表达未知；明确提交前拒绝不伪装排队',()=>{
  for(const cause of [null,'lost',Error('bad receipt'),{code:'storage'},{code:'cancelled'},{code:'unknown'}])
    assert.deepEqual(downloadSubmissionError(cause),{unknown:true,message:text.downloadSaveUnconfirmed});
  for(const code of ['download_busy','download_capacity','download_unresolved','resource_denied','invalid_input','download_directory_denied'])
    assert.equal(downloadSubmissionError({code}).unknown,false);
});
test('下载页只接受当前窗口的降序唯一任务与实际末条游标，空页不得带下一页', () => {
  const items=Array.from({length:24},(_,index)=>({...task,taskId:24-index}));
  assert.equal(validDownloadPage({items,nextBefore:1},null),true);
  assert.equal(validDownloadPage({items,nextBefore:null},25),true);
  assert.equal(validDownloadPage({items:[],nextBefore:null},1),true);
  for (const value of [null,{}, {items:null,nextBefore:null},{items:[...items,task],nextBefore:1},
    {items:[task,task],nextBefore:null},{items:[task,{...task,taskId:2}],nextBefore:null},
    {items:[task],nextBefore:2},{items:[],nextBefore:1},{items:[task]},
    {items:[task],nextBefore:'01'},{items:[task],nextBefore:Number.MAX_SAFE_INTEGER+1}]) {
    assert.equal(validDownloadPage(value,null),false);
  }
  assert.equal(validDownloadPage({items,nextBefore:1},24),false);
  for (const before of [0,-1,NaN,Infinity,1.5,Number.MAX_SAFE_INTEGER+1]) assert.equal(validDownloadPage({items:[],nextBefore:null},before),false);
});
test('下载页不接受舍入身份或畸形任务，但保留旧零元数据／缺摘要及未知错误记录', () => {
  const valid=(value:unknown)=>validDownloadPage({items:[value],nextBefore:null},null);
  const legacy={...task,state:'paused',expectedBytes:0,committedBytes:0,sha256:null,width:null,height:null,needsVerification:true,errorCode:'legacy_reason'};
  assert.equal(valid(legacy),true);
  for (const [key,values] of Object.entries({taskId:[0,-1,1.5,Number.MAX_SAFE_INTEGER+1],postId:[0,Number.MAX_SAFE_INTEGER+1],
    revision:[-1,Number.MAX_SAFE_INTEGER+1],site:['other'],variant:['unverified'],format:['gif'],state:['unrecognized'],
    destination:['','bad\0path',null],expectedBytes:[-1,NaN,Number.MAX_SAFE_INTEGER+1],committedBytes:[-1,Infinity],
    sha256:['bad'],width:[0,-1,4_294_967_296],height:[0,1.5],needsVerification:['false',null],errorCode:[false]})) {
    for (const value of values) assert.equal(valid({...task,[key]:value}),false,`${key}=${value}`);
  }
  assert.equal(downloadError({code:'download_list_invalid',message:'private'}),text.downloadListInvalid);
});
test('原JPEG大于8MiB的进度和清理审阅遵循现有16MiB保存预算', () => {
  for (const bytes of [9343190,16*1024*1024]) {
    const original={...task,variant:'original' as const,expectedBytes:bytes,committedBytes:bytes};
    assert.equal(canClearDownloadHistory(original),true);
    assert.equal(validDownloadHistoryReview({reviewId:'large-original',items:[original]}),true);
    const progress: DownloadActivity={taskId:1,phase:'writing',receivedBytes:bytes,totalBytes:bytes,writtenBytes:bytes,cancelRequested:false};
    assert.deepEqual(activityFor({...original,state:'transferring'},[progress]),progress);
    assert.deepEqual(activityFor({...original,state:'transferring'},[{...progress,totalBytes:null}]),{...progress,totalBytes:null});
  }
});
test('下载面板按站点变体格式拒绝预算越界，不扩大其他路径', () => {
  for (const [site,variant,format,limit] of [
    ['yandere','preview','jpeg',512*1024],['konachan','preview','jpeg',512*1024],
    ['yandere','sample','jpeg',8*1024*1024],['yandere','jpeg','jpeg',20*1024*1024],
    ['yandere','original','png',100*1024*1024],['yandere','original','jpeg',100*1024*1024],
    ['konachan','original','jpeg',100*1024*1024],['yandere','sample','png',0],['yandere','preview','png',0],
  ] as const) {
    const bounded={...task,site,variant,format};
    if (limit>0) assert.equal(canClearDownloadHistory({...bounded,expectedBytes:limit,committedBytes:limit}),true);
    const bytes=limit+1;
    assert.equal(canClearDownloadHistory({...bounded,expectedBytes:bytes,committedBytes:bytes}),false);
    const progress: DownloadActivity={taskId:1,phase:'writing',receivedBytes:bytes,totalBytes:bytes,writtenBytes:bytes,cancelRequested:false};
    assert.equal(activityFor({...bounded,state:'transferring'},[progress]),null);
  }
});
test('清理审阅仅含有界、唯一、已核验且无错误的完成记录', () => {
  assert.equal(canClearDownloadHistory(task),true);
  assert.equal(validDownloadHistoryReview({reviewId:'local-review',items:[task]}),true);
  assert.equal(validDownloadHistoryReview({reviewId:null,items:[]}),true);
  for (const changed of [{state:'paused' as const},{state:'transferring' as const},{needsVerification:true},
    {errorCode:'download_cleanup'},{sha256:null},{sha256:'x'.repeat(64)},{committedBytes:99},
    {expectedBytes:0},{width:null},{height:0},{revision:-1},{taskId:NaN}]) {
    const unsafe={...task,...changed};
    assert.equal(canClearDownloadHistory(unsafe),false);
    assert.equal(validDownloadHistoryReview({reviewId:'local',items:[unsafe]}),false);
  }
  for (const review of [{reviewId:null,items:[task]},{reviewId:'',items:[task]},
    {reviewId:'x'.repeat(129),items:[task]},{reviewId:'local',items:[task,task]},
    {reviewId:'local',items:Array.from({length:25},(_,i)=>({...task,taskId:i+1}))}]) {
    assert.equal(validDownloadHistoryReview(review),false);
  }
});
test('清理未知回执要求刷新核对，不回显错误原文或误报记录仍在', () => {
  const unknown={code:'storage',message:'/private/path secret'};
  assert.equal(downloadHistoryError(unknown,'clear'),text.downloadHistoryClearFailed);
  assert.equal(downloadHistoryError(unknown,'review'),text.downloadHistoryReadFailed);
  assert.equal(downloadHistoryError({code:'download_history_stale'},'clear'),text.downloadHistoryStale);
  assert.equal(downloadHistoryError({code:'download_busy'},'clear'),text.downloadHistoryBusy);
});
test('重试入口仅限已支持的暂停记录，必须确认文件缺失才读取源站', () => {
  const missing = {...task, state:'paused' as const, errorCode:'file_missing'};
  for (const variant of ['preview','sample','jpeg','original']) {
    assert.equal(canRetryDownload({...missing,variant}),true);
    assert.equal(retryFileMissing({...missing,variant}),true);
  }
  for (const blocked of [task, {...missing,variant:'unverified'}, {...missing,state:'transferring' as const}]) {
    assert.equal(canRetryDownload(blocked),false); assert.equal(retryFileMissing(blocked),false);
  }
  assert.equal(canRetryDownload({...missing,site:'konachan',variant:'preview'}),true);
  assert.equal(canRetryDownload({...missing,site:'konachan',variant:'sample'}),true);
  for (const unknown of [{...missing,needsVerification:true}, {...missing,errorCode:'interrupted'}, {...missing,errorCode:'download_integrity'}]) assert.equal(retryFileMissing(unknown),false);
  assert.equal(retryFileMissing({...missing,variant:'original',format:'png'}),true);
  assert.equal(canRetryDownload({...missing,format:'png'}),false);
});
test('重试核验绑定原记录／站点／图片／变体／格式／目录和非过期修订，不接受其它记录的缺文件回执', () => {
  const original={...task,state:'paused' as const,revision:4,needsVerification:true,errorCode:'interrupted'};
  const missing={...original,revision:5,needsVerification:false,errorCode:'file_missing'};
  assert.equal(retryVerification(original,missing),'missing');
  const invalid=[null,undefined,{}, {...missing,taskId:2}, {...missing,site:'konachan'}, {...missing,postId:1001},
    {...missing,variant:'sample'}, {...missing,format:'png'}, {...missing,destination:'/synthetic/other.jpg'},
    {...missing,revision:3}, {...missing,revision:NaN}, {...missing,revision:1.5}, {...missing,revision:Number.MAX_SAFE_INTEGER+1},
    {...missing,needsVerification:'false'}, {...missing,errorCode:0}, {...missing,state:'unrecognized'}];
  for (const value of invalid) assert.equal(retryVerification(original,value),'invalid');
  for (const value of [{...missing,state:'completed',errorCode:null}, {...missing,needsVerification:true}, {...missing,errorCode:'download_integrity'}]) {
    assert.equal(retryVerification(original,value),'unavailable');
  }
  for (const value of [{...original,taskId:Number.MAX_SAFE_INTEGER+1},{...original,postId:Number.MAX_SAFE_INTEGER+1},
    {...original,revision:Number.MAX_SAFE_INTEGER+1},{...original,destination:''},{...original,destination:'bad\0path'}]) {
    assert.equal(retryVerification(value,{...value,needsVerification:false,errorCode:'file_missing'}),'invalid');
  }
  assert.equal(original.revision,4);assert.equal(original.needsVerification,true);
});
test('已知缺失的旧记录和四类保存仍可沿原任务重试，不把未知或未核验当缺失', () => {
  const versions:Pick<DownloadTask,'variant'|'format'>[]=[{variant:'preview',format:'jpeg'},{variant:'sample',format:'jpeg'},
    {variant:'jpeg',format:'jpeg'},{variant:'original',format:'jpeg'},{variant:'original',format:'png'}];
  for (const version of versions) {
    const original={...task,...version,state:'paused' as const,expectedBytes:0,committedBytes:0,sha256:null,width:null,height:null,needsVerification:true};
    assert.equal(retryVerification(original,{...original,revision:1,needsVerification:false,errorCode:'file_missing'}),'missing');
    assert.equal(retryVerification(original,{...original,revision:1,needsVerification:true,errorCode:'file_missing'}),'unavailable');
  }
});
test('读取与写入字节不等于提交完成，取消中与历史结果分别展示', () => {
  const activeTask = {...task, state:'transferring' as const};
  const active: DownloadActivity = {taskId:1,phase:'reading',receivedBytes:50,totalBytes:100,writtenBytes:0,cancelRequested:false};
  assert.equal(activityDescription(active), `${text.downloadReading} · 50 / 100 B`);
  assert.equal(activityDescription({...active,totalBytes:null}), `${text.downloadReading} · 50 B`);
  assert.equal(activityDescription({...active,phase:'writing',receivedBytes:100,writtenBytes:100}), `${text.downloadWriting} · 100 / 100 B`);
  assert.equal(activityDescription({...active,cancelRequested:true}), text.downloadCancelling);
  for (const phase of ['waiting','reading','validating','writing','committing'] as const) {
    const progress = {...active,phase};
    assert.ok(activityFor(activeTask,[progress]));
    assert.notEqual(activityDescription(progress),text.downloadCompleted);
  }
  assert.equal(activityFor(task,[active]),null);
  assert.equal(activityFor({...activeTask,taskId:2},[active]),null);
  for (const invalid of [
    {...active,receivedBytes:101},{...active,writtenBytes:51},
    {...active,receivedBytes:-1},{...active,totalBytes:0},{...active,totalBytes:8*1024*1024+1},
    {...active,receivedBytes:NaN}, {...active,writtenBytes:1.2},
  ]) assert.equal(activityFor(activeTask,[invalid]),null);
  assert.equal(activityFor(activeTask,[active,active]),null);
  assert.equal(activityFor(activeTask,[active,{...active,taskId:2},{...active,taskId:3}]),null);
});
test('启动核验有界统计区分进行中、结束及未完成，未知或不一致不冒称完成', () => {
  const status = {running:true,checked:3,verified:1,missing:1,failed:1,skipped:2,incomplete:false};
  assert.ok(recoverySummary(status).startsWith(text.downloadRecoveryRunning));
  assert.ok(recoverySummary({...status,running:false}).startsWith(text.downloadRecoveryFinished));
  assert.ok(recoverySummary({...status,running:false,incomplete:true}).startsWith(text.downloadRecoveryIncomplete));
  for (const bad of [null, {...status,checked:2}, {...status,skipped:1001}, {...status,failed:-1}, {...status,verified:NaN}]) assert.equal(recoverySummary(bad),text.downloadRecoveryUnavailable);
});
test('未知提交及中断记录不能显示完成或启用打开图片', () => {
  assert.equal(canOpenDownload(task), true);
  for (const state of ['completed','paused','transferring'] as const) {
    const uncertain = { ...task, state, needsVerification: true };
    assert.equal(canOpenDownload(uncertain), false);
    assert.notEqual(downloadStatus(uncertain), text.downloadCompleted);
  }
  assert.equal(downloadStatus({ ...task, needsVerification: true }), text.downloadUnknown);
});
test('明确缺文件、取消和失败不冒称成功，也不会启用打开', () => {
  for (const [errorCode, expected] of [['file_missing', text.downloadAbsent], ['cancelled', text.downloadCancelled], ['download_integrity', text.downloadFailed], ['interrupted', text.downloadPaused]]) {
    const record = { ...task, state: 'paused' as const, errorCode };
    assert.equal(downloadStatus(record), expected); assert.equal(canOpenDownload(record), false);
  }
});
test('核验和系统打开错误只展示受控文案，远端及私有原文不回显', () => {
  for (const cause of [null, 'private_response', { message:'private_response' }, { code:'unexpected', message:'private_response' }]) assert.equal(downloadError(cause), text.downloadFailed);
  for (const [code, expected] of [['download_busy',text.downloadBusy], ['download_open_failed',text.downloadOpenFailed], ['download_open_denied',text.downloadOpenDenied], ['download_legacy',text.downloadOpenDenied], ['download_integrity',text.downloadIntegrityFailed], ['download_file',text.downloadFileFailed], ['cancelled',text.downloadOperationStale]]) assert.equal(downloadError({ code, message:'private_response' }),expected);
});
test('目录未重新授权或平台不支持时给出恢复入口，不误报为已保存', () => {
  for (const [code, expected] of [
    ['download_directory_denied', text.downloadDirectoryDenied],
    ['download_directory_path', text.downloadDirectoryPathInvalid],
    ['download_directory_failed', text.downloadDirectoryFailed],
    ['download_directory_capacity', text.downloadDirectoryCapacity],
    ['platform_unavailable', text.downloadPlatformUnavailable],
  ]) assert.equal(downloadError({code, message:'/private/raw/path'}), expected);
});
test('源站挑战／受限／限流下载保留真实原因，不显示泛化的任务中断提示', () => {
  for (const [code, hint] of [['challenge',text.downloadChallengeHint],['access_restricted',text.downloadRestrictedHint],['rate_limited',text.downloadRateLimitedHint]]) {
    const failed={...task,state:'paused' as const,errorCode:code,needsVerification:false};
    assert.equal(downloadError({code,message:'private_body'}),hint);
    assert.equal(downloadFailureHint(failed),hint);
    assert.equal(canOpenDownload(failed),false);
    assert.equal(downloadStatus(failed),text.downloadFailed);
  }
});
test('空间和权限失败保留具体恢复入口，未知提交仍不能打开或宣称完成', () => {
  for (const [code, hint] of [['download_space',text.downloadSpaceFailed], ['download_permission',text.downloadPermissionFailed]]) {
    const failed = {...task,state:'paused' as const,errorCode:code,needsVerification:true};
    assert.equal(downloadError({code,message:'/private/raw/errno'}), hint);
    assert.equal(downloadFailureHint(failed), hint);
    assert.equal(canOpenDownload(failed), false);
    assert.equal(downloadStatus(failed),text.downloadUnknown);
    assert.equal(downloadFailureHint({...failed,errorCode:'/private/raw/errno'}),text.downloadFailureHint);
  }
});

test('取消首次目录选择是明确未提交，不提示结果未知', () => {
  const result = downloadSubmissionError({code:'download_directory_cancelled'});
  assert.equal(result.unknown, false);
  assert.match(result.message, /取消.*未开始下载/);
});

test('任务页成功而活动读取失败时保留记录并标记未知，重读后恢复', async () => {
  const { readFileSync } = await import('node:fs');
  const { transpileModule, ScriptTarget } = await import('typescript');
  const source = readFileSync(new URL('../src/lib/Downloads.svelte', import.meta.url), 'utf8');
  const body = source.slice(source.indexOf('  async function load(revealFirst'), source.indexOf('  function changePage('));
  const javascript = transpileModule(body, { compilerOptions: { target: ScriptTarget.ESNext } }).outputText;
  const run = new Function('invoke', `
    let busy=false, listLoading=false, closed=false, historyReview=null;
    let revision=0, before=null, listBefore=null, listReady=false, listError='';
    let items=[], next=null, recovery=null, activity=[], activityKnown=false, initialLanding=false;
    const document={activeElement:null};
    const validDownloadPage=()=>true;
    const downloadError=()=> 'error';
    ${javascript}
    return async () => {
      await load();
      return {listReady, items, activityKnown, activity};
    };
  `);
  let fail = false;
  const load = run(async (command: string) => {
    if (command === 'get_download_tasks') return {items:[{taskId:1}],nextBefore:null};
    if (command === 'get_download_activity') {
      if (fail) throw new Error('unavailable');
      return [{taskId:1}];
    }
    return null;
  });
  assert.equal((await load()).activityKnown, true);
  fail = true;
  const unknown = await load();
  assert.equal(unknown.listReady, true);
  assert.deepEqual(unknown.items, [{taskId:1}]);
  assert.equal(unknown.activityKnown, false);
  fail = false;
  assert.equal((await load()).activityKnown, true);
});


test('紧凑字节显示覆盖零值、单位边界和损坏数值，不参与任务提交判断',()=>{
  for(const [value,label] of [[0,'0 B'],[1023,'1023 B'],[1024,'1 KiB'],[1536,'1.5 KiB'],[1048576,'1 MiB'],[104857600,'100 MiB']] as const)assert.equal(formatDownloadBytes(value),label);
  for(const value of [-1,NaN,Infinity,1.5,Number.MAX_SAFE_INTEGER+1])assert.equal(formatDownloadBytes(value),'—');
});

test('待处理和无错误码的失败仍按状态显示，活动阶段不冒充保存完成',()=>{
  assert.equal(downloadStatus({...task,state:'pending',errorCode:null}),text.downloadPending);
  assert.equal(downloadStatus({...task,state:'failed',errorCode:null}),text.downloadFailed);
  assert.equal(downloadStatus({...task,state:'pending',needsVerification:true}),text.downloadUnknown);
  for(const phase of ['waiting','reading','validating','writing','committing'] as const){
    const activity:DownloadActivity={taskId:1,phase,receivedBytes:100,totalBytes:100,writtenBytes:100,cancelRequested:false};
    assert.notEqual(downloadPhaseLabel(activity),text.downloadCompleted);
    assert.equal(downloadPhaseLabel({...activity,cancelRequested:true}),text.downloadCancelling);
  }
});
