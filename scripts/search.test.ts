import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseTagSearch, formatTagSearch, imageTagQuery } from '../src/lib/search.ts';
import { parseSearchSyntax, formatSearchSyntax } from '../src/lib/search-syntax.ts';
import { browseMode } from '../src/lib/query-order.ts';
import { restoredSearch, searchBookmarkSpec, appliedBookmark } from '../src/lib/saved-search.ts';
import type { SearchSpec } from '../src/lib/contracts.ts';

test('默认浏览入口与查询排序分离，标签／纯评分／自选排序均属于搜索结果', () => {
  for (const site of ['yandere', 'konachan'] as const) {
    const latest:SearchSpec={site,rating:'safe',page:1,limit:24,sort:'latest',direction:'desc',discovery:{kind:'latest'}};
    assert.equal(browseMode(latest),'latest');
    assert.equal(browseMode({...latest,page:8,rating:'explicit'}),'latest');
    for (const expression of ['sky','-monochrome','score:>30','width:>=1920','ratio:>1.5','order:score','order:id'])
      assert.equal(browseMode({...latest,...parseSearchSyntax(expression)}),'search',expression);
    assert.equal(browseMode({...latest,...parseSearchSyntax('order:random')}),'random');
    assert.equal(browseMode({...latest,...parseSearchSyntax('sky order:random')}),'search');
    for (const patch of [{uploader:'someone'}, {height:{min:1080}}, {dateRange:{min:{year:2026,month:11,day:7}}}, {limit:48}] satisfies Partial<SearchSpec>[])
      assert.equal(browseMode({...latest,...patch}),'search');
    const popular:SearchSpec={...latest,sort:'score',discovery:{kind:'rankedPeriod',period:'day',date:{year:2026,month:11,day:7}}};
    assert.equal(browseMode(popular),'popular');
    assert.equal(browseMode({...popular,aggregateScore:{min:31}}),'search');
    const random:SearchSpec={...latest,sort:'random',discovery:{kind:'latest'}};
    assert.equal(browseMode(random),'random');
    assert.equal(browseMode({...latest,sort:'random',discovery:{kind:'random'}}),'random');
    assert.equal(browseMode({...random,tags:['sky']}),'search');
  }
});

test('收藏／历史及分页快照中的查询按条件恢复模式，不依赖临时页面标记', () => {
  const query:SearchSpec={site:'konachan',rating:'all',page:3,limit:24,sort:'latest',tags:['sky'],aggregateScore:{min:31,max:null}};
  const bookmark={id:1,name:'测试',spec:searchBookmarkSpec(query),isHome:false};
  const restored=restoredSearch(appliedBookmark(bookmark,'yandere'),'safe');
  assert.equal(restored.site,'konachan');assert.equal(browseMode(restored),'search');
  assert.equal(browseMode(JSON.parse(JSON.stringify(query))),'search');
  assert.equal(browseMode(restoredSearch(query,'explicit')),'search');
  assert.equal(browseMode({...restored,tags:[],aggregateScore:null,sort:'latest',direction:'desc'}),'latest');
});

test('源站语法解析到结构化排序与范围，不作为普通标签发送', () => {
  assert.deepEqual(parseSearchSyntax('sky -monochrome order:score score:>=100 width:1920..3840 height:>1079 ratio:>=1.5 rating:s'), {
    tags:['sky'], excludedTags:['monochrome'], sort:'score', direction:'desc', aggregateScore:{min:100,max:null},
    width:{min:1920,max:3840}, height:{min:1080,max:null}, aspectRatio:{min:1.5,max:null}, rating:'safe',
  });
  assert.equal(parseSearchSyntax('order:score_asc').direction,'asc');
  assert.deepEqual(parseSearchSyntax('Score:>=100 Width:>0 Rating:SAFE Order:SCORE_ASC'), {
    tags:[], excludedTags:[], sort:'score', direction:'asc', aggregateScore:{min:100,max:null},
    width:{min:1,max:null}, rating:'safe',
  });
  assert.deepEqual(parseSearchSyntax('score:-10..-1').aggregateScore,{min:-10,max:-1});
  assert.deepEqual(parseSearchSyntax('ratio:<1.778').aspectRatio,{min:null,max:1.777});
  for (const input of ['order:portrait','order:score order:id','width:0','score:..','rating:invalid','vote:3:user','a b c','-rating:safe','score:1..2..3']) assert.throws(() => parseSearchSyntax(input), input);
});

