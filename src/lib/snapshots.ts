import type { DatabaseSnapshot, DatabaseSnapshots, SnapshotManifest, SnapshotSummary, SnapshotRehearsal, SnapshotPreviewBackup, SnapshotPreviewRestore, RecoveryProfile, RecoveryProfileManifest, RecoveryProfiles } from './contracts';
import { text } from './text.ts';

export function validSnapshot(item: DatabaseSnapshot): boolean {
  return typeof item.id==='string' && /^snapshot-\d{1,16}-\d{1,20}$/.test(item.id)
    && item.formatVersion===1 && Number.isSafeInteger(item.createdAt) && item.createdAt>0 && item.createdAt<=8_640_000_000_000_000
    && Number.isSafeInteger(item.schemaVersion) && item.schemaVersion>0 && item.schemaVersion<=1000
    && Number.isSafeInteger(item.bytes) && item.bytes>0 && item.bytes<=512*1024*1024
    && typeof item.sha256==='string' && /^[0-9a-f]{64}$/.test(item.sha256)
    && typeof item.path==='string' && item.path.length>0 && item.path.length<=4096 && !item.path.includes('\0')
    && (item.summary===undefined || validSummary(item.summary));
}
export function snapshotManifest(item:DatabaseSnapshot):SnapshotManifest {
  return {formatVersion:item.formatVersion,id:item.id,createdAt:item.createdAt,schemaVersion:item.schemaVersion,bytes:item.bytes,sha256:item.sha256};
}
export function validSummary(summary:SnapshotSummary):boolean {
  return typeof summary==='object'&&summary!==null&&['localFavorites','searchHistory','viewHistory','savedSearches','mirrorRecords','syncRecords','downloadRecords'].every(key=>{
    const value=summary[key as keyof SnapshotSummary];return Number.isSafeInteger(value)&&value>=0;
  });
}
export function validRecoveryProfile(profile:RecoveryProfile):boolean {
  return typeof profile==='object'&&profile!==null&&[1,2].includes(profile.formatVersion)
    && (profile.formatVersion===2?profile.includeImages===false:profile.includeImages!==false)
    && typeof profile.id==='string'&&/^recovered-\d{1,16}-\d{1,20}$/.test(profile.id)
    && typeof profile.sourceId==='string'&&/^snapshot-\d{1,16}-\d{1,20}$/.test(profile.sourceId)
    && [profile.sourceSha256,profile.databaseSha256].every(value=>typeof value==='string'&&/^[0-9a-f]{64}$/.test(value))
    && Number.isSafeInteger(profile.createdAt)&&profile.createdAt>0&&profile.createdAt<=8_640_000_000_000_000
    && typeof profile.appIdentifier==='string'&&/^[A-Za-z0-9_.-]{1,128}$/.test(profile.appIdentifier)&&!['.','..'].includes(profile.appIdentifier)
    && Number.isSafeInteger(profile.schemaVersion)&&profile.schemaVersion>0&&profile.schemaVersion<=1000
    && Number.isSafeInteger(profile.databaseBytes)&&profile.databaseBytes>0&&profile.databaseBytes<=512*1024*1024
    && [profile.restoredCount,profile.omittedCount].every(value=>Number.isSafeInteger(value)&&value>=0&&value<=1000)
    && profile.restoredCount+profile.omittedCount<=1000&&validSummary(profile.summary)&&profile.restoredCount+profile.omittedCount===profile.summary.downloadRecords
    && Number.isSafeInteger(profile.imageBytes)&&profile.imageBytes>=0&&profile.imageBytes<=128*1024*1024&&(profile.restoredCount===0?profile.imageBytes===0:profile.imageBytes>0)
    && profile.sessionsRevoked===true&&profile.workPaused===true
    && (profile.includeImages===undefined||typeof profile.includeImages==='boolean')
    && (profile.includeImages!==false||(profile.restoredCount===0&&profile.imageBytes===0))
    && typeof profile.path==='string'&&profile.path.length>0&&profile.path.length<=4096&&!profile.path.includes('\0');
}
export function validateRecoveryProfiles(result:RecoveryProfiles):void {
  if(typeof result!=='object'||result===null||!Array.isArray(result.items)||result.items.length>16||!result.items.every(validRecoveryProfile)
    ||new Set(result.items.map(item=>item.id)).size!==result.items.length
    ||![result.incompleteCount,result.unreadableCount].every(value=>Number.isSafeInteger(value)&&value>=0&&value<=16)
    ||result.items.length+result.incompleteCount+result.unreadableCount>16) throw new Error('recovery_profile_contract');
}
/** 绑定列表中选中的完整创建基线；IPC不接收副本路径。 */
export function recoveryProfileManifest(profile:RecoveryProfile):RecoveryProfileManifest {
  return {formatVersion:profile.formatVersion,id:profile.id,sourceId:profile.sourceId,sourceSha256:profile.sourceSha256,
    createdAt:profile.createdAt,appIdentifier:profile.appIdentifier,schemaVersion:profile.schemaVersion,
    databaseBytes:profile.databaseBytes,databaseSha256:profile.databaseSha256,restoredCount:profile.restoredCount,
    omittedCount:profile.omittedCount,imageBytes:profile.imageBytes,includeImages:profile.includeImages??true,
    sessionsRevoked:profile.sessionsRevoked,workPaused:profile.workPaused,summary:{
      localFavorites:profile.summary.localFavorites,searchHistory:profile.summary.searchHistory,viewHistory:profile.summary.viewHistory,
      savedSearches:profile.summary.savedSearches,mirrorRecords:profile.summary.mirrorRecords,syncRecords:profile.summary.syncRecords,downloadRecords:profile.summary.downloadRecords}};
}
export function sameRecoveryProfile(result:RecoveryProfile,expected:RecoveryProfile):boolean {
  return validRecoveryProfile(result)&&result.path===expected.path
    && JSON.stringify(recoveryProfileManifest(result))===JSON.stringify(recoveryProfileManifest(expected));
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
    // 回执可包含Sample／专用JPEG／原文件；逐项变体预算由Rust验证，总量仍至多128MiB。
    && (result.includedCount===0?result.bytes===0:result.bytes>0&&result.bytes<=result.includedCount*100*1024*1024)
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
    case 'snapshot_changed':return text.snapshotChanged;
    case 'snapshot_path':return text.snapshotPath;
    case 'snapshot_unknown':return text.snapshotUnknown;
    case 'snapshot_rehearsal_failed':return text.snapshotRehearsalFailed;
    case 'snapshot_rehearsal_cleanup':return text.snapshotRehearsalCleanup;
    case 'snapshot_backup_exists':return text.snapshotBackupExists;
    case 'snapshot_backup_limit':return text.snapshotBackupLimit;
    case 'snapshot_backup_legacy':return text.snapshotBackupLegacy;
    case 'snapshot_backup_directory_denied':return text.snapshotBackupDirectoryDenied;
    case 'snapshot_backup_missing':return text.snapshotBackupMissing;
    case 'snapshot_backup_corrupt':return text.snapshotBackupCorrupt;
    case 'snapshot_backup_cleanup':return text.snapshotBackupCleanup;
    case 'snapshot_backup_file':return text.snapshotBackupFailed;
    case 'recovery_profile_limit':return text.recoveryCapacity;
    case 'recovery_profile_busy':return text.recoveryBusy;
    case 'recovery_profile_platform':return text.recoveryPlatform;
    case 'recovery_profile_launch':return text.recoveryLaunchFailed;
    case 'recovery_profile_path':case 'recovery_profile_file':case 'recovery_profile_changed':return text.recoveryFailed;
    case 'download_open_failed':return text.snapshotOpenFailed;
    default:return text.snapshotFailed;
  }
}

export function startupRecoveryError(cause:unknown):string {
  const code=typeof cause==='object'&&cause!==null&&'code' in cause?cause.code:'';
  switch(code) {
    case 'recovery_selection_file':case 'recovery_selection_path':case 'recovery_selection_changed':case 'recovery_selection_busy':case 'snapshot_file':case 'snapshot_path':case 'recovery_profile_busy':case 'recovery_profile_file':case 'recovery_profile_path':case 'recovery_profile_changed':return text.selectionStartup;
    case 'database_newer':return text.startupRecoveryNewer;
    case 'storage_busy':return text.startupRecoveryBusy;
    case 'storage_preflight_limit':return text.startupRecoveryLimit;
    case 'storage_preflight_changed':return text.startupRecoveryChanged;
    case 'storage_preflight_cleanup':return text.startupRecoveryCleanup;
    case 'storage_preflight_journal_scope':return text.startupRecoveryJournalScope;
    default:return text.startupRecoveryUnavailable;
  }
}
