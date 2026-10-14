import type { DatabaseSnapshot, DatabaseSnapshots, SnapshotSummary, SnapshotRehearsal, SnapshotPreviewBackup, SnapshotPreviewRestore } from './contracts';
import { text } from './text.ts';

export function validSnapshot(item: DatabaseSnapshot): boolean {
  return typeof item.id==='string' && /^snapshot-\d{1,16}-\d{1,20}$/.test(item.id)
    && item.formatVersion===1 && Number.isSafeInteger(item.createdAt) && item.createdAt>0 && item.createdAt<=8_640_000_000_000_000
    && Number.isSafeInteger(item.schemaVersion) && item.schemaVersion>0 && item.schemaVersion<=1000
    && Number.isSafeInteger(item.bytes) && item.bytes>0 && item.bytes<=64*1024*1024
    && typeof item.sha256==='string' && /^[0-9a-f]{64}$/.test(item.sha256)
    && typeof item.path==='string' && item.path.length>0 && item.path.length<=4096 && !item.path.includes('\0')
    && (item.summary===undefined || validSummary(item.summary));
}
export function validSummary(summary:SnapshotSummary):boolean {
  return typeof summary==='object'&&summary!==null&&['localFavorites','searchHistory','viewHistory','savedSearches','mirrorRecords','syncRecords','downloadRecords'].every(key=>{
    const value=summary[key as keyof SnapshotSummary];return Number.isSafeInteger(value)&&value>=0;
  });
}
export function validRehearsal(result:SnapshotRehearsal,item:DatabaseSnapshot):boolean {
  return result.id===item.id && result.sha256===item.sha256 && result.sourceSchemaVersion===item.schemaVersion
    && Number.isSafeInteger(result.restoredSchemaVersion) && result.restoredSchemaVersion>=item.schemaVersion && result.restoredSchemaVersion<=1000
    && validSummary(result.summary) && result.sessionsRevoked===true && result.workPaused===true && result.temporaryCopyRemoved===true;
}
export function validPreviewBackup(result:SnapshotPreviewBackup,item:DatabaseSnapshot):boolean {
  return result.id===item.id&&result.databaseSha256===item.sha256
    && [result.includedCount,result.omittedCount].every(value=>Number.isSafeInteger(value)&&value>=0&&value<=1000)
    && result.includedCount+result.omittedCount<=1000
    && Number.isSafeInteger(result.bytes)&&result.bytes>=0&&result.bytes<=128*1024*1024
    && (result.includedCount===0?result.bytes===0:result.bytes>0&&result.bytes<=result.includedCount*512*1024)
    && typeof result.path==='string'&&result.path.length>0&&result.path.length<=4096&&!result.path.includes('\0');
}
export function validPreviewRestore(result:SnapshotPreviewRestore,item:DatabaseSnapshot):boolean {
  return validPreviewBackup({id:result.id,databaseSha256:result.databaseSha256,includedCount:result.restoredCount,omittedCount:result.omittedCount,bytes:result.bytes,path:'temporary-copy'},item)
    && validSummary(result.summary)&&result.summary.downloadRecords===result.restoredCount+result.omittedCount
    && result.sessionsRevoked===true&&result.workPaused===true&&result.temporaryCopyRemoved===true;
}
export function validateSnapshots(result: DatabaseSnapshots): void {
  if (!Array.isArray(result.items) || result.items.some(item=>!validSnapshot(item))
    || new Set(result.items.map(item=>item.id)).size!==result.items.length
    || [result.incompleteCount,result.unreadableCount].some(value=>!Number.isSafeInteger(value)||value<0||value>8)
    || result.items.length+result.incompleteCount+result.unreadableCount>8) throw new Error('snapshot_contract');
}
export function snapshotError(cause: unknown): string {
  const code=typeof cause==='object'&&cause!==null&&'code' in cause ? cause.code : '';
  switch(code) {
    case 'snapshot_busy':case 'busy':return text.snapshotBusy;
    case 'snapshot_capacity':return text.snapshotCapacity;
    case 'snapshot_limit':return text.snapshotLimit;
    case 'snapshot_corrupt':return text.snapshotCorrupt;
    case 'snapshot_path':return text.snapshotPath;
    case 'snapshot_unknown':return text.snapshotUnknown;
    case 'snapshot_rehearsal_failed':return text.snapshotRehearsalFailed;
    case 'snapshot_rehearsal_cleanup':return text.snapshotRehearsalCleanup;
    case 'snapshot_backup_exists':return text.snapshotBackupExists;
    case 'snapshot_backup_limit':return text.snapshotBackupLimit;
    case 'snapshot_backup_legacy':return text.snapshotBackupLegacy;
    case 'snapshot_backup_missing':return text.snapshotBackupMissing;
    case 'snapshot_backup_corrupt':return text.snapshotBackupCorrupt;
    case 'snapshot_backup_cleanup':return text.snapshotBackupCleanup;
    case 'snapshot_backup_file':return text.snapshotBackupFailed;
    case 'download_open_failed':return text.snapshotOpenFailed;
    default:return text.snapshotFailed;
  }
}
