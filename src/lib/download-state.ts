import type { LocalInteger, DownloadTask, DownloadPage, DownloadRecovery, DownloadActivity, DownloadHistoryReview } from './contracts';
import { sitePolicy } from './capabilities.ts';
import { text } from './text.ts';
import { isLocalId, isLocalInteger } from './local-integer.ts';

const positiveInteger=(value:unknown):value is number=>typeof value==='number'&&Number.isSafeInteger(value)&&value>0;
const nonnegativeInteger=(value:unknown):value is number=>typeof value==='number'&&Number.isSafeInteger(value)&&value>=0;
const record=(value:unknown):value is Record<string,unknown>=>typeof value==='object'&&value!==null&&!Array.isArray(value);
export function sameDownloadTaskId(left: LocalInteger, right: LocalInteger): boolean {
  return isLocalId(left) && isLocalId(right) && BigInt(left) === BigInt(right);
}
/** 严格小于游标以无损整数加一；最大SQLite ID从最新页定位，禁止溢出。 */
export function downloadTaskBefore(taskId: LocalInteger | null): LocalInteger | null {
  if (!isLocalId(taskId) || BigInt(taskId) === (1n << 63n) - 1n) return null;
  const next = BigInt(taskId) + 1n;
  return next <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(next) : String(next);
}
/** 仅提取当前POSIX保存路径的显示名；反斜杠是合法文件名字符，原路径保留给操作和展开显示。 */
export function downloadFileName(destination: string): string {
  return destination.slice(destination.lastIndexOf('/') + 1) || destination;
}
export function formatDownloadBytes(bytes: number): string {
  if (!Number.isSafeInteger(bytes) || bytes < 0) return '—';
  if (bytes < 1024) return `${bytes} B`;
  const divisor = bytes < 1024 * 1024 ? 1024 : 1024 * 1024;
  return `${Number((bytes / divisor).toFixed(1))} ${divisor === 1024 ? 'KiB' : 'MiB'}`;
}
function validDownloadTask(value:unknown):value is DownloadTask {
  return record(value)&&isLocalId(value.taskId)&&positiveInteger(value.postId)&&isLocalInteger(value.revision)&&BigInt(value.revision)>=0n
    && (value.site==='yandere'||value.site==='konachan')&&typeof value.destination==='string'&&!!value.destination&&!value.destination.includes('\0')
    && (value.variant==='preview'||value.variant==='sample'||value.variant==='jpeg'||value.variant==='original')
    && (value.format==='jpeg'||value.format==='png')
    && (value.state==='pending'||value.state==='transferring'||value.state==='paused'||value.state==='completed'||value.state==='failed')
    && nonnegativeInteger(value.expectedBytes)&&nonnegativeInteger(value.committedBytes)
    && (value.sha256===null||typeof value.sha256==='string'&&/^[0-9a-f]{64}$/.test(value.sha256))
    && (value.width===null||positiveInteger(value.width)&&value.width<=4_294_967_295)
    && (value.height===null||positiveInteger(value.height)&&value.height<=4_294_967_295)
    && typeof value.needsVerification==='boolean'&&(value.errorCode===null||typeof value.errorCode==='string');
}
/** 保存成功回执必须是本次图片及版本的完整任务，不接受其他任务或舍入ID。 */
export function validDownloadSubmission(value: unknown, expected: Pick<DownloadTask,'site'|'postId'|'variant'>): value is DownloadTask {
  return validDownloadTask(value) && value.site===expected.site && value.postId===expected.postId && value.variant===expected.variant;
}
export function downloadSubmissionError(cause: unknown): { message: string; unknown: boolean } {
  const code=typeof cause==='object'&&cause!==null&&'code' in cause?cause.code:'';
  if(code==='resource_denied'||code==='invalid_input')return {message:text.downloadSaveDenied,unknown:false};
  if(['download_busy','download_capacity','download_unresolved','download_directory_denied','download_directory_cancelled','download_directory_failed','download_directory_path','download_directory_capacity','platform_unavailable'].includes(String(code)))
    return {message:downloadError(cause),unknown:false};
  return {message:text.downloadSaveUnconfirmed,unknown:true};
}
/** 接受当前窗口的完整有界回执后才启用操作；不能把64位舍入值当作任务身份。 */
export function validDownloadPage(value:unknown,before:LocalInteger|null):value is DownloadPage {
  if (before!==null&&!isLocalId(before)||!record(value)||!Array.isArray(value.items)||value.items.length>24) return false;
  const items=value.items;
  if (!items.every(validDownloadTask)||items.some((item,index)=>before!==null&&BigInt(item.taskId)>=BigInt(before)
    || index>0&&BigInt(item.taskId)>=BigInt(items[index-1].taskId))) return false;
  return value.nextBefore===null||isLocalId(value.nextBefore)&&items.length>0&&sameDownloadTaskId(value.nextBefore,items.at(-1)?.taskId??0);
}

