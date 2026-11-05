import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { calendarDate, popularDiscovery, rankedDiscovery, discoveryLabel, dateInput, siteToday, rankingToday, legacyRankingAlternative } from '../src/lib/discovery.ts';
import { restoredSearch, startupSearch } from '../src/lib/saved-search.ts';
import type { Discovery, SearchSpec } from '../src/lib/contracts.ts';

test('旧热门明确另开UTC排行，原日期／分级／书签对象保持不变，近期不伪装成等价24小时窗口',()=>{
  for(const period of ['recent','day','week','month'] as const) {
    const original:SearchSpec={site:'yandere',rating:'safe',page:1,limit:40,discovery:popularDiscovery(period,'2024-02-29')};
    const before=structuredClone(original);
    const next=legacyRankingAlternative(original,'2026-11-03')!;
    assert.deepEqual(original,before);
    assert.equal(next.rating,'safe');assert.equal(next.limit,24);assert.equal(next.sort,'score');
    assert.equal(next.discovery?.kind,'rankedPeriod');
    assert.equal(dateInput(next.discovery!),period==='recent'?'2026-11-03':'2024-02-29');
    assert.match(discoveryLabel(next),/UTC/);
    if(next.discovery?.kind==='rankedPeriod')next.discovery.date.day=1;
    assert.deepEqual(original,before);
  }
  assert.equal(legacyRankingAlternative({site:'yandere',rating:'all',page:1,limit:24}),null);
});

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

test('时段评分排行使用UTC日历，旧热门规则保留原语义，恢复时深复制日期', () => {
  assert.equal(rankingToday(Date.parse('2026-10-11T16:00:00Z')), '2026-10-11');
  for (const period of ['day','week','month'] as const) {
    const discovery=rankedDiscovery(period,'2026-10-10');
    const stored: SearchSpec={site:'yandere',rating:'explicit',page:2,limit:24,sort:'score',direction:'desc',discovery};
    const restored=restoredSearch(stored,'safe');
    assert.equal(restored.page,1); assert.equal(restored.rating,'safe');
    assert.equal(restored.sort,'score'); assert.equal(restored.direction,'desc');
    assert.equal(dateInput(discovery),'2026-10-10');
    assert.match(discoveryLabel({discovery}),/UTC/);
    assert.doesNotMatch(discoveryLabel({discovery}),/旧源站/);
    if (restored.discovery?.kind==='rankedPeriod') {
      restored.discovery.date.day=20;
      assert.equal(dateInput(discovery),'2026-10-10');
    } else assert.fail('恢复后的排行类型丢失');
  }
  assert.match(discoveryLabel({discovery:rankedDiscovery('week','2026-01-01')}),/2025-12-29～2026-01-04 \(UTC\)/);
  assert.match(discoveryLabel({discovery:popularDiscovery('day','2026-10-10')}),/旧源站热门.*\+09:00/);
  assert.match(discoveryLabel({discovery:popularDiscovery('recent','')}),/^旧源站热门/);
});

test('周期页签从当前往前，跨年／闰年／月末不溢出且有界', async () => {
  const {periodTabs, parseDateRange} = await import('../src/lib/discovery.ts');
  assert.equal(periodTabs('year',0,'2024-02-29')[1].value,'2023-01-01');
  assert.equal(periodTabs('month',0,'2024-03-31')[1].value,'2024-02-01');
  assert.equal(periodTabs('week',0,'2026-01-01')[0].value,'2025-12-29');
  assert.equal(periodTabs('day',8,'2026-01-09')[0].value,'2026-01-01');
  assert.equal(periodTabs('year',0,'1971-01-01').length,2);
  assert.throws(() => parseDateRange('2026-03-01','2026-02-28'));
  assert.throws(() => parseDateRange('2026-02-29',''));
  const stored: SearchSpec = {site:'yandere',rating:'all',page:1,limit:24,sort:'random',dateRange:parseDateRange('2024-02-29','2024-03-01')};
  const restored = restoredSearch(stored,'safe');
  assert.deepEqual(restored.dateRange,stored.dateRange);
  restored.dateRange!.min!.day = 1;
  assert.equal(stored.dateRange!.min!.day,29);
});
