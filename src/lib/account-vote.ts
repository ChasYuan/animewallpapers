import type { AccountVoteReview, AccountVoteReceipt, AccountVoteScope, AccountVoteAvailability } from './contracts.ts';
import { text } from './text.ts';
import { identityError } from './account-check.ts';
import { isLocalId } from './local-integer.ts';

const vote = (n: unknown): n is 0 | 1 | 2 | 3 => typeof n === 'number' && Number.isInteger(n) && n >= 0 && n <= 3;
const safe = (n: unknown): n is number => typeof n === 'number' && Number.isSafeInteger(n) && n > 0;
export function accountVoteAvailability(value: unknown, session: number, postId: number): AccountVoteAvailability | null {
  if (!safe(session) || !safe(postId) || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session
    || !('postId' in value) || value.postId !== postId || !('availability' in value)) return null;
  const availability = value.availability;
  if (availability !== 'ready' && availability !== 'readbackRequired' && availability !== 'contractPending' && availability !== 'controlledOnly' && availability !== 'outsideControlledScope'
    && availability !== 'anchorProtected' && availability !== 'scopeUnavailable') return null;
  return { sessionGeneration: session, postId, availability };
}
export function accountVoteAvailabilityLabel(value: AccountVoteAvailability | null): string {
  switch (value?.availability) {
    case 'ready': return text.viewerWriteReady;
    case 'readbackRequired': return text.accountVoteUnresolved;
    case 'contractPending': return text.viewerWritePending;
    case 'controlledOnly': return text.viewerWriteControlled;
    case 'outsideControlledScope': return text.viewerWriteOutsideScope;
    case 'anchorProtected': return text.accountVoteAnchor;
    default: return text.viewerWriteUnavailable;
  }
}
export function accountVoteScope(value: unknown, selectedPostId: number | null = null): AccountVoteScope | null {
  if (typeof value !== 'object' || value === null || !('postId' in value) || !safe(value.postId)
    || !('targets' in value) || !Array.isArray(value.targets) || !(['0,3', '0,1,2', '0,1,2,3'].includes(value.targets.join(','))) || !value.targets.every(vote)
    || (selectedPostId !== null && (!safe(selectedPostId) || value.postId !== selectedPostId))) return null;
  return { postId: value.postId, targets: [...value.targets] };
}
export function accountVoteReview(value: unknown, session: number, reviewId: number, postId: number, target: number): AccountVoteReview | null {
  if (!safe(session) || !safe(reviewId) || !safe(postId) || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session
    || !('reviewId' in value) || value.reviewId !== reviewId || !('postId' in value) || value.postId !== postId
    || !('targetVote' in value) || value.targetVote !== target || !vote(target)
    || !('baseVote' in value) || !vote(value.baseVote) || value.baseVote === target
    || !('username' in value) || typeof value.username !== 'string' || !value.username || value.username.length > 128
    || /[\u0000-\u001f\u007f]/.test(value.username)) return null;
  return { sessionGeneration: session, reviewId, postId, targetVote: target, baseVote: value.baseVote, username: value.username };
}
export function accountVoteReceipt(value: unknown, session: number, postId: number): AccountVoteReceipt | null {
  if (!safe(session) || !safe(postId) || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session || !('postId' in value) || value.postId !== postId
    || !('operationId' in value) || !isLocalId(value.operationId) || !('outcome' in value)) return null;
  const outcome = value.outcome;
  return outcome === 'confirmed' || outcome === 'conflict' || outcome === 'unknown' || outcome === 'retryRequired'
    ? { sessionGeneration: session, postId, operationId: value.operationId, outcome } : null;
}
export function accountVoteError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'sync_base_changed': return text.syncBaseChanged;
    case 'vote_base_scope_denied': return text.accountVoteBaseScope;
    case 'vote_scope_denied': return text.accountVoteScope;
    case 'vote_review_expired': return text.accountVoteExpired;
    case 'vote_anchor_protected': return text.accountVoteAnchor;
    case 'vote_state_unknown': return text.accountVoteUnknown;
    case 'vote_target_unchanged': return text.accountVoteUnchanged;
    case 'vote_not_acknowledged': case 'sync_unresolved': return text.accountVoteUnresolved;
    default: return identityError(cause);
  }
}

/** 确认调用失败可能发生在源站执行之后，不能沿用只读请求的“稍后重试”。 */
export function accountVoteConfirmationError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'sync_base_changed': case 'vote_base_scope_denied': case 'vote_scope_denied': case 'vote_review_expired':
    case 'vote_anchor_protected': case 'vote_target_unchanged': case 'sync_unresolved':
    case 'vote_not_acknowledged':
      return accountVoteError(cause);
    default: return text.accountVoteConfirmationUnknown;
  }
}
