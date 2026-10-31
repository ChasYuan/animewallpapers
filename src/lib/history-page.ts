import type { LocalInteger, Rating, Site, ViewPage } from './contracts.ts';
import { isLocalId, isLocalInteger } from './local-integer.ts';
import { text } from './text.ts';

/** 历史页只在完整身份／游标核对后接收，不经Number比较64位标识。 */
export function validateHistoryPage<T extends { id: LocalInteger }>(
  value: { items: T[]; nextBefore: LocalInteger | null }, before: LocalInteger | null,
): { items: T[]; nextBefore: LocalInteger | null } {
  if (before !== null && !isLocalId(before) || !value || !Array.isArray(value.items) || value.items.length > 20
    || value.items.some((item, index) => !item || !isLocalId(item.id)
      || before !== null && BigInt(item.id) >= BigInt(before)
      || index > 0 && BigInt(item.id) >= BigInt(value.items[index - 1].id))
    || value.nextBefore !== null && (!isLocalId(value.nextBefore) || value.items.length !== 20
      || BigInt(value.nextBefore) !== BigInt(value.items.at(-1)?.id ?? 0))) throw new Error(text.historyIdentityInvalid);
  return value;
}

export function validateViewPage(value: ViewPage, site: Site, rating: Rating, before: LocalInteger | null): ViewPage {
  validateHistoryPage(value, before);
  if (value.items.some(item => !item.post || item.post.site !== site || !isLocalId(item.post.postId)
      || !isLocalInteger(item.post.aggregateScore) || rating !== 'all' && item.post.contentRating !== rating)
    || new Set(value.items.map(item => String(item.post.postId))).size !== value.items.length) throw new Error(text.historyIdentityInvalid);
  return value;
}
