import type { FavoritePage, LocalFavorite, LocalInteger, Rating, Site } from './contracts.ts';
import { text } from './text.ts';

export function isLocalInteger(value: unknown): value is LocalInteger {
  if (typeof value === 'number') return Number.isSafeInteger(value);
  if (typeof value !== 'string' || !/^(?:0|-?[1-9][0-9]{0,18})$/.test(value)) return false;
  const integer = BigInt(value);
  return integer >= -(1n << 63n) && integer < (1n << 63n);
}
export function isLocalId(value: unknown): value is LocalInteger {
  return isLocalInteger(value) && (typeof value === 'number' ? value > 0 : BigInt(value) > 0n);
}
export function sourcePostId(value: LocalInteger): number | null {
  if (!isLocalId(value)) return null;
  const number = Number(value);
  return Number.isSafeInteger(number) ? number : null;
}
type FavoriteQuery = { site: Site; rating: Rating; tag: string | null; before: LocalInteger | null; limit: number };
function record(value: unknown): value is Record<string, unknown> { return typeof value === 'object' && value !== null; }
const utf8 = new TextEncoder();
function validFavorite(value: unknown): value is LocalFavorite {
  return record(value) && (value.site === 'yandere' || value.site === 'konachan')
    && isLocalId(value.favoriteId) && isLocalId(value.postId) && isLocalInteger(value.aggregateScore)
    && [value.width, value.height].every(size => typeof size === 'number' && Number.isInteger(size) && size > 0 && size <= 4_294_967_295)
    && typeof value.uploader === 'string' && utf8.encode(value.uploader).length <= 512
    && typeof value.contentRating === 'string' && ['safe', 'questionable', 'explicit', 'unknown'].includes(value.contentRating)
    && Array.isArray(value.tags) && value.tags.length <= 32768
    && value.tags.every(tag => typeof tag === 'string' && tag.length > 0 && !/[\p{White_Space}\p{Cc}]/u.test(tag))
    && utf8.encode(value.tags.join(' ')).length <= 32768;
}
/** 仅接收当前筛选与游标的完整有界页；比较时保留64位整数精度。 */
export function validateFavoritePage(value: unknown, query: FavoriteQuery): FavoritePage {
  const { site, rating, tag, before, limit } = query;
  if (!Number.isInteger(limit) || limit < 1 || limit > 48 || before !== null && !isLocalId(before)
    || !record(value) || !Array.isArray(value.items) || value.items.length > limit
    || !value.items.every(validFavorite)) {
    throw new Error(text.favoriteIdentityInvalid);
  }
  const items = value.items;
  if (items.some((item, index) => item.site !== site || rating !== 'all' && item.contentRating !== rating
      || tag !== null && !item.tags.includes(tag)
      || before !== null && BigInt(item.favoriteId) >= BigInt(before)
      || index > 0 && BigInt(item.favoriteId) >= BigInt(items[index - 1].favoriteId))
    || new Set(items.map(item => String(item.postId))).size !== items.length
    || value.nextBefore !== null && (!isLocalId(value.nextBefore) || items.length !== limit
      || BigInt(value.nextBefore) !== BigInt(items.at(-1)?.favoriteId ?? 0))) {
    throw new Error(text.favoriteIdentityInvalid);
  }
  return { items, nextBefore: value.nextBefore };
}
