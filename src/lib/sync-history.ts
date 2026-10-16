import type { SyncHistoryPage, SyncState, SyncInspection } from './contracts';
import { text } from './text.ts';

const labels: Record<SyncState, string> = {
  pending: text.syncPending, submitting: text.syncSubmitting, unknown: text.syncUnknown,
  confirmed: text.syncConfirmed, failed: text.syncFailed, conflict: text.syncConflict, paused: text.syncPaused,
};
export function syncStateLabel(state: SyncState): string { return labels[state] ?? text.syncHistoryUnavailable; }
export function canInspectSync(state: SyncState): boolean { return state === 'pending' || state === 'paused' || state === 'unknown'; }
export function syncInspectionLabel(outcome: SyncInspection['outcome']): string {
  return { confirmed: text.syncInspectConfirmed, conflict: text.syncInspectConflict, unknown: text.syncInspectUnknown, retryRequired: text.syncInspectRetryRequired }[outcome] ?? text.syncInspectUnknown;
}
export function syncHistoryError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  if (code === 'cancelled') return text.syncReviewExpired;
  if (code === 'login_required') return text.accountReadLoginRequired;
  if (code === 'sync_busy' || code === 'collection_busy') return text.accountBusy;
  return text.syncHistoryUnavailable;
}

/** 每个组件实例只接受最新请求；关闭、切筛选及清理使旧响应失效。 */
export class SyncHistoryRequests {
  private revision = 0;
  private disposed = false;
  begin(): number { return ++this.revision; }
  current(request: number): boolean { return !this.disposed && request === this.revision; }
  dispose(): void { this.disposed = true; ++this.revision; }
  accept(request: number, session: number, confirmedOnly: boolean, result: SyncHistoryPage): boolean {
    if (!this.current(request) || result.sessionGeneration !== session) return false;
    const validId = (id: number) => Number.isSafeInteger(id) && id > 0;
    const items = result.page.items;
    if (items.length > 24 || items.some((item, i) => !validId(item.operationId) || !validId(item.postId)
      || !Number.isSafeInteger(item.revision) || item.revision < 0 || !Object.hasOwn(labels, item.state)
      || !Number.isSafeInteger(item.targetVote) || (item.baseVote !== null && !Number.isSafeInteger(item.baseVote))
      || (i > 0 && item.operationId <= items[i - 1].operationId)
      || (confirmedOnly && item.state !== 'confirmed'))
      || (result.page.nextAfter !== null && (!validId(result.page.nextAfter) || items.length !== 24 || result.page.nextAfter !== items.at(-1)?.operationId))
      || (result.reviewId !== null && (!validId(result.reviewId) || !confirmedOnly || items.length === 0))
      || (confirmedOnly && items.length > 0 && result.reviewId === null)) throw new Error('sync_history_contract');
    return true;
  }
}
