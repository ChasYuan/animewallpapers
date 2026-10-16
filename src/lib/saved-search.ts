import type { Rating, SearchSpec, Settings } from './contracts';
import { copyDiscovery } from './discovery.ts';

export function startupSearch(settings: Pick<Settings, 'rating' | 'homeSearch' | 'lastSearch'>): SearchSpec | null {
  const selected = settings.homeSearch ?? settings.lastSearch;
  return selected ? restoredSearch(selected, settings.rating) : null;
}

// 保存的旧分级不能覆盖当前全局约束；每次应用都从第一页重建分页。
export function restoredSearch(spec: SearchSpec, rating: Rating): SearchSpec {
  return { ...spec, page: 1, rating, discovery: copyDiscovery(spec.discovery), aspectRatio: spec.aspectRatio ? { ...spec.aspectRatio } : null, width: spec.width ? { ...spec.width } : null, height: spec.height ? { ...spec.height } : null, aggregateScore: spec.aggregateScore ? { ...spec.aggregateScore } : null, tags: [...(spec.tags ?? [])], excludedTags: [...(spec.excludedTags ?? [])] };
}
