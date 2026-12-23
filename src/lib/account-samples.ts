import type { AccountVerification } from './contracts.ts';

// 只保留与当前请求一致的结构化观测，额外字段不进入界面状态。
export function accountSampleObservation(value: unknown, session: number, postId: number): AccountVerification | null {
  if (!Number.isSafeInteger(session) || session <= 0 || !Number.isSafeInteger(postId) || postId <= 0
    || typeof value !== 'object' || value === null || !('sessionGeneration' in value) || value.sessionGeneration !== session
    || !('postId' in value) || value.postId !== postId || !('observation' in value)) return null;
  const found = value.observation;
  if (typeof found !== 'object' || found === null || !('outcome' in found) || !('score' in found)) return null;
  const { outcome, score } = found;
  let observation: AccountVerification['observation'];
  if (outcome === 'unvotedConfirmed' && score === 0) observation = { outcome, score };
  else if (outcome === 'highestScoreConfirmed' && score === 3) observation = { outcome, score };
  else if (outcome === 'lowerScoreObserved' && (score === 1 || score === 2)) observation = { outcome, score };
  else if ((outcome === 'noVoteEvidence' || outcome === 'postUnavailable') && score === null) observation = { outcome, score };
  else return null;
  return { sessionGeneration: session, postId, observation };
}
