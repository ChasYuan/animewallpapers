import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validSnapshot,validateSnapshots,snapshotError,startupRecoveryError,validSummary,validRehearsal,validPreviewBackup,validPreviewRestore,validRecoveryProfile,validateRecoveryProfiles,recoveryProfileManifest,sameRecoveryProfile,snapshotManifest } from '../src/lib/snapshots.ts';
import { text } from '../src/lib/text.ts';
import { validSelectionStatus,validSelectionReview,selectionError,confirmSelection } from '../src/lib/recovery-selection.ts';
test('确认回执丢失只发送一次并读回实际已提交选择，不显示未发生或成功',async()=>{
  const status={supported:true,currentProfileId:null,nextProfileId:'recovered-1-1',nextKnown:true,blocked:false,pending:false,selectionError:null};
  const review={token:'abcdef-1',profileId:'recovered-1-1',discardPending:false,preservesInvalidSelection:false,expiresInSeconds:300,target:{kind:'empty' as const}};
  for(const failure of ['IPC closed',new Error('private'),{code:'contract',message:'secret'},{code:'recovery_selection_unknown'}]){
    let submitted=0,read=0;
    const result=await confirmSelection(review,async token=>{assert.equal(token,review.token);submitted++;throw failure;},async()=>{assert.equal(submitted,1);read++;return status;});
    assert.equal(submitted,1);assert.equal(read,1);assert.deepEqual(result,{status,message:text.selectionReadBack,error:text.selectionUnknownResult});
  }
});
test('确认后刷新失败与确认未知分开，畸形读回不恢复可提交状态',async()=>{
  const review={token:'abcdef-1',profileId:null,discardPending:false,preservesInvalidSelection:false,expiresInSeconds:300,target:{kind:'current' as const}};
  for(const acknowledged of [true,false])for(const malformed of [true,false]){
    let submitted=0;
    const result=await confirmSelection(review,async()=>{submitted++;if(!acknowledged)throw 'lost';},async()=>{if(malformed)return JSON.parse('{}');throw 'read failed';});
    assert.equal(submitted,1);assert.equal(result.status,null);
    assert.equal(result.error,acknowledged?text.selectionRefreshFailed:text.selectionUnknownResult);
    assert.equal(result.message,acknowledged?text.selectionSaved:'');
  }
});
test('成功确认及清理保持各自回执，读回未发生的选择不会被猜成目标',async()=>{
  const status={supported:true,currentProfileId:null,nextProfileId:null,nextKnown:true,blocked:false,pending:false,selectionError:null};
  const review={token:'abcdef-1',profileId:null,discardPending:false,preservesInvalidSelection:false,expiresInSeconds:300,target:{kind:'current' as const}};
  for(const discardPending of [true,false]){
    assert.deepEqual(await confirmSelection({...review,discardPending},async()=>{},async()=>status),{status,message:discardPending?text.selectionDiscarded:text.selectionSaved,error:''});
  }
  const result=await confirmSelection(review,async()=>{throw 'lost-before-send';},async()=>status);
  assert.deepEqual(result.status,status);assert.equal(result.error,text.selectionUnknownResult);assert.equal(result.message,text.selectionReadBack);
});
test('恢复选择状态必须区分当前／下次／未读取和受阻，不能把缺失值当作原目录',()=>{
  const status={supported:true,currentProfileId:null,nextProfileId:'recovered-1-1',nextKnown:true,blocked:false,pending:false,selectionError:null};
  assert.equal(validSelectionStatus(status),true);
  for(const bad of [{...status,currentProfileId:undefined},{...status,nextKnown:false},{...status,nextProfileId:'../escape'},{...status,supported:false},{...status,blocked:'yes'},{...status,selectionError:'private arbitrary message'}])assert.equal(validSelectionStatus(bad as typeof status),false);
  assert.equal(validSelectionStatus({...status,nextProfileId:null,nextKnown:false,blocked:true,selectionError:'recovery_selection_file'}),true);
});
test('选择确认必须绑定审阅目标和意图，拒绝缺失／过长令牌及未知有效期',()=>{
  const status={supported:true,currentProfileId:null,nextProfileId:'recovered-1-1',nextKnown:true,blocked:false,pending:false,selectionError:null};
  const summary={localFavorites:1,searchHistory:2,viewHistory:3,savedSearches:4,mirrorRecords:5,syncRecords:6,downloadRecords:7};
  const review={token:'abcdef-1',profileId:'recovered-1-1',discardPending:false,preservesInvalidSelection:false,expiresInSeconds:300,target:{kind:'existing' as const,summary}};
  assert.equal(validSelectionReview(review,'recovered-1-1',false,status),true);
  assert.equal(validSelectionReview(review,'recovered-2-1',false,status),false);
  for(const bad of [{...review,token:''},{...review,token:'a'.repeat(97)},{...review,expiresInSeconds:301},{...review,profileId:undefined},{...review,preservesInvalidSelection:undefined},{...review,target:undefined},{...review,target:{kind:'existing',summary:{...summary,downloadRecords:-1}}}])assert.equal(validSelectionReview(bad as typeof review,'recovered-1-1',false,status),false);
  assert.equal(validSelectionReview({...review,profileId:null,discardPending:true,target:{kind:'pending'}},null,true,status),true);
  assert.equal(validSelectionReview({...review,profileId:null,discardPending:true,preservesInvalidSelection:true,target:{kind:'pending'}},null,true,status),false);
});
test('恢复审阅区分当前数据、当前摘要、空库和只清理临时记录，不能猜缺失摘要为零',()=>{
  const status={supported:true,currentProfileId:'recovered-2-1',nextProfileId:null,nextKnown:true,blocked:false,pending:false,selectionError:null};
  const base={token:'abcdef-1',profileId:null,discardPending:false,preservesInvalidSelection:false,expiresInSeconds:300};
  assert.equal(validSelectionReview({...base,target:{kind:'empty'}},null,false,status),true);
  assert.equal(validSelectionReview({...base,profileId:'recovered-1-1',target:{kind:'empty'}},'recovered-1-1',false,status),false);
  assert.equal(validSelectionReview({...base,profileId:status.currentProfileId,target:{kind:'current'}},status.currentProfileId,false,status),true);
  assert.equal(validSelectionReview({...base,target:{kind:'current'}},null,false,status),false);
  assert.equal(validSelectionReview({...base,target:{kind:'pending'}},null,false,status),false);
});
test('选择错误只显示集中安全文案，并明确失效选择没有打开业务库',()=>{
  assert.equal(selectionError({code:'recovery_selection_changed',message:'secret'}),text.selectionChanged);
  assert.equal(selectionError({code:'recovery_selection_stale'}),text.selectionStale);
  assert.equal(selectionError({code:'recovery_profile_busy'}),text.selectionBusy);
  assert.equal(selectionError({code:'unknown',message:'secret'}),text.selectionFailed);
  assert.equal(startupRecoveryError({code:'recovery_selection_file',message:'secret'}),text.selectionStartup);
});
const item={formatVersion:1,id:'snapshot-1791840000000-1',createdAt:1791840000000,schemaVersion:13,bytes:4096,sha256:'a'.repeat(64),path:'/synthetic/database.sqlite3'};
test('快照操作载荷保留完整创建基线，不发送路径或临时摘要',()=>{
  assert.deepEqual(snapshotManifest({...item,summary:{localFavorites:1,searchHistory:0,viewHistory:0,savedSearches:0,mirrorRecords:0,syncRecords:0,downloadRecords:0}}),
    {formatVersion:1,id:item.id,createdAt:item.createdAt,schemaVersion:13,bytes:4096,sha256:item.sha256});
  assert.equal(snapshotError({code:'snapshot_changed',message:'/private'}),text.snapshotChanged);
});
const profile={formatVersion:1,id:'recovered-1791840000000-1',sourceId:item.id,sourceSha256:item.sha256,createdAt:item.createdAt,appIdentifier:'test.app',schemaVersion:18,databaseBytes:4096,databaseSha256:'b'.repeat(64),restoredCount:1,omittedCount:1,imageBytes:512,summary:{localFavorites:1,searchHistory:1,viewHistory:0,savedSearches:0,mirrorRecords:0,syncRecords:0,downloadRecords:2},sessionsRevoked:true,workPaused:true,path:'/synthetic/recovered/data/test.app'};
test('副本核验与启动绑定完整列表基线，载荷不含路径且摘要独立复制',()=>{
  const expected=recoveryProfileManifest(profile);
  assert.equal(Object.hasOwn(expected,'path'),false);
  assert.notEqual(expected.summary,profile.summary);
  assert.equal(sameRecoveryProfile({...profile,includeImages:true},profile),true);
  for(const changed of [{sourceId:'snapshot-2-1'},{createdAt:profile.createdAt+1},{schemaVersion:19},{appIdentifier:'another.app'},
    {databaseBytes:8192},{restoredCount:0,omittedCount:2,imageBytes:0},{summary:{...profile.summary,localFavorites:2}},{path:'/other/profile'}]) {
    assert.equal(sameRecoveryProfile({...profile,...changed},profile),false);
  }
});
test('持久恢复副本必须绑定源快照、实际副本摘要与已撤销会话／暂停状态',()=>{
  assert.equal(validRecoveryProfile(profile),true);
  for(const bad of [{...profile,id:'../profile'},{...profile,sourceId:'../snapshot'},{...profile,sourceSha256:'secret'},{...profile,sessionsRevoked:false},{...profile,workPaused:false},{...profile,restoredCount:0},{...profile,omittedCount:1001},{...profile,databaseBytes:0},{...profile,imageBytes:128*1024*1024+1},{...profile,appIdentifier:'../app'},{...profile,path:'\0private'}]) assert.equal(validRecoveryProfile(bad),false);
  assert.equal(snapshotError({code:'recovery_profile_changed',message:'private'}),text.recoveryFailed);
});
test('恢复副本列表拒绝重复身份、越界残留及部分不可信回执',()=>{
  validateRecoveryProfiles({items:[profile],incompleteCount:1,unreadableCount:0});
  for(const bad of [{items:[profile,profile],incompleteCount:0,unreadableCount:0},{items:[{...profile,workPaused:false}],incompleteCount:0,unreadableCount:0},{items:[profile],incompleteCount:16,unreadableCount:0}]) assert.throws(()=>validateRecoveryProfiles(bad));
});
test('含预览恢复演练必须说明未包含任务，结果与下载记录数及清理安全状态一致',()=>{
  const receipt={id:item.id,databaseSha256:item.sha256,restoredCount:1,omittedCount:2,bytes:512,summary:{localFavorites:1,searchHistory:0,viewHistory:0,savedSearches:0,mirrorRecords:0,syncRecords:0,downloadRecords:3},sessionsRevoked:true,workPaused:true,temporaryCopyRemoved:true};
  assert.equal(validPreviewRestore(receipt,item),true);
  for(const bad of [{...receipt,restoredCount:2},{...receipt,omittedCount:0},{...receipt,sessionsRevoked:false},{...receipt,workPaused:false},{...receipt,temporaryCopyRemoved:false},{...receipt,databaseSha256:'b'.repeat(64)},{...receipt,summary:{...receipt.summary,downloadRecords:2}}])assert.equal(validPreviewRestore(bad,item),false);
});
test('预览备份限定数量／总字节且绑定数据库快照，不隐去未包含的任务',()=>{
  const receipt={id:item.id,databaseSha256:item.sha256,includedCount:2,omittedCount:3,bytes:2048,path:'/synthetic/preview-backup'};
  assert.equal(validPreviewBackup(receipt,item),true);
  assert.equal(validPreviewBackup({...receipt,bytes:2*9343190},item),true);
  assert.equal(validPreviewBackup({...receipt,includedCount:1,bytes:100*1024*1024},item),true);
  assert.equal(validPreviewBackup({...receipt,includedCount:1,bytes:100*1024*1024+1},item),false);
  assert.equal(validPreviewRestore({id:item.id,databaseSha256:item.sha256,restoredCount:2,omittedCount:0,bytes:2*9343190,summary:{localFavorites:1,searchHistory:0,viewHistory:0,savedSearches:0,mirrorRecords:0,syncRecords:0,downloadRecords:2},sessionsRevoked:true,workPaused:true,temporaryCopyRemoved:true},item),true);
  assert.equal(validPreviewBackup({...receipt,includedCount:0,bytes:0},item),true);
  for(const bad of [{...receipt,id:'snapshot-1-0'},{...receipt,databaseSha256:'b'.repeat(64)},{...receipt,includedCount:1001},{...receipt,omittedCount:999},{...receipt,bytes:0},{...receipt,bytes:128*1024*1024+1},{...receipt,bytes:NaN},{...receipt,path:'\0private'},{...receipt,includedCount:0}])assert.equal(validPreviewBackup(bad,item),false);
  assert.equal(snapshotError({code:'snapshot_backup_missing',message:'private'}),text.snapshotBackupMissing);
  assert.equal(snapshotError({code:'snapshot_backup_exists'}),text.snapshotBackupExists);
  assert.equal(snapshotError({code:'snapshot_backup_directory_denied',message:'/private/raw/path'}),text.snapshotBackupDirectoryDenied);
});
test('恢复演练绑定快照摘要与版本；会话／任务／清理检查未确认不能显示通过',()=>{
  const report={id:item.id,sha256:item.sha256,sourceSchemaVersion:13,restoredSchemaVersion:13,summary:{localFavorites:1,searchHistory:0,viewHistory:0,savedSearches:0,mirrorRecords:1,syncRecords:2,downloadRecords:2},sessionsRevoked:true,workPaused:true,temporaryCopyRemoved:true};
  assert.equal(validRehearsal(report,item),true);
  for(const bad of [{...report,id:'snapshot-1-0'},{...report,sha256:'b'.repeat(64)},{...report,sourceSchemaVersion:12},{...report,restoredSchemaVersion:12},{...report,restoredSchemaVersion:NaN},{...report,sessionsRevoked:false},{...report,workPaused:false},{...report,temporaryCopyRemoved:false},{...report,summary:{...report.summary,syncRecords:-1}}])assert.equal(validRehearsal(bad,item),false);
  assert.equal(snapshotError({code:'snapshot_rehearsal_cleanup',message:'private'}),text.snapshotRehearsalCleanup);
});
test('核验摘要只接受完整非负整数计数；旧版本缺摘要不被伪造为零',()=>{
  const summary={localFavorites:31,searchHistory:2,viewHistory:3,savedSearches:1,mirrorRecords:48,syncRecords:5,downloadRecords:6};
  assert.equal(validSummary(summary),true);assert.equal(validSnapshot({...item,summary}),true);
  for(const bad of [{...summary,localFavorites:-1},{...summary,mirrorRecords:NaN},{...summary,viewHistory:1.1},{...summary,downloadRecords:Number.MAX_SAFE_INTEGER+1}]){
    assert.equal(validSummary(bad),false);assert.equal(validSnapshot({...item,summary:bad}),false);
  }
  assert.equal(validSnapshot(item),true);
});
test('快照DTO限制标识、时间、摘要、长度和路径；非法／重复／越界不冒称可读快照',()=>{
  assert.equal(validSnapshot(item),true);validateSnapshots({items:[item],incompleteCount:1,unreadableCount:1});
  for(const bad of [{...item,id:'../data'},{...item,createdAt:NaN},{...item,bytes:512*1024*1024+1},{...item,sha256:'secret'},{...item,path:'\0private'},{...item,formatVersion:2}])assert.equal(validSnapshot(bad),false);
  for(const bad of [{items:[item,item],incompleteCount:0,unreadableCount:0},{items:[item],incompleteCount:8,unreadableCount:0},{items:[],incompleteCount:-1,unreadableCount:0}])assert.throws(()=>validateSnapshots(bad));
});
test('快照错误只显示受控文案，未知结果和不可读不表示已创建／可覆盖恢复',()=>{
  assert.equal(snapshotError({code:'snapshot_unknown',message:'private_database'}),text.snapshotUnknown);
  assert.equal(snapshotError({code:'snapshot_corrupt',message:'private_database'}),text.snapshotCorrupt);
  assert.equal(snapshotError({code:'snapshot_capacity'}),text.snapshotCapacity);
  for(const bad of [null,'private_database',{message:'private_database'},{code:'private_database'}])assert.equal(snapshotError(bad),text.snapshotFailed);
});

