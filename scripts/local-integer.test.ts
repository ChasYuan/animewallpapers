import assert from 'node:assert/strict';
import { isLocalInteger, isLocalId, sourcePostId, validateFavoritePage } from '../src/lib/local-integer.ts';
import type { FavoritePage, LocalFavorite } from '../src/lib/contracts.ts';

const ids=['9007199254740992','9007199254740993','9223372036854775807'];
assert.equal(new Set(JSON.parse(JSON.stringify(ids))).size,3);
for(const id of ids){assert.equal(isLocalId(id),true);assert.equal(sourcePostId(id),null);}
for(const value of [0,-1,9007199254740992,NaN,Infinity,'01','1e3','+1','-0','9223372036854775808','-1',false,null])assert.equal(isLocalId(value),false);
assert.equal(sourcePostId('9007199254740991'),Number.MAX_SAFE_INTEGER);
assert.equal(isLocalInteger('-9223372036854775808'),true);
assert.equal(isLocalInteger('-9223372036854775809'),false);
const item:LocalFavorite={favoriteId:ids[2],site:'yandere',postId:ids[0],width:100,height:100,uploader:'',contentRating:'safe',aggregateScore:'-9223372036854775808',tags:[]};
const page:FavoritePage={items:[item,{...item,favoriteId:ids[1],postId:ids[1]}],nextBefore:ids[1]};
const query={site:'yandere' as const,rating:'all' as const,tag:null,before:null,limit:2};
assert.deepEqual(validateFavoritePage(page,query),page);
for(const changed of [{...page,nextBefore:9007199254740992},{...page,items:[{...item,postId:9007199254740992}]},{...page,items:[item,item]},{...page,items:[{...item,site:'konachan' as const}]}])assert.throws(()=>validateFavoritePage(changed,query));
// 两个相邻的大整数不能转成Number比较；第二页排除当前游标本身。
assert.deepEqual(validateFavoritePage({items:[page.items[1]],nextBefore:null},{...query,before:ids[2]}).items,[page.items[1]]);
for(const changed of [
  {...page,items:[...page.items].reverse()},
  {...page,items:[item,{...page.items[1],favoriteId:item.favoriteId}]},
  {...page,nextBefore:ids[0]},
  {items:[],nextBefore:ids[0]},
  {...page,items:[{...item,width:0}]},
  {...page,items:[{...item,height:4_294_967_296}]},
  {...page,items:[{...item,tags:null}]},
  {...page,items:[{...item,tags:['two tags']}]},
  {...page,items:[{...item,tags:['x\0y']}]},
  {...page,items:[{...item,tags:['中'.repeat(10923)]}]},
  {...page,items:[{...item,uploader:'中'.repeat(171)}]},
  {...page,items:[{...item,contentRating:'all'}]},
  {items:null,nextBefore:null}, null,
])assert.throws(()=>validateFavoritePage(changed,query));
assert.throws(()=>validateFavoritePage(page,{...query,before:ids[2]}));
assert.deepEqual(validateFavoritePage(page,{...query,rating:'safe'}),page);
assert.throws(()=>validateFavoritePage({...page,items:[{...item,contentRating:'unknown'},page.items[1]]},{...query,rating:'safe'}));
assert.throws(()=>validateFavoritePage(page,{...query,tag:'cat'}));
assert.throws(()=>validateFavoritePage(page,{...query,limit:24})); // 未满页却声明下一游标。
assert.throws(()=>validateFavoritePage(page,{...query,before:9007199254740992}));
assert.throws(()=>validateFavoritePage(page,{...query,limit:0}));
assert.deepEqual(validateFavoritePage({items:[{...item,tags:['cat']}],nextBefore:null},{...query,tag:'cat'}).items[0].tags,['cat']);
assert.deepEqual(validateFavoritePage({items:[],nextBefore:null},query).items,[]);
const payload=JSON.stringify({site:'yandere',postIds:[ids[0],ids[1]]});assert.ok(payload.includes('"9007199254740993"'));
console.log('本地整数范围／相邻身份／大游标／分数／批量载荷校验通过');
