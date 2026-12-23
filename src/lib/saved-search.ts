import { sitePolicy } from './capabilities.ts';
import type { LocalInteger, Rating, SavedSearch, SavedSearchAction, SearchSpec, Settings } from './contracts';
import { rankedDiscovery, rankingToday, copyDiscovery, discoveryLabel, formatDate } from './discovery.ts';
import { isLocalId } from './local-integer.ts';
import { text } from './text.ts';
import { formatTagSearch } from './search.ts';
import { scoreRangeLabel } from './score-range.ts';
import { dimensionsLabel } from './dimensions.ts';
import { aspectRangeLabel } from './aspect-range.ts';
import { orderLabel } from './query-order.ts';

/** 有界规则回执先核对完整身份；大标识保持十进制字符串，不允许舍入或重复规则。 */
export function validateSavedSearches(value: SavedSearch[]): SavedSearch[] {
  if (!Array.isArray(value) || value.length > 20 || value.some(item => !item || !isLocalId(item.id)
      || typeof item.name !== 'string' || typeof item.isHome !== 'boolean' || !item.spec)
    || new Set(value.map(item => String(item.id))).size !== value.length
    || value.filter(item => item.isHome).length > 1) throw new Error(text.savedIdentityInvalid);
  return value.map(item => ({...item, id: typeof item.id === 'string' && BigInt(item.id) <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(item.id) : item.id}));
}

type NamedSearch = Pick<SavedSearch, 'id' | 'name'>;

export function tagBookmarkName(_site: SearchSpec['site'], tag: string): string {
  return Array.from(tag).slice(0, 60).join('');
}

export function bookmarkLabel(item: SavedSearch): string {
  if (!isTagBookmark(item.spec)) return item.name;
  const tag = item.spec.tags![0];
  const automatic = [tagBookmarkName(item.spec.site, tag), ...['yande.re', 'Yande.re', 'Konachan'].map(site => Array.from(`${site} · ${tag}`).slice(0, 60).join(''))];
  return automatic.includes(item.name) ? tag : item.name;
}

/** 展示层合并两站的同名标签，保留全部旧ID和主页；不隐式删除旧数据。 */
export function bookmarkEntries(items: readonly SavedSearch[]): {item: SavedSearch; ids: LocalInteger[]; label: string; isHome: boolean}[] {
  const entries: ReturnType<typeof bookmarkEntries> = [];
  for (const item of items) {
    const existing = isTagBookmark(item.spec) ? entries.find(entry => isTagBookmark(entry.item.spec) && entry.item.spec.tags![0] === item.spec.tags![0]) : undefined;
    if (existing) { existing.ids.push(item.id); existing.isHome ||= item.isHome; }
    else entries.push({item, ids:[item.id], label:bookmarkLabel(item), isHome:item.isHome});
  }
  return entries;
}

export function appliedBookmark(item: SavedSearch, site: SearchSpec['site']): SearchSpec {
  return isTagBookmark(item.spec) ? {...item.spec, site} : item.spec;
}

export function bookmarkOrder(items: readonly SavedSearch[], id: LocalInteger, direction: 'up' | 'down'): LocalInteger[] {
  const entries = bookmarkEntries(items), index = entries.findIndex(entry => entry.item.id === id);
  const target = direction === 'up' ? index - 1 : index + 1;
  if (index < 0 || target < 0 || target >= entries.length) return items.map(item => item.id);
  [entries[index], entries[target]] = [entries[target], entries[index]];
  return entries.flatMap(entry => entry.ids);
}

/** 标签收藏只保存站点和单个包含标签；分级始终在打开时沿用当前选择。 */
export function tagBookmarkSpec(site: SearchSpec['site'], tag: string): SearchSpec {
  return { site, rating: 'all', page: 1, limit: 24, tags: [tag], excludedTags: [], sort: 'latest', direction: 'desc', discovery: { kind: 'latest' } };
}

/** 完整搜索沿用当前分级保护；页码归一，复制条件以免后续编辑改变收藏。 */
export function searchBookmarkSpec(spec: SearchSpec): SearchSpec {
  return restoredSearch(spec, 'all');
}

export function searchBookmarkName(spec: SearchSpec): string {
  const siteLabel = spec.site === 'konachan' ? 'Konachan' : 'Yande.re';
  const parts = [siteLabel, formatTagSearch({tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? []}),
    spec.aggregateScore ? scoreRangeLabel(spec.aggregateScore) : '', dimensionsLabel(spec),
    spec.aspectRatio ? aspectRangeLabel(spec.aspectRatio) : '',
    spec.dateRange ? `${formatDate(spec.dateRange.min)}～${formatDate(spec.dateRange.max)}` : '',
    spec.uploader ? `${text.uploader}：${spec.uploader}` : '',
    spec.discovery && spec.discovery.kind !== 'latest' ? discoveryLabel(spec) : '', orderLabel(spec)];
  return Array.from(parts.filter(Boolean).join(' · ')).slice(0, 60).join('');
}

/** 比较业务条件，忽略对象字段顺序、当前页码及打开时的全局分级。 */
export function searchBookmarkKey(spec: SearchSpec): string {
  const range = (value: SearchSpec['width']) => value ? [value.min ?? null, value.max ?? null] : null;
  const date = (value: NonNullable<SearchSpec['dateRange']>['min']) => value ? [value.year, value.month, value.day] : null;
  const discovery = copyDiscovery(spec.discovery);
  return JSON.stringify([spec.site, spec.uploader ?? null, spec.limit, spec.sort ?? 'latest', spec.direction ?? 'desc',
    discovery.kind, 'period' in discovery ? discovery.period : null, 'date' in discovery ? date(discovery.date) : null,
    [...(spec.tags ?? [])].sort(), [...(spec.excludedTags ?? [])].sort(),
    range(spec.aggregateScore), range(spec.width), range(spec.height), range(spec.aspectRatio),
    spec.dateRange ? [date(spec.dateRange.min), date(spec.dateRange.max)] : null]);
}

export function isTagBookmark(spec: SearchSpec): boolean {
  return spec.tags?.length === 1 && !spec.excludedTags?.length && !spec.uploader
    && !spec.aggregateScore && !spec.width && !spec.height && !spec.aspectRatio && !spec.dateRange
    && (!spec.discovery || spec.discovery.kind === 'latest')
    && (!spec.sort || spec.sort === 'latest') && (!spec.direction || spec.direction === 'desc')
    && spec.rating === 'all' && spec.limit === 24;
}
/** 删除后优先原位置的下一条；其余操作跟随本条，不用变化后的序号指向另一条。 */
export function savedActionFocus(action: SavedSearchAction, previous: readonly NamedSearch[], next: readonly NamedSearch[]): LocalInteger | null {
  let id: LocalInteger | undefined;
  if (action.kind === 'create') {
    const existing = new Set(previous.map(item => item.id));
    const added = next.filter(item => !existing.has(item.id));
    if (added.length === 1) id = added[0].id;
  } else if (action.kind === 'delete' || action.kind === 'deleteMany') {
    const removed = action.kind === 'delete' ? [action.id] : action.ids;
    const position = previous.findIndex(item => removed.includes(item.id));
    const adjacent = position < 0 ? [] : [...previous.slice(position + 1), ...previous.slice(0, position).reverse()];
    id = adjacent.find(item => next.some(current => current.id === item.id))?.id ?? next[0]?.id;
  } else if (action.kind === 'reorder') {
    id = next.find((item, index) => item.id !== previous[index]?.id)?.id;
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
