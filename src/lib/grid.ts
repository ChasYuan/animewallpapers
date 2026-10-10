export const CARD_HEIGHT = 264;
export const GRID_GAP = 10;
export const MIN_CARD_WIDTH = 190;
const OVERSCAN_ROWS = 1;

export function columnsFor(width: number): number {
  return Math.max(1, Math.floor((width + GRID_GAP) / (MIN_CARD_WIDTH + GRID_GAP)));
}

export function gridWindow(count: number, columns: number, height: number, scrollTop: number) {
  const stride = CARD_HEIGHT + GRID_GAP;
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
  };
}

export function resizedScrollTop(scrollTop: number, oldColumns: number, newColumns: number) {
  const stride = CARD_HEIGHT + GRID_GAP;
  const row = Math.floor(scrollTop / stride);
  const anchor = row * oldColumns;
  return Math.floor(anchor / newColumns) * stride + scrollTop % stride;
}
