import type { QueryRange } from './contracts';

export function parseScoreRange(minimum: string, maximum: string): QueryRange | null {
  const bound = (input: string): number | null => {
    const value = input.trim();
    if (!value) return null;
    if (!/^-?\d+$/.test(value)) throw new Error('score_range');
    const result = Number(value);
    if (!Number.isSafeInteger(result) || Math.abs(result) > 1_000_000_000) throw new Error('score_range');
    return result;
  };
  const min = bound(minimum), max = bound(maximum);
  if (min !== null && max !== null && min > max) throw new Error('score_range');
  return min === null && max === null ? null : { min, max };
}

export function scoreRangeLabel(range?: QueryRange | null): string {
  if (!range) return '';
  if (range.min != null && range.min === range.max) return `总分 = ${range.min}`;
  return `总分 ${range.min ?? '不限'} ～ ${range.max ?? '不限'}`;
}
