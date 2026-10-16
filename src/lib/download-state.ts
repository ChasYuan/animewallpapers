import type { DownloadTask, DownloadRecovery, DownloadActivity, DownloadHistoryReview } from './contracts';
import { text } from './text.ts';

export function canOpenDownload(task: DownloadTask): boolean { return task.state === 'completed' && !task.needsVerification; }
export function canClearDownloadHistory(task: DownloadTask): boolean {
  return canOpenDownload(task) && task.errorCode === null
    && Number.isSafeInteger(task.taskId) && task.taskId > 0
    && Number.isSafeInteger(task.revision) && task.revision >= 0
    && Number.isSafeInteger(task.expectedBytes) && task.expectedBytes > 0 && task.expectedBytes <= 8 * 1024 * 1024
    && task.committedBytes === task.expectedBytes && typeof task.sha256 === 'string' && /^[0-9a-f]{64}$/.test(task.sha256)
    && task.width !== null && task.height !== null && Number.isSafeInteger(task.width) && task.width > 0
    && Number.isSafeInteger(task.height) && task.height > 0;
}
export function validDownloadHistoryReview(review: DownloadHistoryReview): boolean {
  return Array.isArray(review.items) && review.items.length <= 24
    && (review.items.length === 0 ? review.reviewId === null
      : typeof review.reviewId === 'string' && review.reviewId.length > 0 && review.reviewId.length <= 128)
    && review.items.every(canClearDownloadHistory)
    && new Set(review.items.map(task => task.taskId)).size === review.items.length;
}
export function canRetryDownload(task: DownloadTask): boolean {
  return task.site === 'yandere' && task.state === 'paused' && ['preview', 'sample', 'jpeg', 'original'].includes(task.variant)
    && ['jpeg','png'].includes(task.format) && (task.format !== 'png' || task.variant === 'original');
}
export function retryFileMissing(task: DownloadTask): boolean {
  return canRetryDownload(task) && !task.needsVerification && task.errorCode === 'file_missing';
}
export function activityFor(task: DownloadTask, activity: DownloadActivity[]): DownloadActivity | null {
  if (task.state !== 'transferring' || activity.length > 2 || new Set(activity.map(item => item.taskId)).size !== activity.length) return null;
  const item = activity.find(item => item.taskId === task.taskId);
  if (!item || !['waiting','reading','validating','writing','committing'].includes(item.phase)
    || typeof item.cancelRequested !== 'boolean'
    || !Number.isSafeInteger(item.taskId) || item.taskId <= 0
    || [item.receivedBytes, item.writtenBytes].some(n => !Number.isSafeInteger(n) || n < 0 || n > 8 * 1024 * 1024)
    || (item.totalBytes !== null && (!Number.isSafeInteger(item.totalBytes) || item.totalBytes <= 0 || item.totalBytes > 8 * 1024 * 1024 || item.receivedBytes > item.totalBytes))
    || item.writtenBytes > item.receivedBytes) return null;
  return item;
}
export function activityDescription(item: DownloadActivity): string {
  if (item.cancelRequested) return text.downloadCancelling;
  const bytes = item.totalBytes === null ? `${item.receivedBytes} B` : `${item.receivedBytes} / ${item.totalBytes} B`;
  switch (item.phase) {
    case 'waiting': return text.downloadWaiting;
    case 'reading': return `${text.downloadReading} · ${bytes}`;
    case 'validating': return `${text.downloadValidating} · ${bytes}`;
    case 'writing': return `${text.downloadWriting} · ${item.writtenBytes} / ${item.totalBytes ?? item.receivedBytes} B`;
    case 'committing': return text.downloadCommitting;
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
  if (task.errorCode && task.errorCode !== 'interrupted') return text.downloadFailed;
  return text.downloadPaused;
}
export function downloadError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'download_history_stale': return text.downloadHistoryStale;
    case 'download_retry_unavailable': return text.downloadRetryUnavailable;
    case 'download_format_changed': return text.downloadFormatChanged;
    case 'download_unresolved': return text.downloadUnresolved;
    case 'download_capacity': return text.downloadCapacity;
    case 'post_unavailable': return text.reopenFailed;
    case 'download_busy': return text.downloadBusy;
    case 'download_directory_denied': return text.downloadDirectoryDenied;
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
