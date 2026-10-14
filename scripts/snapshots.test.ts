import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validSnapshot,validateSnapshots,snapshotError,validSummary,validRehearsal,validPreviewBackup,validPreviewRestore } from '../src/lib/snapshots.ts';
import { text } from '../src/lib/text.ts';
const item={formatVersion:1,id:'snapshot-1791840000000-1',createdAt:1791840000000,schemaVersion:13,bytes:4096,sha256:'a'.repeat(64),path:'/synthetic/database.sqlite3'};
test('含预览恢复演练必须说明未包含任务，结果与下载记录数及清理安全状态一致',()=>{
  const receipt={id:item.id,databaseSha256:item.sha256,restoredCount:1,omittedCount:2,bytes:512,summary:{localFavorites:1,searchHistory:0,viewHistory:0,savedSearches:0,mirrorRecords:0,syncRecords:0,downloadRecords:3},sessionsRevoked:true,workPaused:true,temporaryCopyRemoved:true};
  assert.equal(validPreviewRestore(receipt,item),true);
  for(const bad of [{...receipt,restoredCount:2},{...receipt,omittedCount:0},{...receipt,sessionsRevoked:false},{...receipt,workPaused:false},{...receipt,temporaryCopyRemoved:false},{...receipt,databaseSha256:'b'.repeat(64)},{...receipt,summary:{...receipt.summary,downloadRecords:2}}])assert.equal(validPreviewRestore(bad,item),false);
});
test('预览备份限定数量／总字节且绑定数据库快照，不隐去未包含的任务',()=>{
  const receipt={id:item.id,databaseSha256:item.sha256,includedCount:2,omittedCount:3,bytes:2048,path:'/synthetic/preview-backup'};
  assert.equal(validPreviewBackup(receipt,item),true);
  assert.equal(validPreviewBackup({...receipt,includedCount:0,bytes:0},item),true);
  for(const bad of [{...receipt,id:'snapshot-1-0'},{...receipt,databaseSha256:'b'.repeat(64)},{...receipt,includedCount:1001},{...receipt,omittedCount:999},{...receipt,bytes:0},{...receipt,bytes:128*1024*1024+1},{...receipt,bytes:NaN},{...receipt,path:'\0private'},{...receipt,includedCount:0}])assert.equal(validPreviewBackup(bad,item),false);
  assert.equal(snapshotError({code:'snapshot_backup_missing',message:'private'}),text.snapshotBackupMissing);
  assert.equal(snapshotError({code:'snapshot_backup_exists'}),text.snapshotBackupExists);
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
  for(const bad of [{...item,id:'../data'},{...item,createdAt:NaN},{...item,bytes:64*1024*1024+1},{...item,sha256:'secret'},{...item,path:'\0private'},{...item,formatVersion:2}])assert.equal(validSnapshot(bad),false);
  for(const bad of [{items:[item,item],incompleteCount:0,unreadableCount:0},{items:[item],incompleteCount:8,unreadableCount:0},{items:[],incompleteCount:-1,unreadableCount:0}])assert.throws(()=>validateSnapshots(bad));
});
test('快照错误只显示受控文案，未知结果和不可读不表示已创建／可覆盖恢复',()=>{
  assert.equal(snapshotError({code:'snapshot_unknown',message:'private_database'}),text.snapshotUnknown);
  assert.equal(snapshotError({code:'snapshot_corrupt',message:'private_database'}),text.snapshotCorrupt);
  assert.equal(snapshotError({code:'snapshot_capacity'}),text.snapshotCapacity);
  for(const bad of [null,'private_database',{message:'private_database'},{code:'private_database'}])assert.equal(snapshotError(bad),text.snapshotFailed);
});
