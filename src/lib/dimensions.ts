import type { QueryRange, SearchSpec } from './contracts';

export function parseDimensionRange(minimum: string, maximum: string): QueryRange | null {
  const bound = (input: string): number | null => {
    const value = input.trim();
    if (!value) return null;
    if (!/^\d+$/.test(value)) throw new Error('dimension_range');
    const result = Number(value);
    if (!Number.isSafeInteger(result) || result < 1 || result > 100_000) throw new Error('dimension_range');
    return result;
  };
  const min = bound(minimum), max = bound(maximum);
  if (min !== null && max !== null && min > max) throw new Error('dimension_range');
  return min === null && max === null ? null : { min, max };
}

export function dimensionsLabel(spec: Pick<SearchSpec, 'width' | 'height'>): string {
  const label = (name: string, range?: QueryRange | null) => !range ? ''
    : range.min != null && range.min === range.max ? `${name} = ${range.min}px`
    : `${name} ${range.min ?? '不限'} ～ ${range.max ?? '不限'}px`;
  return [label('宽', spec.width), label('高', spec.height)].filter(Boolean).join(' · ');
}
