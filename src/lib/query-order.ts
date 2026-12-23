import type { SearchSpec } from './contracts';
import { text } from './text.ts';

/** 浏览入口表示默认列表；带条件或自选排序的查询独立标为搜索结果。 */
export function browseMode(spec: SearchSpec): 'popular' | 'latest' | 'random' | 'search' {
  if (spec.tags?.length || spec.excludedTags?.length || spec.uploader || spec.aggregateScore
    || spec.width || spec.height || spec.aspectRatio || spec.dateRange || spec.limit !== 24
    || spec.direction === 'asc') return 'search';
  const kind = spec.discovery?.kind ?? 'latest';
  if (kind === 'latest' && (!spec.sort || spec.sort === 'latest')) return 'latest';
  if ((kind === 'latest' || kind === 'random') && spec.sort === 'random'
    || kind === 'random' && (!spec.sort || spec.sort === 'latest')) return 'random';
  if (['rankedPeriod', 'calendar', 'recent'].includes(kind) && (!spec.sort || spec.sort === 'score')) return 'popular';
  return 'search';
}

export function orderLabel(spec: Pick<SearchSpec, 'sort' | 'direction'>): string {
  if (spec.sort === 'random') return text.random;
  if (spec.sort === 'ratio') return spec.direction === 'asc' ? text.ratioAscending : text.ratioDescending;
  if (spec.sort === 'area') return spec.direction === 'asc' ? text.areaAscending : text.areaDescending;
  return spec.sort === 'score'
    ? spec.direction === 'asc' ? text.scoreAscending : text.scoreDescending
    : spec.direction === 'asc' ? text.oldestOrder : text.newestOrder;
}
