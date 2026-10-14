import type { DownloadTask, DownloadRecovery, DownloadActivity } from './contracts';
import { text } from './text.ts';

export function canOpenDownload(task: DownloadTask): boolean { return task.state === 'completed' && !task.needsVerification; }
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
    case 'download_busy': return text.downloadBusy;
    case 'download_directory_denied': return text.downloadDirectoryDenied;
    case 'download_directory_failed': return text.downloadDirectoryFailed;
    case 'download_directory_capacity': return text.downloadDirectoryCapacity;
    case 'platform_unavailable': return text.downloadPlatformUnavailable;
    case 'download_open_failed': return text.downloadOpenFailed;
    case 'download_open_denied': case 'download_legacy': return text.downloadOpenDenied;
    case 'download_integrity': return text.downloadIntegrityFailed;
    case 'download_file': return text.downloadFileFailed;
    case 'download_cleanup': return text.downloadCleanupFailed;
    case 'cancelled': return text.downloadOperationStale;
    default: return text.downloadFailed;
  }
}
