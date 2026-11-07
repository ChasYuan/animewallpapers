import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseSearchSyntax } from '../src/lib/search-syntax.ts';
import type { Rating, SearchSpec } from '../src/lib/contracts.ts';
import { searchBookmarkSpec, searchBookmarkName, searchBookmarkKey, restoredSearch, startupSearch, savedNameDrafts, savedActionFocus, validateSavedSearches, tagBookmarkSpec, tagBookmarkName, isTagBookmark, bookmarkEntries, bookmarkLabel, appliedBookmark, bookmarkOrder } from '../src/lib/saved-search.ts';

test('同名标签跨站共用名称，长标签显示完整且名称满足60字符限制', () => {
  for (const tag of ['sky', 'a'.repeat(128), '🌸'.repeat(32)]) {
    assert.equal(tagBookmarkName('yandere', tag), tagBookmarkName('konachan', tag));
    for (const site of ['yandere', 'konachan'] as const) {
      const name = tagBookmarkName(site, tag);
      assert.ok(Array.from(name).length <= 60);
      assert.equal(name.isWellFormed(), true);
      assert.deepEqual(tagBookmarkSpec(site, tag).tags, [tag]);
    }
  }
});

test('新标签收藏按站点保存单个标签，不携带组合或筛选，重开沿用当前分级', () => {
  for (const site of ['yandere', 'konachan'] as const) {
    const spec = tagBookmarkSpec(site, 'blue_hair');
    assert.equal(isTagBookmark(spec), true);
    assert.deepEqual(restoredSearch(spec, 'safe'), {
      site, rating: 'safe', page: 1, limit: 24, tags: ['blue_hair'], excludedTags: [],
      sort: 'latest', direction: 'desc', discovery: {kind: 'latest'},
      dateRange: null, width: null, height: null, aspectRatio: null, aggregateScore: null,
    });
    for (const patch of [
      {tags: ['blue_hair', 'sky']}, {excludedTags: ['sky']}, {rating: 'safe'},
      {width: {min: 1920}}, {height: {min: 1080}}, {aspectRatio: {min: 1.5}},
      {aggregateScore: {min: 10}}, {dateRange: {min: {year: 2026, month: 11, day: 5}, max: null}},
      {sort: 'score'}, {direction: 'asc'}, {uploader: 'someone'}, {limit: 48},
      {discovery: {kind: 'rankedPeriod', period: 'day', date: {year: 2026, month: 11, day: 5}}},
    ] satisfies Partial<SearchSpec>[]) assert.equal(isTagBookmark({...spec, ...patch}), false);
  }
});

test('大整数相邻规则保留独立草稿、当前操作与删除落点，不经Number往返', () => {
  const first='9007199254740992',second='9007199254740993';
  const before=[{id:first,name:'甲'},{id:second,name:'乙'}];
  const drafts=savedNameDrafts(before,{[first]:'甲草稿',[second]:'乙草稿'},before);
  assert.deepEqual(drafts,{[first]:'甲草稿',[second]:'乙草稿'});
  assert.deepEqual(savedNameDrafts(before,drafts,[{id:first,name:'新甲'},before[1]],first),{[first]:'新甲',[second]:'乙草稿'});
  assert.equal(savedActionFocus({kind:'rename',id:second,name:'新乙'},before,before),second);
  assert.equal(savedActionFocus({kind:'delete',id:first},before,[before[1]]),second);
});

test('规则回执接受64位字符串／旧安全数字，拒绝舍入、重复、越界与多首页', () => {
  const spec:SearchSpec={site:'yandere',rating:'all',page:1,limit:24};
  const item={id:'9223372036854775807',name:'最大标识',spec,isHome:false};
  assert.equal(validateSavedSearches([item])[0].id,item.id);
  assert.equal(validateSavedSearches([{...item,id:'1'}])[0].id,1);
  assert.equal(validateSavedSearches([{...item,id:1}])[0].id,1);
  for (const id of [9007199254740992,0,-1,'01','1]','9223372036854775808'])
    assert.throws(()=>validateSavedSearches([{...item,id}]));
  assert.throws(()=>validateSavedSearches([{...item,id:1},{...item,id:'1'}]));
  assert.throws(()=>validateSavedSearches([{...item,id:1,isHome:true},{...item,id:2,isHome:true}]));
  assert.throws(()=>validateSavedSearches(Array.from({length:21},(_,id)=>({...item,id:id+1}))));
});

test('规则删除后跟随原相邻条目，末项回上一条，空列表定位反馈', () => {
  const before = [1, 2, 3].map(id => ({id, name: String(id)}));
  assert.equal(savedActionFocus({kind:'delete',id:2}, before, [before[0], before[2]]),3);
  assert.equal(savedActionFocus({kind:'delete',id:3}, before, before.slice(0,2)),2);
  assert.equal(savedActionFocus({kind:'delete',id:1}, before.slice(0,1), []),null);
  assert.equal(savedActionFocus({kind:'delete',id:2}, before, [before[2],before[0]]),3);
});

