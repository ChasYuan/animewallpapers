import type { QueryRange, SearchSpec } from './contracts';
import { parseTagSearch, isQueryField } from './search.ts';
import { parseScoreRange } from './score-range.ts';
import { parseDimensionRange } from './dimensions.ts';
import { parseAspectRange } from './aspect-range.ts';

// 元标签只映射到既有、经后端校验的查询字段，不透传远端语法。
export function parseSearchSyntax(input: string, maxTags = 2): Partial<SearchSpec> & { tags: string[]; excludedTags: string[] } {
  const fields: Partial<SearchSpec> = {}, tags: string[] = [], seen = new Set<string>();
  for (const token of input.trim().split(/\s+/).filter(Boolean)) {
    if (!token.includes(':') || !isQueryField(token.replace(/^-/, ''))) { tags.push(token); continue; }
    const [key, value, extra] = token.split(':');
    if (!value || extra !== undefined || seen.has(key)) throw new Error('invalid');
    seen.add(key);
    if (key === 'order') {
      const orders: Record<string, [NonNullable<SearchSpec['sort']>, 'asc' | 'desc']> = {
        random: ['random', 'desc'], score: ['score', 'desc'], score_asc: ['score', 'asc'], id: ['latest', 'asc'], id_desc: ['latest', 'desc'],
        mpixels: ['area', 'desc'], mpixels_asc: ['area', 'asc'], landscape: ['ratio', 'desc'],
      };
      const order = orders[value];
      if (!order) throw new Error('invalid');
      [fields.sort, fields.direction] = order;
    } else if (key === 'rating') {
      const ratings = { s: 'safe', safe: 'safe', q: 'questionable', questionable: 'questionable', e: 'explicit', explicit: 'explicit', all: 'all' } as const;
      if (!Object.hasOwn(ratings, value)) throw new Error('invalid');
      fields.rating = ratings[value as keyof typeof ratings];
    } else if (['score', 'width', 'height', 'ratio'].includes(key)) {
      const parser = key === 'score' ? parseScoreRange : key === 'ratio' ? parseAspectRange : parseDimensionRange;
      const range = parseRange(value, parser, key === 'ratio' ? 0.001 : 1);
      if (key === 'score') fields.aggregateScore = range;
      else if (key === 'ratio') fields.aspectRatio = range;
      else if (key === 'width') fields.width = range;
      else fields.height = range;
    } else throw new Error('invalid');
  }
  return { ...fields, ...parseTagSearch(tags.join(' '), maxTags) };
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
  parser(number, number);
  const shift = (delta: number) => String(Math.round((Number(number) + delta) * 1000) / 1000);
  if (operator === '>') return parser(shift(step), '');
  if (operator === '<') return parser('', shift(-step));
  if (operator === '>=') return parser(number, '');
  if (operator === '<=') return parser('', number);
  return parser(number, number);
}
