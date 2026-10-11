export const CARD_HEIGHT = 264;
export const GRID_GAP = 10;
export const MIN_CARD_WIDTH = 190;
export const densityGeometry = {
  compact: { width: 150, height: 210 },
  standard: { width: MIN_CARD_WIDTH, height: CARD_HEIGHT },
  spacious: { width: 250, height: 330 },
};
const OVERSCAN_ROWS = 1;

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
