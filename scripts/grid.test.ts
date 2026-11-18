import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CARD_HEIGHT, GRID_GAP, columnsFor, densityGeometry, gridWindow, resizedScrollTop, keyboardIndex, scrollToIndex, wheelPosition } from '../src/lib/grid.ts';

test('高刷新率滚轮在有限帧内结束，途中反向可达新目标', () => {
  for (const hz of [60, 144, 160, 240]) {
    let position = 0;
    for (let frame = 0; frame < hz; frame++) position = wheelPosition(position, 120, 1000 / hz);
    assert.equal(position, 120);
    position = wheelPosition(position, 240, 1000 / hz);
    for (let frame = 0; frame < hz; frame++) position = wheelPosition(position, 0, 1000 / hz);
    assert.equal(position, 0);
  }
});

test('键盘逐图、行首尾、列表首尾与不完整末行不越界', () => {
  const move = (index: number, key: string, whole = false) => keyboardIndex(index, 12, 5, 600, 274, key, whole);
  assert.equal(move(2, 'ArrowUp'), 2);
  assert.equal(move(7, 'ArrowUp'), 2);
  assert.equal(move(7, 'ArrowDown'), 11);
  assert.equal(move(10, 'ArrowDown'), 10);
  assert.equal(move(4, 'ArrowRight'), 5);
  assert.equal(move(0, 'ArrowLeft'), 0);
  assert.equal(move(11, 'ArrowRight'), 11);
  assert.equal(move(7, 'Home'), 5);
  assert.equal(move(7, 'End'), 9);
  assert.equal(move(10, 'End'), 11);
  assert.equal(move(7, 'Home', true), 0);
  assert.equal(move(7, 'End', true), 11);
  assert.equal(move(7, 'Enter'), null);
  assert.equal(keyboardIndex(0, 0, 1, 600, 274, 'ArrowDown'), null);
});

test('键盘翻屏保留列位置，顶部／底部与短窗口有界', () => {
  assert.equal(keyboardIndex(22, 1000, 5, 600, 274, 'PageDown'), 32);
  assert.equal(keyboardIndex(22, 1000, 5, 600, 274, 'PageUp'), 12);
  assert.equal(keyboardIndex(7, 1000, 5, 600, 274, 'PageUp'), 2);
  assert.equal(keyboardIndex(992, 1000, 5, 600, 274, 'PageDown'), 997);
  assert.equal(keyboardIndex(2, 1000, 5, 100, 274, 'PageDown'), 7);
  for (const count of [1, 3, 12, 1000]) for (const columns of [1, 3, 5, 10]) for (let index = 0; index < count; index++) {
    for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown']) {
      const result = keyboardIndex(index, count, columns, 600, 274, key)!;
      assert.ok(result >= 0 && result < count);
    }
  }
});

test('键盘目标滚动后位于挂载窗口，所有密度下只做必要滚动且不扩大挂载', () => {
  assert.equal(scrollToIndex(0, 1000, 5, 600, 0), 0);
  assert.equal(scrollToIndex(7, 1000, 5, 600, 23), 23);
  assert.equal(scrollToIndex(0, 0, 1, 600, 0), 0);
  for (const geometry of Object.values(densityGeometry)) for (const columns of [1, 3, 5, 10]) for (const height of [100, 600, 1080]) {
    for (const index of [0, 1, 49, 501, 999]) for (const original of [0, 1000, 1e9]) {
      const top = scrollToIndex(index, 1000, columns, height, original, geometry.height);
      const window = gridWindow(1000, columns, height, top, geometry.height);
      assert.ok(window.start <= index && index < window.end);
      assert.ok(window.end - window.start <= (Math.ceil(height / (geometry.height + GRID_GAP)) + 3) * columns);
      const rowTop = Math.floor(index / columns) * (geometry.height + GRID_GAP);
      if (height >= geometry.height) { assert.ok(rowTop >= top); assert.ok(rowTop + geometry.height <= top + height); }
    }
  }
});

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
        assert.equal(window.visibleStart, firstVisible);
        assert.equal(window.visibleEnd, Math.min(1000, Math.ceil((clamped + height) / stride) * columns));
        assert.ok(window.start <= window.visibleStart && window.visibleEnd <= window.end);
      }
    }
  }
});

test('空列表、末行不足及过度滚动没有额外占位或越界', () => {
  assert.deepEqual(gridWindow(0, 4, 400, 1000), { start: 0, end: 0, offset: 0, totalHeight: 0, visibleStart: 0, visibleEnd: 0 });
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

test('三档密度可见窗口有界，改变行高与列数保留首行图片及行内比例', () => {
  for (const old of Object.values(densityGeometry)) {
    const oldColumns = columnsFor(1000, old.width);
    const oldStride = old.height + GRID_GAP;
    for (const next of Object.values(densityGeometry)) {
      const columns = columnsFor(1000, next.width);
      const stride = next.height + GRID_GAP;
      const anchor = 10 * oldColumns;
      const top = resizedScrollTop(10 * oldStride + oldStride / 4, oldColumns, columns, oldStride, stride);
      assert.equal(Math.floor(top / stride), Math.floor(anchor / columns));
      assert.equal(top % stride, stride / 4);
      const window = gridWindow(1000, columns, 600, top, next.height);
      assert.ok(window.start <= anchor && window.end > anchor);
      assert.ok(window.end - window.start <= (Math.ceil(600 / stride) + 3) * columns);
    }
  }
});
