import type { AccountVerification, AccountUnvoted } from './contracts.ts';

export function accountSampleId(value: string): number | null {
  // 输入框保留第33个字符作为超限标记，不能将超长粘贴截成另一张有效图片。
  if (value.length > 32) return null;
  const candidate = value.trim();
  if (!/^[1-9]\d{0,15}$/.test(candidate)) return null;
  const id = Number(candidate);
  return Number.isSafeInteger(id) ? id : null;
}

export function accountUnvotedObservation(value: unknown, session: number, postId: number): AccountUnvoted | null {
  if (!Number.isSafeInteger(session) || session <= 0 || !Number.isSafeInteger(postId) || postId <= 0
    || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session
    || !('postId' in value) || value.postId !== postId || !('report' in value)) return null;
  const report = value.report;
  if (typeof report !== 'object' || report === null || !('queryKind' in report) || report.queryKind !== 'unvotedPost'
    || !('targetMatched' in report) || report.targetMatched !== true
    || !('scoredControlExcluded' in report) || report.scoredControlExcluded !== true
    || !('targetRechecked' in report) || report.targetRechecked !== true
    || !('sessionReconfirmed' in report) || report.sessionReconfirmed !== true) return null;
  return { sessionGeneration: session, postId, report: { queryKind: 'unvotedPost', targetMatched: true, scoredControlExcluded: true, targetRechecked: true, sessionReconfirmed: true } };
}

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
