import type { Discovery, SearchSpec } from './contracts';
import { text } from './text.ts';

export type PopularPeriod = 'recent' | 'day' | 'week' | 'month';
const DAY = 86400000;
function utcDate(timestamp: number): string {
  const date = new Date(timestamp);
  return `${String(date.getUTCFullYear()).padStart(4, '0')}-${String(date.getUTCMonth() + 1).padStart(2, '0')}-${String(date.getUTCDate()).padStart(2, '0')}`;
}

export function siteToday(now = Date.now()): string {
  return new Date(now + 9 * 3600000).toISOString().slice(0, 10);
}

export function calendarDate(input: string): { year: number; month: number; day: number } {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(input)) throw new Error('discovery_date');
  const parsed = new Date(`${input}T00:00:00Z`);
  if (!Number.isFinite(parsed.getTime()) || parsed.toISOString().slice(0, 10) !== input || parsed.getUTCFullYear() < 1970) throw new Error('discovery_date');
  return { year: parsed.getUTCFullYear(), month: parsed.getUTCMonth() + 1, day: parsed.getUTCDate() };
}

export function popularDiscovery(period: PopularPeriod, date: string): Discovery {
  return period === 'recent' ? { kind: 'recent', hours: 24 } : { kind: 'calendar', period, date: calendarDate(date) };
}

export function dateInput(discovery: Discovery): string {
  if (discovery.kind !== 'calendar') return siteToday();
  const { year, month, day } = discovery.date;
  return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

export function copyDiscovery(discovery?: Discovery): Discovery {
  return discovery?.kind === 'calendar' ? { ...discovery, date: { ...discovery.date } } : { ...(discovery ?? { kind: 'latest' }) };
}

export function discoveryLabel(spec: Pick<SearchSpec, 'discovery'>): string {
  const discovery = spec.discovery;
  if (!discovery || discovery.kind === 'latest') return text.newest;
  if (discovery.kind === 'random') return text.random;
  if (discovery.kind === 'recent') return text.popularRecent;
  const input = dateInput(discovery);
  const date = new Date(`${input}T00:00:00Z`);
  if (discovery.period === 'day') return `${text.popularDay} · ${input} (+09:00)`;
  if (discovery.period === 'month') return `${text.popularMonth} · ${input.slice(0, 7)} (+09:00)`;
  const monday = date.getTime() - ((date.getUTCDay() + 6) % 7) * DAY;
  return `${text.popularWeek} · ${utcDate(monday)}～${utcDate(monday + 6 * DAY)} (+09:00)`;
}