function downloadByteLimit(task: DownloadTask): number {
  if (task.variant === 'preview') return task.format === 'jpeg' ? 512 * 1024 : 0;
  if (!sitePolicy(task.site).images) return 0;
  if (task.variant === 'original' && ['jpeg', 'png'].includes(task.format)) return 100 * 1024 * 1024;
  if (task.variant === 'jpeg' && task.format === 'jpeg') return 20 * 1024 * 1024;
  return ['sample'].includes(task.variant) && task.format === 'jpeg' ? 8 * 1024 * 1024 : 0;
}
export function canOpenDownload(task: DownloadTask): boolean { return task.state === 'completed' && !task.needsVerification; }
export function canClearDownloadHistory(task: DownloadTask): boolean {
  return canOpenDownload(task) && task.errorCode === null
    && isLocalId(task.taskId)
    && isLocalInteger(task.revision) && BigInt(task.revision) >= 0n
    && Number.isSafeInteger(task.expectedBytes) && task.expectedBytes > 0 && task.expectedBytes <= downloadByteLimit(task)
    && task.committedBytes === task.expectedBytes && typeof task.sha256 === 'string' && /^[0-9a-f]{64}$/.test(task.sha256)
    && task.width !== null && task.height !== null && Number.isSafeInteger(task.width) && task.width > 0
    && Number.isSafeInteger(task.height) && task.height > 0;
}
export function validDownloadHistoryReview(review: DownloadHistoryReview): boolean {
  return Array.isArray(review.items) && review.items.length <= 24
    && (review.items.length === 0 ? review.reviewId === null
      : typeof review.reviewId === 'string' && review.reviewId.length > 0 && review.reviewId.length <= 128)
    && review.items.every(canClearDownloadHistory)
    && new Set(review.items.map(task => String(task.taskId))).size === review.items.length;
}
export function canRetryDownload(task: DownloadTask): boolean {
  return sitePolicy(task.site).images && task.state === 'paused' && ['preview', 'sample', 'jpeg', 'original'].includes(task.variant)
    && ['jpeg','png'].includes(task.format) && (task.format !== 'png' || task.variant === 'original');
}
export function retryFileMissing(task: DownloadTask): boolean {
  return canRetryDownload(task) && !task.needsVerification && task.errorCode === 'file_missing';
}
/** 重试前的只读核验必须属于原任务；缺文件回执不能借给另一条记录。 */
export function retryVerification(task: DownloadTask, value: unknown): 'missing' | 'unavailable' | 'invalid' {
  if (!isLocalId(task.taskId) || !Number.isSafeInteger(task.postId) || task.postId <= 0
    || !isLocalInteger(task.revision) || BigInt(task.revision) < 0n || typeof task.destination !== 'string' || !task.destination || task.destination.includes('\0')
    || typeof value !== 'object' || value === null
    || !('taskId' in value) || !isLocalId(value.taskId) || !sameDownloadTaskId(value.taskId,task.taskId) || !('site' in value) || value.site !== task.site
    || !('postId' in value) || value.postId !== task.postId || !('variant' in value) || value.variant !== task.variant
    || !('format' in value) || value.format !== task.format || !('destination' in value) || value.destination !== task.destination
    || !('revision' in value) || !isLocalInteger(value.revision) || BigInt(value.revision) < BigInt(task.revision)
    || !('state' in value) || !('needsVerification' in value) || typeof value.needsVerification !== 'boolean'
    || !('errorCode' in value) || value.errorCode !== null && typeof value.errorCode !== 'string') return 'invalid';
  const state=value.state;
  if (state!=='pending' && state!=='transferring' && state!=='paused' && state!=='completed' && state!=='failed') return 'invalid';
  return retryFileMissing({...task,state,needsVerification:value.needsVerification,errorCode:value.errorCode}) ? 'missing' : 'unavailable';
}
export function activityFor(task: DownloadTask, activity: DownloadActivity[]): DownloadActivity | null {
  const limit = downloadByteLimit(task);
  if (limit === 0) return null;
  if (!isLocalId(task.taskId) || task.state !== 'transferring' || activity.length > 2 || new Set(activity.map(item => String(item.taskId))).size !== activity.length) return null;
  const item = activity.find(item => sameDownloadTaskId(item.taskId,task.taskId));
  if (!item || !['waiting','reading','validating','writing','committing'].includes(item.phase)
    || typeof item.cancelRequested !== 'boolean'
    || !isLocalId(item.taskId)
    || [item.receivedBytes, item.writtenBytes].some(n => !Number.isSafeInteger(n) || n < 0 || n > limit)
    || (item.totalBytes !== null && (!Number.isSafeInteger(item.totalBytes) || item.totalBytes <= 0 || item.totalBytes > limit || item.receivedBytes > item.totalBytes))
    || item.writtenBytes > item.receivedBytes) return null;
  return item;
}
export function downloadPhaseLabel(item: DownloadActivity): string {
  if (item.cancelRequested) return text.downloadCancelling;
  return {waiting:text.downloadWaiting,reading:text.downloadReading,validating:text.downloadValidating,writing:text.downloadWriting,committing:text.downloadCommitting}[item.phase];
}
export function activityDescription(item: DownloadActivity): string {
  const label = downloadPhaseLabel(item);
  if (item.cancelRequested) return label;
  const bytes = item.totalBytes === null ? `${item.receivedBytes} B` : `${item.receivedBytes} / ${item.totalBytes} B`;
  switch (item.phase) {
    case 'waiting': case 'validating': case 'committing': return label;
    case 'reading': return `${label} · ${bytes}`;
    case 'writing': return `${label} · ${item.writtenBytes} / ${item.totalBytes ?? item.receivedBytes} B`;
  }
}
export function recoverySummary(status: DownloadRecovery | null): string {
  if (!status || typeof status.running !== 'boolean' || typeof status.incomplete !== 'boolean'
    || [status.checked, status.verified, status.missing, status.failed, status.skipped].some(value => !Number.isSafeInteger(value) || value < 0 || value > 1000)
    || status.verified + status.missing + status.failed !== status.checked) return text.downloadRecoveryUnavailable;
  return `${status.running ? text.downloadRecoveryRunning : status.incomplete ? text.downloadRecoveryIncomplete : text.downloadRecoveryFinished} · ${text.downloadRecoveryVerified} ${status.verified} · ${text.downloadRecoveryMissing} ${status.missing} · ${text.downloadRecoveryFailed} ${status.failed} · ${text.downloadRecoverySkipped} ${status.skipped}`;
}
export function downloadStatus(task: DownloadTask): string {
  if (task.state === 'transferring') return text.downloadRunning;
  if (task.needsVerification) return text.downloadUnknown;
  if (task.state === 'completed') return text.downloadCompleted;
  if (task.errorCode === 'file_missing') return text.downloadAbsent;
  if (task.errorCode === 'cancelled') return text.downloadCancelled;
  if (task.state === 'pending') return text.downloadPending;
  if (task.state === 'failed') return text.downloadFailed;
  if (task.errorCode && task.errorCode !== 'interrupted') return text.downloadFailed;
  return text.downloadPaused;
}
function downloadAccessHint(code: unknown): string | null {
  switch (code) {
    case 'challenge': return text.downloadChallengeHint;
    case 'access_restricted': return text.downloadRestrictedHint;
    case 'rate_limited': return text.downloadRateLimitedHint;
    default: return null;
  }
}
export function downloadError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  const accessHint = downloadAccessHint(code);
  if (accessHint) return accessHint;
  switch (code) {
    case 'download_filename': return text.downloadFilenameInvalid;
    case 'download_history_stale': return text.downloadHistoryStale;
    case 'download_list_invalid': return text.downloadListInvalid;
    case 'download_retry_unavailable': return text.downloadRetryUnavailable;
    case 'download_format_changed': return text.downloadFormatChanged;
    case 'download_unresolved': return text.downloadUnresolved;
    case 'download_capacity': return text.downloadCapacity;
    case 'post_unavailable': return text.reopenFailed;
    case 'download_busy': return text.downloadBusy;
    case 'download_directory_cancelled': return text.downloadDirectoryCancelled;
    case 'download_directory_denied': return text.downloadDirectoryDenied;
    case 'download_directory_path': return text.downloadDirectoryPathInvalid;
    case 'download_directory_failed': return text.downloadDirectoryFailed;
    case 'download_directory_capacity': return text.downloadDirectoryCapacity;
    case 'platform_unavailable': return text.downloadPlatformUnavailable;
    case 'download_open_failed': return text.downloadOpenFailed;
    case 'download_open_denied': case 'download_legacy': return text.downloadOpenDenied;
    case 'download_integrity': return text.downloadIntegrityFailed;
    case 'download_file': return text.downloadFileFailed;
    case 'download_permission': return text.downloadPermissionFailed;
    case 'download_space': return text.downloadSpaceFailed;
    case 'download_cleanup': return text.downloadCleanupFailed;
    case 'cancelled': return text.downloadOperationStale;
    default: return text.downloadFailed;
  }
}
export function downloadHistoryError(cause: unknown, stage: 'review' | 'clear'): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  return code === 'download_history_stale' ? text.downloadHistoryStale : code === 'download_busy' ? text.downloadHistoryBusy
    : stage === 'review' ? text.downloadHistoryReadFailed : text.downloadHistoryClearFailed;
}
export function downloadFailureHint(task: DownloadTask): string {
  const accessHint = downloadAccessHint(task.errorCode);
  if (accessHint) return accessHint;
  switch (task.errorCode) {
    case 'download_permission': return text.downloadPermissionFailed;
    case 'download_space': return text.downloadSpaceFailed;
    case 'download_exists': return text.downloadExists;
    case 'file_missing': return text.downloadMissingHint;
    case 'cancelled': return text.downloadCancelledHint;
    case 'interrupted': return text.downloadInterruptedHint;
    default: return text.downloadFailureHint;
  }
}
