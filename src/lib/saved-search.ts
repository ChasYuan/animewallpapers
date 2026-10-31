import { sitePolicy } from './capabilities.ts';
import type { LocalInteger, Rating, SavedSearch, SavedSearchAction, SearchSpec, Settings } from './contracts';
import { rankedDiscovery, rankingToday, copyDiscovery } from './discovery.ts';
import { isLocalId } from './local-integer.ts';
import { text } from './text.ts';

/** 有界规则回执先核对完整身份；大标识保持十进制字符串，不允许舍入或重复规则。 */
export function validateSavedSearches(value: SavedSearch[]): SavedSearch[] {
  if (!Array.isArray(value) || value.length > 20 || value.some(item => !item || !isLocalId(item.id)
      || typeof item.name !== 'string' || typeof item.isHome !== 'boolean' || !item.spec)
    || new Set(value.map(item => String(item.id))).size !== value.length
    || value.filter(item => item.isHome).length > 1) throw new Error(text.savedIdentityInvalid);
  return value.map(item => ({...item, id: typeof item.id === 'string' && BigInt(item.id) <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(item.id) : item.id}));
}

type NamedSearch = Pick<SavedSearch, 'id' | 'name'>;
/** 删除后优先原位置的下一条；其余操作跟随本条，不用变化后的序号指向另一条。 */
export function savedActionFocus(action: SavedSearchAction, previous: readonly NamedSearch[], next: readonly NamedSearch[]): LocalInteger | null {
  let id: LocalInteger | undefined;
  if (action.kind === 'create') {
    const existing = new Set(previous.map(item => item.id));
    const added = next.filter(item => !existing.has(item.id));
    if (added.length === 1) id = added[0].id;
  } else if (action.kind === 'delete') {
    const position = previous.findIndex(item => item.id === action.id);
    const adjacent = position < 0 ? [] : [...previous.slice(position + 1), ...previous.slice(0, position).reverse()];
    id = adjacent.find(item => next.some(current => current.id === item.id))?.id ?? next[0]?.id;
  } else {
    id = action.id ?? previous.find(item => 'isHome' in item && item.isHome === true)?.id;
  }
  return isLocalId(id) && next.some(item => item.id === id) ? id : null;
}
/** 只有本条成功重命名才接受规范化名称，其他规则操作和刷新保留未提交草稿。 */
export function savedNameDrafts(previous: readonly NamedSearch[], drafts: Readonly<Record<string, string>>,
  next: readonly NamedSearch[], renamedId?: LocalInteger): Record<string, string> {
  const names = new Map(previous.map(item => [item.id, item.name]));
  return Object.fromEntries(next.map(item => {
    const old = names.get(item.id), draft = drafts[item.id];
    const keep = item.id !== renamedId && old !== undefined && typeof draft === 'string' && draft !== old;
    return [item.id, keep ? draft : item.name];
  }));
}

export function startupSearch(settings: Pick<Settings, 'rating' | 'homeSearch' | 'lastSearch'>): SearchSpec | null {
  if (settings.homeSearch && sitePolicy(settings.homeSearch.site).browsing) return restoredSearch(settings.homeSearch, settings.rating);
  return { site: 'yandere', rating: settings.rating, page: 1, limit: 24, sort: 'score', direction: 'desc', discovery: rankedDiscovery('day', rankingToday()), tags: [], excludedTags: [] };
}

// 保存的旧分级不能覆盖当前全局约束；每次应用都从第一页重建分页。
export function restoredSearch(spec: SearchSpec, rating: Rating): SearchSpec {
  return { ...spec, dateRange: spec.dateRange ? { min: spec.dateRange.min ? { ...spec.dateRange.min } : null, max: spec.dateRange.max ? { ...spec.dateRange.max } : null } : null, page: 1, rating, discovery: copyDiscovery(spec.discovery), aspectRatio: spec.aspectRatio ? { ...spec.aspectRatio } : null, width: spec.width ? { ...spec.width } : null, height: spec.height ? { ...spec.height } : null, aggregateScore: spec.aggregateScore ? { ...spec.aggregateScore } : null, tags: [...(spec.tags ?? [])], excludedTags: [...(spec.excludedTags ?? [])] };
}
