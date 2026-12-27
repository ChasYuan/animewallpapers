import type { QueryRange, SearchSpec } from './contracts';
import { parseTagSearch, isQueryField, formatTagSearch } from './search.ts';
import { parseDateRange, formatDate, dateInput, popularDiscovery, rankedDiscovery } from './discovery.ts';
import { parseScoreRange } from './score-range.ts';
import { parseDimensionRange } from './dimensions.ts';
import { parseAspectRange } from './aspect-range.ts';

// 元标签只映射到既有、经后端校验的查询字段，不透传远端语法。
export function parseSearchSyntax(input: string, maxTags = 2): Partial<SearchSpec> & { tags: string[]; excludedTags: string[] } {
  const fields: Partial<SearchSpec> = {}, tags: string[] = [], seen = new Set<string>();
  for (const token of input.trim().split(/\s+/).filter(Boolean)) {
    if (!token.includes(':') || !isQueryField(token.replace(/^-/, ''))) { tags.push(token); continue; }
    const [rawKey, value, extra] = token.split(':');
    const key = rawKey.toLowerCase();
    if (!value || extra !== undefined || seen.has(key)) throw new Error('invalid');
    seen.add(key);
    if (key === 'order') {
      const normalized = value.toLowerCase();
      if (normalized === 'popular_recent') {
        fields.discovery = popularDiscovery('recent', '');
        [fields.sort, fields.direction] = ['latest', 'desc'];
        continue;
      }
      const ranking = /^popular_(?:(legacy)_)?([^@]+)@(.+)$/.exec(normalized);
      if (ranking) {
        const [, legacy, period, date] = ranking;
        if (period === 'day' || period === 'week' || period === 'month') {
          fields.discovery = legacy ? popularDiscovery(period, date) : rankedDiscovery(period, date);
        } else if (!legacy && period === 'year') fields.discovery = rankedDiscovery(period, date);
        else throw new Error('invalid');
        [fields.sort, fields.direction] = [legacy ? 'latest' : 'score', 'desc'];
        continue;
      }
      const orders: Record<string, [NonNullable<SearchSpec['sort']>, 'asc' | 'desc']> = {
        random: ['random', 'desc'], score: ['score', 'desc'], score_asc: ['score', 'asc'], id: ['latest', 'asc'], id_desc: ['latest', 'desc'],
        mpixels: ['area', 'desc'], mpixels_asc: ['area', 'asc'], landscape: ['ratio', 'desc'], landscape_asc: ['ratio', 'asc'],
      };
      const order = orders[normalized];
      if (!order) throw new Error('invalid');
      [fields.sort, fields.direction] = order;
    } else if (key === 'rating') {
      const ratings = { s: 'safe', safe: 'safe', q: 'questionable', questionable: 'questionable', e: 'explicit', explicit: 'explicit', all: 'all' } as const;
      const normalized = value.toLowerCase();
      if (!Object.hasOwn(ratings, normalized)) throw new Error('invalid');
      fields.rating = ratings[normalized as keyof typeof ratings];
    } else if (key === 'date') {
      const bounds = value.split('..');
      if (bounds.length > 2 || !bounds[0] && !bounds[1]) throw new Error('discovery_date');
      fields.dateRange = parseDateRange(bounds[0], bounds.length === 1 ? bounds[0] : bounds[1]);
    } else if (key === 'user') {
      if (new TextEncoder().encode(value).length > 128 || /^[-~]/.test(value) || /[\s\x00-\x1f\x7f:*~"\\]/u.test(value)) throw new Error('invalid');
      fields.uploader = value;
    } else if (key === 'limit') {
      if (!/^\d+$/.test(value) || Number(value) < 1 || Number(value) > 48) throw new Error('query_limit');
      fields.limit = Number(value);
    } else if (['score', 'width', 'height', 'ratio'].includes(key)) {
      const parser = key === 'score' ? parseScoreRange : key === 'ratio' ? parseAspectRange : parseDimensionRange;
      const range = parseRange(value, parser, key === 'ratio' ? 0.001 : 1);
      if (key === 'score') fields.aggregateScore = range;
      else if (key === 'ratio') fields.aspectRatio = range;
      else if (key === 'width') fields.width = range;
      else fields.height = range;
    } else throw new Error('invalid');
  }
  if (fields.discovery && fields.dateRange) throw new Error('discovery_date');
  return { ...fields, ...parseTagSearch(tags.join(' '), maxTags) };
}

/** 输入框回显已应用条件；使用同一解析器可往返的规范表达式。 */
export function formatSearchSyntax(spec: SearchSpec): string {
  const parts = [formatTagSearch({tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? []})];
  for (const [key, range] of [['score', spec.aggregateScore], ['width', spec.width], ['height', spec.height], ['ratio', spec.aspectRatio]] as const) {
    if (!range || range.min == null && range.max == null) continue;
    const value = range.min != null && range.min === range.max ? String(range.min)
      : range.min == null ? `<=${range.max}` : range.max == null ? `>=${range.min}` : `${range.min}..${range.max}`;
    parts.push(`${key}:${value}`);
  }
  if (spec.dateRange) parts.push(`date:${formatDate(spec.dateRange.min)}..${formatDate(spec.dateRange.max)}`);
  if (spec.uploader) parts.push(`user:${spec.uploader}`);
  if (spec.rating !== 'all') parts.push(`rating:${spec.rating}`);
  if (spec.limit !== 24) parts.push(`limit:${spec.limit}`);
  const discovery = spec.discovery;
  const ascending = spec.direction === 'asc';
  const order = discovery?.kind === 'recent' ? 'popular_recent'
    : discovery?.kind === 'calendar' ? `popular_legacy_${discovery.period}@${dateInput(discovery)}`
    : discovery?.kind === 'rankedPeriod' ? `popular_${discovery.period}@${dateInput(discovery)}`
    : spec.sort === 'score' ? ascending ? 'score_asc' : 'score'
    : spec.sort === 'area' ? ascending ? 'mpixels_asc' : 'mpixels'
    : spec.sort === 'ratio' ? ascending ? 'landscape_asc' : 'landscape' : spec.sort === 'random' || discovery?.kind === 'random' ? 'random'
    : ascending ? 'id' : null;
  if (order) parts.push(`order:${order}`);
  return parts.filter(Boolean).join(' ');
}

function parseRange(value: string, parser: (a: string, b: string) => QueryRange | null, step: number): QueryRange | null {
  if (value.includes('..')) {
    const parts = value.split('..');
    if (parts.length !== 2 || !parts[0] && !parts[1]) throw new Error('invalid');
    return parser(parts[0], parts[1]);
  }
  const match = /^(>=|<=|>|<|=)?(-?\d+(?:\.\d{1,3})?)$/.exec(value);
  if (!match) throw new Error('invalid');
  const [, operator, number] = match;
  if (step === 1 && !/^-?\d+$/.test(number)) throw new Error('invalid');
  const shift = (delta: number) => String(Math.round((Number(number) + delta) * 1000) / 1000);
  if (operator === '>') return parser(shift(step), '');
  if (operator === '<') return parser('', shift(-step));
  if (operator === '>=') return parser(number, '');
  if (operator === '<=') return parser('', number);
  return parser(number, number);
}
