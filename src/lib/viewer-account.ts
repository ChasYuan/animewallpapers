import type { AccountVerification, Site, SyncHistoryPage, SyncOperation } from './contracts.ts';
import { accountSampleObservation } from './account-samples.ts';
import { SyncHistoryRequests, syncInspectionOutcome } from './sync-history.ts';

export interface ViewerAccountSession { generation: number; userId: number; username: string }
export type ViewerAccountStatus = { kind: 'connected'; session: ViewerAccountSession } | { kind: 'disconnected' | 'busy' };
const safe = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value > 0;

/** 只接收当前站点的已确认内存会话，不从公开资料或缺项推断登录。 */
export function viewerAccountStatus(value: unknown, site: Site): ViewerAccountStatus | null {
  if (typeof value !== 'object' || value === null || !('pending' in value) || typeof value.pending !== 'boolean'
    || !('identity' in value) || !('sessionGeneration' in value)) return null;
  if (value.pending) return { kind: 'busy' };
  if (value.identity === null && value.sessionGeneration === null) return { kind: 'disconnected' };
  const identity = value.identity;
  if (!safe(value.sessionGeneration) || typeof identity !== 'object' || identity === null
    || !('site' in identity) || identity.site !== site || !('remoteUserId' in identity) || !safe(identity.remoteUserId)
    || !('username' in identity) || typeof identity.username !== 'string' || !identity.username || identity.username.length > 128
    || /[\u0000-\u001f\u007f]/.test(identity.username)) return null;
  return { kind: 'connected', session: { generation: value.sessionGeneration, userId: identity.remoteUserId, username: identity.username } };
}

export function sameViewerAccount(left: ViewerAccountSession, right: ViewerAccountSession): boolean {
  return left.generation === right.generation && left.userId === right.userId && left.username === right.username;
}

export type ViewerVote = 0 | 1 | 2 | 3;
const isViewerVote = (vote: unknown): vote is ViewerVote => vote === 0 || vote === 1 || vote === 2 || vote === 3;

/** 只对当前图唯一的活动记录恢复；冲突历史保留给账号面板。 */
export function viewerVoteRecovery(page: SyncHistoryPage, session: number, postId: number): SyncOperation | null {
  const requests = new SyncHistoryRequests();
  if (!requests.accept(requests.begin(), session, false, page, null, null, true, postId)
    || page.page.nextAfter !== null) throw new Error('sync_history_contract');
  const active = page.page.items.filter(item => item.state !== 'conflict');
  if (active.length > 1 || active[0]?.state === 'submitting') throw new Error('sync_history_busy');
  return active[0] ?? null;
}

export function viewerVoteInspection(value: unknown, session: number, operation: SyncOperation) {
  const outcome = syncInspectionOutcome(value, session, operation.operationId);
  const observation = outcome && value && typeof value === 'object' && 'observation' in value
    ? accountSampleObservation({ sessionGeneration: session, postId: operation.postId, observation: value.observation }, session, operation.postId)
    : null;
  const { baseVote, targetVote } = operation;
  const retry = outcome === 'retryRequired' && isViewerVote(baseVote) && isViewerVote(targetVote)
    && baseVote !== targetVote && observation?.observation.score === baseVote
    ? { target: targetVote, base: baseVote }
    : null;
  return { outcome, observation, retry };
}

/** 展示本次观测的范围，不生成修改许可；无映射不能转换为0或“未收藏”。 */
export function viewerAccountVoteState(value: AccountVerification | null): 'favorite' | 'unsupported' | 'unknown' {
  const observation = value?.observation;
  if (observation?.outcome === 'highestScoreConfirmed' && observation.score === 3) return 'favorite';
  if (observation?.outcome === 'lowerScoreObserved' && (observation.score === 1 || observation.score === 2)) return 'unsupported';
  return 'unknown';
}
