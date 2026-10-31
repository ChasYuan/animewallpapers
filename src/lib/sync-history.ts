import type { LocalInteger, SyncHistoryPage, SyncState, SyncInspection } from './contracts';
import { text } from './text.ts';
import { isLocalId, isLocalInteger } from './local-integer.ts';

const labels: Record<SyncState, string> = {
  pending: text.syncPending, submitting: text.syncSubmitting, unknown: text.syncUnknown,
  confirmed: text.syncConfirmed, failed: text.syncFailed, conflict: text.syncConflict, paused: text.syncPaused,
};
export function syncStateLabel(state: SyncState): string { return labels[state] ?? text.syncHistoryUnavailable; }
export function canInspectSync(state: SyncState): boolean { return state === 'pending' || state === 'paused' || state === 'unknown' || state === 'conflict'; }
export function isUnresolvedSync(state: SyncState): boolean { return canInspectSync(state) || state === 'submitting'; }
export function sameSyncOperationId(left: LocalInteger, right: LocalInteger): boolean {
  return isLocalId(left) && isLocalId(right) && BigInt(left) === BigInt(right);
}
export function syncHistoryAnchor(operationId: unknown): { operationId: LocalInteger; after: LocalInteger | null } | null {
  if (!isLocalId(operationId)) return null;
  const previous = BigInt(operationId) - 1n;
  return { operationId, after: previous === 0n ? null : previous <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(previous) : String(previous) };
}
export function syncInspectionLabel(outcome: SyncInspection['outcome']): string {
  return { confirmed: text.syncInspectConfirmed, conflict: text.syncInspectConflict, unknown: text.syncInspectUnknown, retryRequired: text.syncInspectRetryRequired }[outcome] ?? text.syncInspectUnknown;
}
// 只接收当前账号会话、当前记录的有限核验结论；远端额外字段不进入状态。
export function syncInspectionOutcome(value: unknown, session: number, operationId: LocalInteger): SyncInspection['outcome'] | null {
  if (!Number.isSafeInteger(session) || session <= 0 || !isLocalId(operationId)
    || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session
    || !('operationId' in value) || !isLocalId(value.operationId) || !sameSyncOperationId(value.operationId, operationId) || !('outcome' in value)) return null;
  const outcome = value.outcome;
  return outcome === 'confirmed' || outcome === 'conflict' || outcome === 'unknown' || outcome === 'retryRequired' ? outcome : null;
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
  accept(request: number, session: number, confirmedOnly: boolean, result: SyncHistoryPage, after: LocalInteger | null = null,
    target: { operationId: LocalInteger; postId: number } | null = null, unresolvedOnly = false, filterPostId: number | null = null): boolean {
    if (!this.current(request) || result.sessionGeneration !== session) return false;
    const validId = (id: number) => Number.isSafeInteger(id) && id > 0;
    const items = result.page.items;
    if ((confirmedOnly && unresolvedOnly) || (filterPostId !== null && (!validId(filterPostId) || confirmedOnly || result.reviewId !== null))
      || (after !== null && !isLocalId(after)) || (target !== null && (!isLocalId(target.operationId) || !validId(target.postId)))
      || items.length > 24 || items.some((item, i) => !isLocalId(item.operationId) || !validId(item.postId)
      || (after !== null && BigInt(item.operationId) <= BigInt(after))
      || (target !== null && sameSyncOperationId(item.operationId, target.operationId) && item.postId !== target.postId)
      || (filterPostId !== null && item.postId !== filterPostId)
      || !isLocalInteger(item.revision) || BigInt(item.revision) < 0n || !Object.hasOwn(labels, item.state)
      || !Number.isSafeInteger(item.targetVote) || (item.baseVote !== null && !Number.isSafeInteger(item.baseVote))
      || (i > 0 && BigInt(item.operationId) <= BigInt(items[i - 1].operationId))
      || (confirmedOnly && item.state !== 'confirmed'))
      || (unresolvedOnly && items.some(item => !isUnresolvedSync(item.state)))
      || (result.page.nextAfter !== null && (!isLocalId(result.page.nextAfter) || items.length !== 24 || !sameSyncOperationId(result.page.nextAfter, items.at(-1)?.operationId ?? 0)))
      || (result.reviewId !== null && (!validId(result.reviewId) || !confirmedOnly || items.length === 0))
      || (confirmedOnly && items.length > 0 && result.reviewId === null)) throw new Error('sync_history_contract');
    return true;
  }
}