test('图片单标签按字面值查询，不能注入排除、组合、分级或其他站点契约', () => {
  assert.deepEqual(imageTagQuery('yandere', 'arknights:_endfield'), {tags:['arknights:_endfield'],excludedTags:[]});
  assert.deepEqual(parseSearchSyntax('arknights:_endfield rating:s'), {tags:['arknights:_endfield'],excludedTags:[],rating:'safe'});
  for (const tag of ['Rating:safe', 'source:foo', 'limit:100', 'pool:123']) assert.throws(() => imageTagQuery('yandere', tag));
  assert.deepEqual(imageTagQuery('yandere', 'abby_(wuthering_waves)'), { tags: ['abby_(wuthering_waves)'], excludedTags: [] });
  assert.deepEqual(imageTagQuery('yandere', 'fortune×world'), { tags: ['fortune×world'], excludedTags: [] });
  for (const tag of ['-tattoo', ' tattoo', 'tattoo ', 'a b', 'a a', 'rating:safe', 'id:123', '~foo', 'foo*', '', '猫'.repeat(43)]) assert.throws(() => imageTagQuery('yandere', tag));
  assert.deepEqual(imageTagQuery('konachan', 'tattoo'),{tags:['tattoo'],excludedTags:[]});
  assert.throws(() => imageTagQuery('konachan', 'rating:e'));
});

test('Konachan详情标签与手动输入同一字面标签产生相同查询', () => {
  for (const tag of ['landscape', 'long_hair', 'hatsune_miku', 'abby_(wuthering_waves)', 'fortune×world']) {
    const manual = parseSearchSyntax(tag, 2);
    assert.deepEqual(imageTagQuery('konachan', tag), {
      tags: manual.tags, excludedTags: manual.excludedTags,
    });
  }
});

test('标签与排除规范化、去重和空查询', () => {
  assert.deepEqual(parseTagSearch(' tattoo  -scenic tattoo '), { tags: ['tattoo'], excludedTags: ['scenic'] });
  assert.equal(formatTagSearch(parseTagSearch('b a')), 'a b');
  assert.deepEqual(parseTagSearch('  '), { tags: [], excludedTags: [] });
});
test('阻止分级覆盖、特殊语法、冲突和未验证组合', () => {
  for (const input of ['rating:explicit', '-rating:safe', 'foo*', '~foo', 'a -a', 'a b c', '-', '--foo', 'a\\b', '"foo"']) assert.throws(() => parseTagSearch(input));
});
test('Unicode、括号与标签字节边界', () => {
  assert.equal(parseTagSearch('arknights:_endfield').tags[0], 'arknights:_endfield');
  assert.equal(parseTagSearch('fortune×world abby_(wuthering_waves)').tags.length, 2);
  assert.equal(parseTagSearch('a'.repeat(128)).tags[0].length, 128);
  assert.throws(() => parseTagSearch('猫'.repeat(43)));
});

import { parseScoreRange, scoreRangeLabel } from '../src/lib/score-range.ts';
test('总分区间支持单边、闭区间、相等、负数和安全边界', () => {
  assert.equal(parseScoreRange(' ', ''), null);
  for (const [a,b,min,max] of [['6','',6,null],['','11',null,11],[' 6 ','11',6,11],['0','0',0,0],['-5','-1',-5,-1],['-1000000000','1000000000',-1000000000,1000000000]] as const) assert.deepEqual(parseScoreRange(a,b), {min,max});
});
test('总分输入拒绝反向、非整数、特殊语法和越界', () => {
  for (const value of ['1.5','1e2','Infinity','+5','score:5','5..10','1000000001','-1000000001']) assert.throws(()=>parseScoreRange(value,''));
  assert.throws(()=>parseScoreRange('12','6'));
});
test('总分展示保留单边及相等含义', () => {
  assert.equal(scoreRangeLabel(null),'');
  assert.equal(scoreRangeLabel({min:0,max:0}),'总分 = 0');
  assert.equal(scoreRangeLabel({min:null,max:5}),'总分 不限 ～ 5');
});

import { parseDimensionRange, dimensionsLabel } from '../src/lib/dimensions.ts';
test('尺寸范围支持单边、端点、相等和空查询', () => {
  assert.equal(parseDimensionRange('', ' '), null);
  for (const [a,b,min,max] of [['2400','4000',2400,4000],['4000','',4000,null],['','2250',null,2250],['1','1',1,1],['100000','100000',100000,100000]] as const) assert.deepEqual(parseDimensionRange(a,b),{min,max});
});
test('尺寸拒绝零、负数、非整数、越界和反向', () => {
  for (const value of ['0','-1','1.5','1e3','Infinity','+1','100001','width:4000']) assert.throws(()=>parseDimensionRange(value,''));
  assert.throws(()=>parseDimensionRange('4100','2000'));
});
test('尺寸文案区分宽、高、单边和等值', () => {
  assert.equal(dimensionsLabel({}), '');
  assert.equal(dimensionsLabel({width:{min:4000,max:4000},height:{max:2250}}),'宽 = 4000px · 高 不限 ～ 2250px');
});

