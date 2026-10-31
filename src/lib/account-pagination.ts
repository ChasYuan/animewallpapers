import type { AccountPagination } from './contracts.ts';

/** 三页检查只接受同一会话的完整统计；短页与窗口上限分别表达，不推断全量。 */
export function accountPaginationObservation(value: unknown, session: number): AccountPagination | null {
  if (!Number.isSafeInteger(session) || session <= 0 || typeof value !== 'object' || value === null
    || !('sessionGeneration' in value) || value.sessionGeneration !== session || !('report' in value)) return null;
  const report = value.report;
  if (typeof report !== 'object' || report === null || !('queryKind' in report) || report.queryKind !== 'score3' || !('pageSizes' in report) || !('sampledPosts' in report)
    || !('scoresObserved' in report) || !('unmappedPosts' in report) || !('reachedShortPage' in report)
    || !('firstPageRechecked' in report) || report.firstPageRechecked !== true) return null;
  const sizes = report.pageSizes, scores = report.scoresObserved;
  if (!Array.isArray(sizes) || sizes.length < 1 || sizes.length > 3
    || sizes.some(size => !Number.isSafeInteger(size) || size < 0 || size > 24)
    || sizes.slice(0, -1).some(size => size !== 24)
    || typeof report.sampledPosts !== 'number' || !Number.isSafeInteger(report.sampledPosts)
    || report.sampledPosts !== sizes.reduce((sum, size) => sum + size, 0)
    || typeof report.unmappedPosts !== 'number' || !Number.isSafeInteger(report.unmappedPosts)
    || report.unmappedPosts !== 0
    || !Array.isArray(scores) || scores.length > 3 || scores.length > report.sampledPosts - report.unmappedPosts || scores.some((score, index) =>
      !Number.isInteger(score) || score !== 3 || index > 0 && score <= scores[index - 1])
    || (scores.length === 0) !== (report.unmappedPosts === report.sampledPosts)
    || report.reachedShortPage !== (sizes.at(-1) < 24)
    || !report.reachedShortPage && sizes.length !== 3) return null;
  return { sessionGeneration: session, report: {
    queryKind: 'score3', pageSizes: [...sizes], sampledPosts: report.sampledPosts, scoresObserved: [...scores], unmappedPosts: report.unmappedPosts,
    reachedShortPage: report.reachedShortPage, firstPageRechecked: true,
  } };
}
