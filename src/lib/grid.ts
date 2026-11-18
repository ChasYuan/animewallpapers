export const CARD_HEIGHT = 264;
export const GRID_GAP = 10;
export const MIN_CARD_WIDTH = 190;
export const densityGeometry = {
  compact: { width: 220, height: 170 },
  standard: { width: 280, height: 220 },
  spacious: { width: 350, height: 270 },
};
const OVERSCAN_ROWS = 1;

// 动画保留小数位置，避免高刷新率下每帧位移被 scrollTop 取整而永远到不了终点。
export function wheelPosition(position: number, target: number, elapsedMs: number) {
  const remaining = target - position;
  if (Math.abs(remaining) < 2) return target;
  return position + remaining * (1 - Math.exp(-Math.min(elapsedMs, 50) / 55));
}

export function columnsFor(width: number, cardWidth = MIN_CARD_WIDTH): number {
  return Math.max(1, Math.floor((width + GRID_GAP) / (cardWidth + GRID_GAP)));
}

export function gridWindow(count: number, columns: number, height: number, scrollTop: number, cardHeight = CARD_HEIGHT) {
  const stride = cardHeight + GRID_GAP;
  const rows = Math.ceil(count / columns);
  const totalHeight = Math.max(0, rows * stride - GRID_GAP);
  const top = Math.max(0, Math.min(scrollTop, Math.max(0, totalHeight - height)));
  const firstRow = Math.max(0, Math.floor(top / stride) - OVERSCAN_ROWS);
  const lastRow = Math.min(rows, Math.ceil((top + height) / stride) + OVERSCAN_ROWS);
  return {
    start: Math.min(count, firstRow * columns),
    end: Math.min(count, lastRow * columns),
    offset: firstRow * stride,
    totalHeight,
    visibleStart: Math.min(count, Math.floor(top / stride) * columns),
    visibleEnd: Math.min(count, Math.ceil((top + height) / stride) * columns),
  };
}

export function resizedScrollTop(scrollTop: number, oldColumns: number, newColumns: number, oldStride = CARD_HEIGHT + GRID_GAP, newStride = oldStride) {
  const row = Math.floor(scrollTop / oldStride);
  const anchor = row * oldColumns;
  return Math.floor(anchor / newColumns) * newStride + (scrollTop % oldStride) / oldStride * newStride;
}

export function keyboardIndex(index: number, count: number, columns: number, height: number, stride: number, key: string, wholeList = false): number | null {
  if (count <= 0) return null;
  const current = Math.max(0, Math.min(count - 1, index));
  const row = Math.floor(current / columns) * columns;
  const page = Math.max(1, Math.floor(height / stride)) * columns;
  const target = key === 'ArrowLeft' ? current - 1 : key === 'ArrowRight' ? current + 1
    : key === 'ArrowUp' ? row === 0 ? current : current - columns
    : key === 'ArrowDown' ? row + columns >= count ? current : current + columns
    : key === 'Home' ? wholeList ? 0 : row
    : key === 'End' ? wholeList ? count - 1 : row + columns - 1
    : key === 'PageUp' ? Math.max(0, row - page) + current % columns
    : key === 'PageDown' ? Math.min(Math.floor((count - 1) / columns) * columns, row + page) + current % columns : null;
  return target === null ? null : Math.max(0, Math.min(count - 1, target));
}

export function scrollToIndex(index: number, count: number, columns: number, height: number, scrollTop: number, cardHeight = CARD_HEIGHT): number {
  if (count <= 0) return 0;
  const stride = cardHeight + GRID_GAP;
  const top = Math.floor(Math.max(0, Math.min(count - 1, index)) / columns) * stride;
  const bottom = top + cardHeight;
  const next = top < scrollTop || cardHeight > height ? top : bottom > scrollTop + height ? bottom - height : scrollTop;
  const total = Math.ceil(count / columns) * stride - GRID_GAP;
  return Math.max(0, Math.min(next, Math.max(0, total - height)));
}
