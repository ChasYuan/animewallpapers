import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CARD_HEIGHT, GRID_GAP, columnsFor, gridWindow, resizedScrollTop } from '../src/lib/grid.ts';

test('千条窗口覆盖可见行且挂载量不随浏览历史增长', () => {
  const stride = CARD_HEIGHT + GRID_GAP;
  for (const columns of [1, 2, 5, 10]) {
    for (const height of [160, 500, 1080]) {
      const maxMounted = (Math.ceil(height / stride) + 3) * columns;
      const totalHeight = gridWindow(1000, columns, height, 0).totalHeight;
      for (let top = 0; top <= totalHeight; top += 37) {
        const window = gridWindow(1000, columns, height, top);
        const clamped = Math.min(top, Math.max(0, totalHeight - height));
        const firstVisible = Math.floor(clamped / stride) * columns;
        assert.ok(window.start <= firstVisible);
        assert.ok(window.end >= Math.min(1000, Math.ceil((clamped + height) / stride) * columns));
        assert.ok(window.end - window.start <= maxMounted);
        assert.ok(window.start >= 0 && window.end <= 1000);
      }
    }
  }
});

test('空列表、末行不足及过度滚动没有额外占位或越界', () => {
  assert.deepEqual(gridWindow(0, 4, 400, 1000), { start: 0, end: 0, offset: 0, totalHeight: 0 });
  const window = gridWindow(3, 4, 400, 10000);
  assert.equal(window.totalHeight, CARD_HEIGHT);
  assert.equal(window.start, 0);
  assert.equal(window.end, 3);
  const bottom = gridWindow(1000, 3, 400, 1e9);
  assert.equal(bottom.end, 1000);
});

test('换列数保留原首行图片锚点和行内偏移', () => {
  const stride = CARD_HEIGHT + GRID_GAP;
  assert.equal(columnsFor(0), 1);
  assert.equal(columnsFor(389), 1);
  assert.equal(columnsFor(390), 2);
  const top = 10 * stride + 23;
  assert.equal(resizedScrollTop(top, 5, 2), 25 * stride + 23);
  assert.equal(resizedScrollTop(top, 5, 5), top);
});