test('新增只跟随唯一新身份，排序／重命名不按变动后的序号定位', () => {
  const before = [{id:1,name:'甲'}, {id:2,name:'乙'}], third = {id:3,name:'丙'};
  const spec:SearchSpec = {site:'yandere',rating:'all',page:1,limit:24};
  assert.equal(savedActionFocus({kind:'create',name:'丙',spec},before,[third,...before]),3);
  assert.equal(savedActionFocus({kind:'create',name:'丙',spec},before,before),null);
  assert.equal(savedActionFocus({kind:'create',name:'丙',spec},before,[...before,third,{id:4,name:'丁'}]),null);
  for (const action of [{kind:'move',id:2,direction:'up'},{kind:'rename',id:2,name:'新乙'},{kind:'replace',id:2,spec}] as const)
    assert.equal(savedActionFocus(action,before,[before[1],before[0]]),2);
});

test('取消首页定位原首页，已消失或不安全身份不进入DOM选择器', () => {
  const before = [{id:1,name:'甲',isHome:false},{id:2,name:'乙',isHome:true}];
  assert.equal(savedActionFocus({kind:'setHome',id:null},before,before.map(item=>({...item,isHome:false}))),2);
  assert.equal(savedActionFocus({kind:'setHome',id:1},before,before),1);
  assert.equal(savedActionFocus({kind:'rename',id:2,name:'新乙'},before,[before[0]]),null);
  for (const id of [0,-1,NaN,Infinity,1.5,Number.MAX_SAFE_INTEGER+1])
    assert.equal(savedActionFocus({kind:'rename',id,name:'新'},[{id,name:'旧'}],[{id,name:'新'}]),null);
});

test('刷新、排序、首页与新增规则均保留其他名称草稿，包括空草稿', () => {
  const previous = [{ id: 1, name: '甲' }, { id: 2, name: '乙' }];
  const drafts = { 1: '甲的修改', 2: '' };
  const next = [{ id: 2, name: '乙' }, { id: 1, name: '甲' }, { id: 3, name: '丙' }];
  assert.deepEqual(savedNameDrafts(previous, drafts, next), { 1: '甲的修改', 2: '', 3: '丙' });
  assert.deepEqual(drafts, { 1: '甲的修改', 2: '' });
});
test('只有成功重命名的本条接受服务端规范化，其他未提交名称保持', () => {
  const previous = [{ id: 1, name: '甲' }, { id: 2, name: '乙' }];
  assert.deepEqual(savedNameDrafts(previous, { 1: ' 新名称 ', 2: '另一草稿' }, [{ id: 1, name: '新名称' }, { id: 2, name: '乙' }], 1), { 1: '新名称', 2: '另一草稿' });
});
test('未编辑名称跟随权威刷新，已编辑名称不被外部变化覆盖，删除只去除对应草稿', () => {
  const previous = [{ id: 1, name: '甲' }, { id: 2, name: '乙' }, { id: 3, name: '丙' }];
  const next = [{ id: 1, name: '外部甲' }, { id: 2, name: '外部乙' }, { id: 4, name: '新条目' }];
  assert.deepEqual(savedNameDrafts(previous, { 1: '甲', 2: '用户草稿', 3: '被移除', 4: '过期孤立草稿' }, next), { 1: '外部甲', 2: '用户草稿', 4: '新条目' });
  assert.deepEqual(savedNameDrafts(previous, { 1: '草稿' }, []), {});
});

test('无首页使用yande.re默认排行，Konachan首页恢复公开搜索并保留全局分级', () => {
  const old: SearchSpec = { site: 'konachan', rating: 'explicit', page: 9, limit: 48, tags: ['tattoo'] };
  const selected=startupSearch({homeSearch:old,lastSearch:old,rating:'safe'});
  assert.equal(selected?.site,'konachan');assert.equal(selected?.rating,'safe');assert.equal(selected?.page,1);
  assert.deepEqual(selected?.tags,['tattoo']);assert.equal(old.page,9);assert.equal(old.rating,'explicit');
  const fallback=startupSearch({homeSearch:null,lastSearch:old,rating:'safe'});
  assert.equal(fallback?.site,'yandere');assert.equal(fallback?.rating,'safe');assert.equal(fallback?.limit,24);
  assert.equal(fallback?.discovery?.kind,'rankedPeriod');
});

