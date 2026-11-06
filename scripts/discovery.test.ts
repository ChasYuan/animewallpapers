import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { calendarDate, popularDiscovery, rankedDiscovery, discoveryLabel, dateInput, siteToday, rankingToday, legacyRankingAlternative } from '../src/lib/discovery.ts';
import { restoredSearch, startupSearch } from '../src/lib/saved-search.ts';
import type { Discovery, SearchSpec } from '../src/lib/contracts.ts';
import { DiscoveryCache, DISCOVERY_CACHE_MS, discoveryCacheKey } from '../src/lib/discovery-cache.ts';
import type { BrowsingState } from '../src/lib/navigation.ts';
import { proxy } from 'svelte/internal/client';

function cachedDiscovery(site: 'yandere' | 'konachan' = 'yandere', id = 1): BrowsingState {
  return {id, spec:{site,rating:'all',page:1,limit:24,sort:'latest',direction:'desc',discovery:{kind:'latest'}},
    fetchedAt:1000,cacheEpoch:0,mode:'live',connection:'auto',path:'api',fallback:null,
    windows:[{page:1,ids:[42]}],canNext:true,visiblePage:1,position:{scrollTop:100,activeIndex:0},selectedIndex:null};
}
test('发现缓存保持首次读取时间，五分钟到期，读取和复制不延长寿命',()=>{
  let now=1000;const cache=new DiscoveryCache(()=>now), view=cachedDiscovery();
  cache.remember(view);view.position.scrollTop=999;
  now+=DISCOVERY_CACHE_MS-1;
  const value=cache.get(view.spec,'live','auto');assert.equal(value?.position.scrollTop,100);
  assert.equal(value?.fetchedAt,1000);
  now++;assert.equal(cache.get(view.spec,'live','auto'),null);
});
test('真实Svelte导航代理可写入缓存，返回的嵌套位置和日期不与导航栈共享',()=>{
  const cache=new DiscoveryCache(()=>1000),view=proxy(cachedDiscovery());
  view.spec.sort='score';view.spec.discovery=rankedDiscovery('week','2026-11-06');
  cache.remember(view);
  const copy=cache.get(view.spec,'live','auto');assert.ok(copy);
  copy.position.scrollTop=500;copy.windows[0].ids[0]=99;
  if(copy.spec.discovery?.kind==='rankedPeriod')copy.spec.discovery.date.day=1;
  assert.equal(view.position.scrollTop,100);assert.equal(view.windows[0].ids[0],42);
  assert.equal(cache.get(view.spec,'live','auto')?.position.scrollTop,100);
});
test('发现缓存按站点、分级、传输与热门时段隔离，随机／附加筛选不缓存',()=>{
  const cache=new DiscoveryCache(()=>1000),view=cachedDiscovery();cache.remember(view);
  for(const spec of [{...view.spec,site:'konachan' as const},{...view.spec,rating:'safe' as const}])
    assert.equal(cache.get(spec,'live','auto'),null);
  assert.equal(cache.get(view.spec,'live','api'),null);
  for(const change of [{tags:['tag']},{excludedTags:['tag']},{uploader:'user'},{sort:'random' as const},
    {discovery:{kind:'random' as const}},{width:{min:100}},{dateRange:{min:'2026-11-06'}},{limit:48}])
    assert.equal(discoveryCacheKey({...view.spec,...change},'live','auto'),null);
  const ranked={...view.spec,sort:'score' as const,discovery:rankedDiscovery('day','2026-11-06')};
  cache.remember({...view,id:2,spec:ranked});
  assert.equal(cache.get({...ranked,discovery:rankedDiscovery('week','2026-11-06')},'live','auto'),null);
  assert.equal(cache.get({...ranked,page:5},'live','auto')?.id,2);
});
test('账号变化／刷新撤销缓存代次，旧导航快照不能重新进入缓存，另一站可独立保留',()=>{
  const cache=new DiscoveryCache(()=>1000),y=cachedDiscovery(),k=cachedDiscovery('konachan',2);
  cache.remember(y);cache.remember(k);cache.clear('yandere');cache.remember(y);
  assert.equal(cache.get(y.spec,'live','auto'),null);assert.equal(cache.matches(y,y.spec,'live','auto'),false);
  assert.equal(cache.get(k.spec,'live','auto')?.id,2);
  cache.remember({...y,cacheEpoch:cache.epoch('yandere')});assert.equal(cache.get(y.spec,'live','auto')?.id,1);
  cache.clear();assert.equal(cache.get(k.spec,'live','auto'),null);
});
test('发现缓存最多四项且保留ID不突破既有20项预算，优先导航历史',()=>{
  const cache=new DiscoveryCache(()=>1000),view=cachedDiscovery();
  const views=Array.from({length:5},(_,i)=>({...view,id:i+1,spec:{...view.spec,sort:'score' as const,discovery:rankedDiscovery('day',`2026-11-0${i+1}`)}}));
  for(const value of views)cache.remember(value);
  assert.equal(cache.get(views[0].spec,'live','auto'),null);
  const ids=Array.from({length:20},(_,i)=>i+10);
  assert.deepEqual(cache.keepIds(ids),ids);
  assert.equal(cache.get(views[4].spec,'live','auto'),null);
});
test('空结果、离线回退和无资源快照不复用，不伪造尚未登记的新资源代次',()=>{
  for(const changes of [{id:undefined},{windows:[{page:1,ids:[]}]},{path:'offline' as const},{fallback:'failed'}]) {
    const cache=new DiscoveryCache(()=>1000),view={...cachedDiscovery(),...changes};cache.remember(view);
    assert.equal(cache.get(view.spec,'live','auto'),null);
  }
});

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