import { parseAspectRange, aspectRangeLabel } from '../src/lib/aspect-range.ts';
test('站点比例支持三位小数、单边、相等和边界', () => {
  assert.equal(parseAspectRange('',' '),null);
  for(const [a,b,min,max] of [['0.5','2',0.5,2],['1.778','',1.778,null],['','0.7',null,0.7],['1.778','1.778',1.778,1.778],['0.010','100.000',0.01,100]] as const) assert.deepEqual(parseAspectRange(a,b),{min,max});
});
test('站点比例拒绝超精度、非有限数、冒号、元标签和反向', () => {
  for(const value of ['0','-1','0.001','101','1.7778','16:9','1e0','Infinity','ratio:1','.5','1.'])assert.throws(()=>parseAspectRange(value,''));
  assert.throws(()=>parseAspectRange('2','0.5'));
});
test('站点比例文案明确单边与相等值', () => {
  assert.equal(aspectRangeLabel(null),'');
  assert.equal(aspectRangeLabel({min:1.778,max:1.778}),'站点比例 = 1.778');
  assert.equal(aspectRangeLabel({max:0.7}),'站点比例 不限 ～ 0.7');
});

test('标签数量限制由已验证站点能力传入，字面标签解析与站点分发分离', () => {
  assert.deepEqual(parseTagSearch('a b c', 3).tags, ['a','b','c']);
  assert.throws(() => parseTagSearch('a b c', 2));
});


test('搜索框规范回显全部查询条件，重复解析不丢失过滤、排序或站点外的参数', () => {
  const query:SearchSpec={site:'konachan',rating:'safe',page:3,limit:48,sort:'score',direction:'asc',discovery:{kind:'latest'},tags:['sky'],excludedTags:['monochrome'],aggregateScore:{min:31,max:null},width:{min:1920,max:3840},height:{max:2160},aspectRatio:{min:1.5},dateRange:{min:{year:2026,month:11,day:1},max:null},uploader:'someone'};
  const value=formatSearchSyntax(query), parsed=parseSearchSyntax(value);
  assert.match(value,/score:>=31/);assert.match(value,/order:score_asc/);
  assert.equal(formatSearchSyntax({...query,...parsed}),value);
  assert.deepEqual(parsed.tags,query.tags);assert.deepEqual(parsed.excludedTags,query.excludedTags);
  assert.deepEqual(parsed.aggregateScore,query.aggregateScore);assert.deepEqual(parsed.width,query.width);
  assert.equal(parsed.limit,48);assert.equal(parsed.uploader,'someone');assert.equal(parsed.sort,'score');assert.equal(parsed.direction,'asc');
  assert.equal(parsed.rating,query.rating);
  assert.deepEqual(parsed.dateRange,query.dateRange);
  assert.equal(parseSearchSyntax(value.replace(/score:\S+\s*/, '')).aggregateScore,undefined);
});

test('回显范围、排序和热门时段可往返，日期及数量拒绝无效值',()=>{
  const base:SearchSpec={site:'yandere',rating:'all',page:1,limit:24};
  for(const range of [{min:31,max:null},{min:null,max:30},{min:10,max:10},{min:-20,max:30}])
    assert.deepEqual(parseSearchSyntax(formatSearchSyntax({...base,aggregateScore:range})).aggregateScore,range);
  for(const sort of ['latest','score','area','ratio','random'] as const)for(const direction of ['asc','desc'] as const){
    if(sort==='random' && direction==='asc')continue;
    const parsed=parseSearchSyntax(formatSearchSyntax({...base,sort,direction}));
    assert.equal(parsed.sort??'latest',sort);assert.equal(parsed.direction??'desc',direction);
  }
  const date={year:2026,month:11,day:7};
  for (const [discovery,sort,limit] of [
    [{kind:'rankedPeriod',period:'year',date},'score',24],
    [{kind:'calendar',period:'week',date},'latest',40],
    [{kind:'recent',hours:24},'latest',40],
  ] as const) {
    const value=formatSearchSyntax({...base,sort,limit,discovery});
    const parsed=parseSearchSyntax(value);
    assert.deepEqual(parsed.discovery,discovery);
    assert.equal(parsed.sort,sort);
    assert.equal(parsed.limit??24,limit);
  }
  assert.throws(()=>parseSearchSyntax('order:popular_day@2026-11-07 date:2026-11-06'));
  for(const input of ['date:2026-02-30','date:2026-11-02..2026-11-01','date:..','limit:0','limit:49','limit:1e1','user:-bad','user:a*b'])assert.throws(()=>parseSearchSyntax(input));
});
