import type { SearchSpec } from './contracts';
import { text } from './text';

export function orderLabel(spec: Pick<SearchSpec, 'sort' | 'direction'>): string {
  if (spec.sort === 'random') return text.random;
  if (spec.sort === 'ratio') return spec.direction === 'asc' ? text.ratioAscending : text.ratioDescending;
  if (spec.sort === 'area') return spec.direction === 'asc' ? text.areaAscending : text.areaDescending;
  return spec.sort === 'score'
    ? spec.direction === 'asc' ? text.scoreAscending : text.scoreDescending
    : spec.direction === 'asc' ? text.oldestOrder : text.newestOrder;
}
