import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validateHistoryPage, validateViewPage } from '../src/lib/history-page.ts';

const base=9007199254741000n;
const items=Array.from({length:20},(_,index)=>({id:String(base-BigInt(index))}));
const page={items,nextBefore:items.at(-1).id};
test('旧JSON数字负对照确实合并相邻大ID，字符串表示保留区别',()=>{
  const old=JSON.parse('[9007199254740992,9007199254740993]');
  assert.equal(new Set(old).size,1);
  assert.equal(new Set(JSON.parse('["9007199254740992","9007199254740993"]')).size,2);
});
test('历史20条分页保留相邻64位身份与游标，前后页严格下降',()=>{
  assert.equal(validateHistoryPage(page,null),page);
  const next={items:[{id:String(base-20n)},{id:String(base-21n)}],nextBefore:null};
  assert.equal(validateHistoryPage(next,page.nextBefore),next);
  assert.equal(validateHistoryPage({items:[],nextBefore:null},page.nextBefore).items.length,0);
});
test('舍入身份、乱序／重复、错误游标和越窗页不能恢复可操作状态',()=>{
  for(const changed of [
    {...page,items:[...items].reverse()}, {...page,items:[items[0],items[0]]},
    {...page,items:[{id:9007199254740992}]}, {...page,nextBefore:items[0].id},
    {items:items.slice(0,19),nextBefore:items[18].id}, {items:[],nextBefore:'1'},
    {items:[{id:'9223372036854775808'}],nextBefore:null}, {items:[{id:'01'}],nextBefore:null},
    {items:Array.from({length:21},(_,index)=>({id:100-index})),nextBefore:null},
    {items:null,nextBefore:null}, null,
  ])assert.throws(()=>validateHistoryPage(changed,null));
  assert.throws(()=>validateHistoryPage(page,items[0].id));
  assert.throws(()=>validateHistoryPage(page,9007199254740992));
});
const post={site:'yandere',postId:'9007199254740993',width:100,height:200,uploader:'',contentRating:'safe',aggregateScore:'-9223372036854775808',tags:[]};
const views={items:[{id:items[0].id,post}],nextBefore:null};
test('查看历史的大图片ID与负分原样保留，站点／分级和唯一图片分别校验',()=>{
  assert.equal(validateViewPage(views,'yandere','all',null),views);
  assert.equal(validateViewPage(views,'yandere','safe',null),views);
  for(const changed of [
    {...views,items:[{...views.items[0],post:{...post,postId:9007199254740992}}]},
    {...views,items:[{...views.items[0],post:{...post,aggregateScore:-9007199254740992}}]},
    {...views,items:[{...views.items[0],post:{...post,site:'konachan'}}]},
    {...views,items:[{...views.items[0],post:{...post,contentRating:'unknown'}}]},
    {items:[views.items[0],{id:items[1].id,post}],nextBefore:null},
  ])assert.throws(()=>validateViewPage(changed,'yandere','safe',null));
});
