import type { DisplayPreferences, Rating } from './contracts';

export type SaveConfirmation = 'saved' | 'readBack' | 'different' | 'unknown';

export function savedCacheLimit(value: unknown): number | null {
  if (typeof value !== 'object' || value === null || !('cacheLimitGib' in value)) return null;
  const limit = value.cacheLimitGib;
  return typeof limit === 'number' && Number.isInteger(limit) && limit >= 1 && limit <= 100 ? limit : null;
}

export function savedRating(value: unknown): Rating | null {
  if (typeof value !== 'object' || value === null || !('rating' in value)) return null;
  return value.rating === 'all' || value.rating === 'safe' || value.rating === 'questionable' || value.rating === 'explicit'
    ? value.rating : null;
}

export function savedDisplay(value: unknown): DisplayPreferences | null {
  if (typeof value !== 'object' || value === null || !('display' in value)) return null;
  const display = value.display;
  if (typeof display !== 'object' || display === null || !('theme' in display) || !('density' in display)
    || !('showInfo' in display) || typeof display.showInfo !== 'boolean'
    || 'glass' in display && typeof display.glass !== 'boolean'
    || display.theme !== 'system' && display.theme !== 'light' && display.theme !== 'dark'
    || display.density !== 'compact' && display.density !== 'standard' && display.density !== 'spacious') return null;
  return { theme: display.theme, density: display.density, showInfo: display.showInfo, glass: 'glass' in display ? display.glass === true : true };
}

export function sameDisplay(left: DisplayPreferences, right: DisplayPreferences): boolean {
  return left.theme === right.theme && left.density === right.density && left.showInfo === right.showInfo && left.glass === right.glass;
}

/** 保存只发送一次；回执失败或不符时只读核对，不用持久值回滚当前即时选择。 */
export async function confirmPreference<T>(requested: T, write: () => Promise<unknown>, read: () => Promise<unknown>,
  decode: (value: unknown) => T | null, equal: (left: T, right: T) => boolean): Promise<SaveConfirmation> {
  try {
    const saved = decode(await write());
    if (saved !== null && equal(saved, requested)) return 'saved';
  } catch { /* 没有成功回执不代表尚未提交。 */ }
  try {
    const saved = decode(await read());
    return saved === null ? 'unknown' : equal(saved, requested) ? 'readBack' : 'different';
  } catch { return 'unknown'; }
}

/** 磁盘缓存必须由工作线程明确确认；false与未知状态分别显示。 */
export function persistentCacheStatus(value: unknown): boolean | null {
  if (typeof value !== 'object' || value === null || Object.keys(value).join() !== 'persistent') return null;
  return 'persistent' in value && typeof value.persistent === 'boolean' ? value.persistent : null;
}