test('收藏筛选设为首页后启动恢复规则，当前分级优先且重置页码', () => {
  const home: SearchSpec = {site:'yandere',rating:'explicit',page:8,limit:24,tags:['sky'],sort:'score',aggregateScore:{min:100}};
  const selected = startupSearch({rating:'safe',homeSearch:home,lastSearch:null});
  assert.equal(selected?.page,1); assert.equal(selected?.rating,'safe');
  assert.equal(selected?.sort,'score'); assert.deepEqual(selected?.tags,['sky']);
  assert.deepEqual(selected?.aggregateScore,{min:100}); assert.notEqual(selected?.tags,home.tags);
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

test('两站同名标签合并显示保留底层身份和主页，长标签不截短，自定义名称保留',()=>{
  const tag='a'.repeat(90),a={id:1,name:('yande.re · '+tag).slice(0,60),spec:tagBookmarkSpec('yandere',tag),isHome:false};
  const b={...a,id:'9007199254740993',name:('Konachan · '+tag).slice(0,60),spec:tagBookmarkSpec('konachan',tag),isHome:true};
  const entries=bookmarkEntries([a,b]);assert.equal(entries.length,1);assert.equal(entries[0].label,tag);assert.equal(entries[0].isHome,true);
  assert.deepEqual(entries[0].ids,[1,'9007199254740993']);assert.equal(bookmarkLabel({...a,name:'自定义'}),'自定义');
  assert.equal(appliedBookmark(a,'konachan').site,'konachan');assert.equal(a.spec.site,'yandere');
  const legacy={...a,id:4,spec:{...a.spec,tags:['a','b']}};assert.equal(appliedBookmark(legacy,'konachan').site,'yandere');
  assert.equal(bookmarkEntries([a,b,legacy]).length,2);
  assert.deepEqual(bookmarkOrder([a,b,legacy],a.id,'down'),[legacy.id,...[a.id,b.id]]);
  assert.equal(savedActionFocus({kind:'deleteMany',ids:[1,b.id]},[a,b,{...a,id:3}], [{...a,id:3}]),3);
});


test('纯score:>30可收藏并恢复，总分严格大于30不变成标签', () => {
  for (const site of ['yandere', 'konachan'] as const) {
    const input:SearchSpec={site,rating:'explicit',page:7,limit:24,sort:'latest',direction:'desc',discovery:{kind:'latest'},...parseSearchSyntax('score:>30')};
    const saved=searchBookmarkSpec(input);
    assert.deepEqual(saved.tags,[]); assert.deepEqual(saved.aggregateScore,{min:31,max:null});
    assert.equal(saved.page,1); assert.equal(saved.rating,'all'); assert.equal(isTagBookmark(saved),false);
    assert.match(searchBookmarkName(saved),/31/);
    const item={id:1,name:searchBookmarkName(saved),spec:saved,isHome:false};
    const restored=restoredSearch(appliedBookmark(item,site==='yandere'?'konachan':'yandere'),'safe');
    assert.equal(restored.site,site); assert.equal(restored.rating,'safe');
    assert.deepEqual(restored.aggregateScore,{min:31,max:null});
    saved.aggregateScore!.min=99; assert.equal(input.aggregateScore?.min,31);
  }
});

test('组合标签与排除、尺寸、排序均保存；纯单标签仍能跨站复用', () => {
  const source:SearchSpec={site:'konachan',rating:'safe',page:3,limit:48,sort:'score',direction:'asc',tags:['sky','blue_hair'],excludedTags:['monochrome'],width:{min:1920},height:{max:4000},aspectRatio:{min:1.7},dateRange:{min:{year:2026,month:11,day:7},max:null},uploader:'artist'};
  const saved=searchBookmarkSpec(source);
  const restored=restoredSearch(saved,'questionable');
  assert.deepEqual({...restored,rating:source.rating,page:source.page}, {...source,discovery:{kind:'latest'},aggregateScore:null});
  saved.tags!.push('new');saved.width!.min=1;saved.dateRange!.min!.day=1;
  assert.deepEqual(source.tags,['sky','blue_hair']);assert.equal(source.width?.min,1920);assert.equal(source.dateRange?.min?.day,7);
  const tag=searchBookmarkSpec(tagBookmarkSpec('yandere','sky'));assert.equal(isTagBookmark(tag),true);
  assert.equal(appliedBookmark({id:2,name:'sky',spec:tag,isHome:false},'konachan').site,'konachan');
});

test('重复条件比较不依赖字段顺序、页码、分级和标签顺序，但隔离站点与条件', () => {
  const source:SearchSpec={site:'konachan',rating:'all',page:1,limit:24,tags:['sky','blue_hair'],aggregateScore:{min:31,max:null}};
  assert.equal(searchBookmarkKey(source),searchBookmarkKey({...source,page:8,rating:'safe',sort:'latest',direction:'desc',tags:['blue_hair','sky'],aggregateScore:{max:null,min:31}}));
  for(const change of [{site:'yandere'},{aggregateScore:{min:30}},{excludedTags:['sky']},{sort:'score'},{limit:48},{uploader:'someone'}] satisfies Partial<SearchSpec>[])
    assert.notEqual(searchBookmarkKey(source),searchBookmarkKey({...source,...change}));
  assert.ok(Array.from(searchBookmarkName({...source,tags:['🌸'.repeat(100)]})).length<=60);
});
