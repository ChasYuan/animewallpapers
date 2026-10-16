import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Rating, SearchSpec } from '../src/lib/contracts.ts';
import { restoredSearch, startupSearch } from '../src/lib/saved-search.ts';

test('启动优先首页，取消后恢复最近查询，无记录时保持默认；分级／页码始终受当前设置约束', () => {
  const home: SearchSpec = { site: 'yandere', rating: 'explicit', page: 8, limit: 48, tags: ['tattoo'] };
  home.direction = 'asc';
  home.sort = 'score';
  home.aggregateScore = { min: 3, max: 11 };
  const recent: SearchSpec = { site: 'konachan', rating: 'all', page: 9, limit: 24 };
  const selected = startupSearch({ homeSearch: home, lastSearch: recent, rating: 'safe' });
  assert.equal(selected?.site, 'yandere');
  assert.equal(selected?.rating, 'safe');
  assert.equal(selected?.page, 1);
  assert.equal(selected?.limit, 48);
  assert.equal(selected?.direction, 'asc');
  assert.equal(selected?.sort, 'score');
  assert.deepEqual(selected?.aggregateScore, { min: 3, max: 11 });
  if (selected?.aggregateScore) selected.aggregateScore.min = 9;
  assert.equal(home.aggregateScore.min, 3);
  assert.equal(startupSearch({ homeSearch: { ...home, sort: 'area' }, lastSearch: recent, rating: 'safe' })?.sort, 'area');
  assert.equal(startupSearch({ homeSearch: { ...home, sort: 'ratio', direction: 'desc' }, lastSearch: recent, rating: 'safe' })?.sort, 'ratio');
  selected?.tags?.push('landscape');
  assert.deepEqual(home.tags, ['tattoo']);
  assert.equal(startupSearch({ homeSearch: null, lastSearch: recent, rating: 'safe' })?.site, 'konachan');
  assert.equal(startupSearch({ homeSearch: null, lastSearch: null, rating: 'all' }), null);
});

test('应用保存搜索始终服从当前分级，从第一页开始并保留站点／查询／限额', () => {
  const ratings: Rating[] = ['all', 'safe', 'questionable', 'explicit'];
  for (const site of ['yandere', 'konachan'] as const) {
    for (const stored of ratings) {
      for (const current of ratings) {
        for (const sort of ['latest', 'score', 'area', 'ratio'] as const) {
          const spec: SearchSpec = { site, rating: stored, page: 99, limit: 48, tags: ['tattoo'], excludedTags: ['genshin_impact'], sort, direction: 'desc', discovery: { kind: 'latest' } };
          const restored = restoredSearch(spec, current);
          assert.equal(restored.rating, current);
          assert.equal(restored.page, 1);
          assert.equal(restored.site, site);
          assert.equal(restored.limit, 48);
          assert.deepEqual(restored.tags, spec.tags);
          assert.deepEqual(restored.excludedTags, spec.excludedTags);
          assert.equal(restored.sort, sort);
          assert.equal(spec.page, 99);
          assert.equal(spec.rating, stored);
        }
      }
    }
  }
});

test('应用时的标签数组独立于保存记录，空查询使用空数组', () => {
  const spec: SearchSpec = { site: 'yandere', rating: 'all', page: 1, limit: 24, tags: ['tattoo'], excludedTags: ['genshin_impact'] };
  const restored = restoredSearch(spec, 'safe');
  restored.tags?.push('landscape');
  restored.excludedTags?.pop();
  assert.deepEqual(spec.tags, ['tattoo']);
  assert.deepEqual(spec.excludedTags, ['genshin_impact']);
  const empty = restoredSearch({ site: 'konachan', rating: 'all', page: 1, limit: 24 }, 'safe');
  assert.deepEqual(empty.tags, []);
  assert.deepEqual(empty.excludedTags, []);
});

test('尺寸恢复保留当前分级和查询组合，范围对象独立', () => {
  const stored: SearchSpec={site:'yandere',rating:'explicit',page:9,limit:24,width:{min:2400,max:4000},height:{min:2000,max:4100},aggregateScore:{min:3,max:11},tags:['tattoo']};
  const restored=restoredSearch(stored,'safe');
  assert.equal(restored.page,1);assert.equal(restored.rating,'safe');
  assert.deepEqual(restored.width,stored.width);assert.deepEqual(restored.height,stored.height);
  if(restored.width)restored.width.min=1;if(restored.height)restored.height.max=2;
  assert.equal(stored.width?.min,2400);assert.equal(stored.height?.max,4100);
});

test('站点比例恢复保留组合和当前分级，范围对象独立', () => {
  const spec:SearchSpec={site:'yandere',rating:'explicit',page:9,limit:24,aspectRatio:{min:0.5,max:2},width:{min:2400,max:4000},aggregateScore:{min:3,max:11},tags:['tattoo']};
  const restored=restoredSearch(spec,'safe');assert.equal(restored.page,1);assert.equal(restored.rating,'safe');assert.deepEqual(restored.aspectRatio,spec.aspectRatio);
  if(restored.aspectRatio)restored.aspectRatio.min=1.778;assert.equal(spec.aspectRatio?.min,0.5);
  assert.deepEqual(restored.width,spec.width);assert.deepEqual(restored.aggregateScore,spec.aggregateScore);
});
