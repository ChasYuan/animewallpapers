import { test } from 'node:test';
import assert from 'node:assert/strict';
import { calendarDate, popularDiscovery, discoveryLabel, dateInput, siteToday } from '../src/lib/discovery.ts';
import { restoredSearch, startupSearch } from '../src/lib/saved-search.ts';
import type { Discovery, SearchSpec } from '../src/lib/contracts.ts';

test('站点日期固定+09:00，日历解析拒绝非法／越界／格式不完整日期', () => {
  assert.equal(siteToday(Date.parse('2026-10-11T16:00:00Z')), '2026-10-12');
  assert.deepEqual(calendarDate('2024-02-29'), {year:2024,month:2,day:29});
  assert.deepEqual(calendarDate('9999-12-31'), {year:9999,month:12,day:31});
  for (const date of ['2026-02-29', '2100-02-29', '2026-04-31', '1969-12-31', '10000-01-01', '2026-1-1', '', '2026-10-00']) assert.throws(() => calendarDate(date));
});

test('四种周期独立构造，24h不依赖日期，周／月标签表示真实日历范围', () => {
  assert.deepEqual(popularDiscovery('recent', ''), {kind:'recent',hours:24});
  for (const period of ['day','week','month'] as const) {
    const discovery = popularDiscovery(period,'2026-10-10');
    assert.deepEqual(discovery,{kind:'calendar',period,date:{year:2026,month:10,day:10}});
    assert.equal(dateInput(discovery),'2026-10-10');
    assert.match(discoveryLabel({discovery}), /\+09:00/);
  }
  assert.match(discoveryLabel({discovery:popularDiscovery('week','2026-10-11')}), /2026-10-05～2026-10-11/);
  assert.match(discoveryLabel({discovery:popularDiscovery('week','2026-10-12')}), /2026-10-12～2026-10-18/);
  assert.match(discoveryLabel({discovery:popularDiscovery('week','9999-12-31')}), /9999-12-27～10000-01-02/);
  assert.match(discoveryLabel({discovery:popularDiscovery('month','2026-10-20')}), /2026-10 \(\+09:00\)/);
});

test('首页／历史恢复热门周期和日期，沿用当前分级并独立复制嵌套条件', () => {
  for (const period of ['recent','day','week','month'] as const) {
    const stored: SearchSpec = {site:'yandere',rating:'explicit',page:1,limit:40,discovery:popularDiscovery(period,'2026-10-10')};
    const restored = restoredSearch(stored,'safe');
    assert.equal(restored.rating,'safe'); assert.equal(restored.page,1); assert.equal(restored.limit,40);
    assert.deepEqual(restored.discovery,stored.discovery);
    assert.notEqual(restored.discovery,stored.discovery);
    assert.deepEqual(startupSearch({rating:'all',homeSearch:stored,lastSearch:null})?.discovery,stored.discovery);
    if (restored.discovery?.kind === 'calendar') {
      restored.discovery.date.day=20;
      assert.equal((stored.discovery as Extract<Discovery,{kind:'calendar'}>).date.day,10);
    }
  }
});
