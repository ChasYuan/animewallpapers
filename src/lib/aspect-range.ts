import type { QueryRange } from './contracts';

export function parseAspectRange(minimum: string, maximum: string): QueryRange | null {
  const bound = (input: string): number | null => {
    const value = input.trim();
    if (!value) return null;
    if (!/^\d+(?:\.\d{1,3})?$/.test(value)) throw new Error('aspect_range');
    const result = Number(value);
    if (!Number.isFinite(result) || result < 0.01 || result > 100) throw new Error('aspect_range');
    return result;
  };
  const min = bound(minimum), max = bound(maximum);
  if (min !== null && max !== null && min > max) throw new Error('aspect_range');
  return min === null && max === null ? null : { min, max };
}

export function aspectRangeLabel(range?: QueryRange | null): string {
  if (!range) return '';
  if (range.min != null && range.min === range.max) return `站点比例 = ${range.min}`;
  return `站点比例 ${range.min ?? '不限'} ～ ${range.max ?? '不限'}`;
}