test('仅数据库副本必须显式声明v2且图片为零，旧含图片v1不变',()=>{
  const databaseOnly={...profile,formatVersion:2,includeImages:false,restoredCount:0,omittedCount:2,imageBytes:0};
  assert.equal(validRecoveryProfile(databaseOnly),true);
  assert.equal(validRecoveryProfile(profile),true);
  for(const bad of [{...databaseOnly,includeImages:undefined},{...databaseOnly,includeImages:true},{...databaseOnly,restoredCount:1,omittedCount:1,imageBytes:512},{...databaseOnly,formatVersion:1},{...databaseOnly,formatVersion:3},{...profile,includeImages:'false'}])assert.equal(validRecoveryProfile(bad),false);
});

test('启动恢复区别未来版本、容量、源变化与临时清理，不泄露原始错误',()=>{
  assert.equal(startupRecoveryError({code:'database_newer',message:'/private'}),text.startupRecoveryNewer);
  assert.equal(startupRecoveryError({code:'storage_busy',message:'/private/thread'}),text.startupRecoveryBusy);
  assert.equal(startupRecoveryError({code:'storage_preflight_limit'}),text.startupRecoveryLimit);
  assert.equal(startupRecoveryError({code:'storage_preflight_changed'}),text.startupRecoveryChanged);
  assert.equal(startupRecoveryError({code:'storage_preflight_cleanup'}),text.startupRecoveryCleanup);
  assert.equal(startupRecoveryError({code:'storage_preflight_journal_scope',message:'/foreign/private-super-journal'}),text.startupRecoveryJournalScope);
  for(const bad of [null,'/private',{message:'/private'},{code:'unknown',message:'/private'}])assert.equal(startupRecoveryError(bad),text.startupRecoveryUnavailable);
});
