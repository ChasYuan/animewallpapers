import type { Discovery, SearchSpec } from './contracts';
import { text } from './text.ts';

export type PopularPeriod = 'recent' | 'day' | 'week' | 'month' | 'year';
const DAY = 86400000;
function utcDate(timestamp: number): string {
  const date = new Date(timestamp);
  return `${String(date.getUTCFullYear()).padStart(4, '0')}-${String(date.getUTCMonth() + 1).padStart(2, '0')}-${String(date.getUTCDate()).padStart(2, '0')}`;
}

export function siteToday(now = Date.now()): string {
  return new Date(now + 9 * 3600000).toISOString().slice(0, 10);
}

export function rankingToday(now = Date.now()): string {
  return new Date(now).toISOString().slice(0, 10);
}

export function calendarDate(input: string): { year: number; month: number; day: number } {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(input)) throw new Error('discovery_date');
  const parsed = new Date(`${input}T00:00:00Z`);
  if (!Number.isFinite(parsed.getTime()) || parsed.toISOString().slice(0, 10) !== input || parsed.getUTCFullYear() < 1970) throw new Error('discovery_date');
  return { year: parsed.getUTCFullYear(), month: parsed.getUTCMonth() + 1, day: parsed.getUTCDate() };
}

export function popularDiscovery(period: Exclude<PopularPeriod, 'year'>, date: string): Discovery {
  return period === 'recent' ? { kind: 'recent', hours: 24 } : { kind: 'calendar', period, date: calendarDate(date) };
}

export function rankedDiscovery(period: Exclude<PopularPeriod, 'recent'>, date: string): Discovery {
  return { kind: 'rankedPeriod', period, date: calendarDate(date) };
}

/** 用户明确选择后另开UTC排行；绝不改写原书签、默认主页或旧热门语义。 */
export function legacyRankingAlternative(original: SearchSpec, today = rankingToday()): SearchSpec | null {
  const discovery = original.discovery;
  if (discovery?.kind !== 'recent' && discovery?.kind !== 'calendar') return null;
  const next = structuredClone(original);
  next.discovery = rankedDiscovery(discovery.kind === 'calendar' ? discovery.period : 'day',
    discovery.kind === 'calendar' ? dateInput(discovery) : today);
  next.page = 1; next.limit = 24; next.sort = 'score'; next.direction = 'desc';
  return next;
}

export function dateInput(discovery: Discovery): string {
  if (discovery.kind !== 'calendar' && discovery.kind !== 'rankedPeriod') return discovery.kind === 'recent' ? siteToday() : rankingToday();
  const { year, month, day } = discovery.date;
  return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

export function copyDiscovery(discovery?: Discovery): Discovery {
  return discovery?.kind === 'calendar' || discovery?.kind === 'rankedPeriod' ? { ...discovery, date: { ...discovery.date } } : { ...(discovery ?? { kind: 'latest' }) };
}

export function discoveryLabel(spec: Pick<SearchSpec, 'discovery'>): string {
  const discovery = spec.discovery;
  if (!discovery || discovery.kind === 'latest') return text.newest;
  if (discovery.kind === 'random') return text.random;
  if (discovery.kind === 'recent') return `旧源站热门 · ${text.popularRecent}`;
  const legacy = discovery.kind === 'calendar' ? '旧源站热门 · ' : '';
  const timezone = discovery.kind === 'calendar' ? '+09:00' : 'UTC';
  const input = dateInput(discovery);
  const date = new Date(`${input}T00:00:00Z`);
  if (discovery.period === 'day') return `${legacy}${text.popularDay} · ${input} (${timezone})`;
  if (discovery.period === 'year') return `${text.popularYear} · ${input.slice(0, 4)}`;
  if (discovery.period === 'month') return `${legacy}${text.popularMonth} · ${input.slice(0, 7)} (${timezone})`;
  const monday = date.getTime() - ((date.getUTCDay() + 6) % 7) * DAY;
  return `${legacy}${text.popularWeek} · ${utcDate(monday)}～${utcDate(monday + 6 * DAY)} (${timezone})`;
}

// 周期页签始终从当前日历向前，窗口固定八项，切换窗口不丢失选中日期。
export function periodTabs(period: Exclude<PopularPeriod, 'recent'>, offset = 0, today = rankingToday()) {
  calendarDate(today);
  const current = new Date(`${today}T00:00:00Z`);
  if (period === 'week') current.setUTCDate(current.getUTCDate() - (current.getUTCDay() + 6) % 7);
  if (period === 'month' || period === 'year') current.setUTCDate(1);
  if (period === 'year') current.setUTCMonth(0);
  return Array.from({ length: 8 }, (_, index) => {
    const date = new Date(current), step = offset + index;
    if (period === 'year') date.setUTCFullYear(date.getUTCFullYear() - step);
    else if (period === 'month') date.setUTCMonth(date.getUTCMonth() - step);
    else date.setUTCDate(date.getUTCDate() - step * (period === 'week' ? 7 : 1));
    const value = utcDate(date.getTime());
    const label = period === 'year' ? value.slice(0, 4) : period === 'month' ? value.slice(0, 7) : period === 'week' ? `${value}～${utcDate(date.getTime() + 6 * DAY)}` : value;
    return { value, label };
  }).filter(item => item.value >= '1970-01-01');
}

export function parseDateRange(min: string, max: string): SearchSpec['dateRange'] {
  if (!min && !max) return null;
  const range = { min: min ? calendarDate(min) : null, max: max ? calendarDate(max) : null };
  if (min && max && min > max) throw new Error('discovery_date');
  return range;
}
export function formatDate(date?: { year: number; month: number; day: number } | null): string {
  return date ? `${String(date.year).padStart(4, '0')}-${String(date.month).padStart(2, '0')}-${String(date.day).padStart(2, '0')}` : '';
}
