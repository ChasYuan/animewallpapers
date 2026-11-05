import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FavoritePreviewLoader, type FavoriteThumbnail } from '../src/lib/favorite-previews.ts';
import type { LocalFavorite } from '../src/lib/contracts.ts';

const item = (id: number): LocalFavorite => ({ favoriteId:id, postId:id, site:'yandere', width:100, height:100, uploader:'', contentRating:'safe', aggregateScore:0, tags:[] });
const deferred = <T>() => { let resolve!: (value: T) => void; const promise = new Promise<T>(yes => { resolve = yes; }); return {promise, resolve}; };
function fixture(load: (session: string, item: LocalFavorite) => Promise<string>) {
  let states: Record<string, FavoriteThumbnail> = {}; let busy = false; let error = ''; const cancelled: string[] = [];
  const loader = new FavoritePreviewLoader({load, cancel: async session => {cancelled.push(session);}, item: (id,value) => {states[id]=value;}, busy: value => {busy=value;}, error: cause => String(cause), failed: value => {error=value;}, clear: () => {states={};error='';}});
  return {loader,cancelled, get states(){return states;},get busy(){return busy;},get error(){return error;}};
}
test('本页最多两个读取，单图失败仍处理其余项且不重试', async () => {
  let active=0,maximum=0; const calls:number[]=[];
  const f=fixture(async (session, row) => {
    ++active;maximum=Math.max(maximum,active);calls.push(Number(row.postId));
    await new Promise(resolve=>setTimeout(resolve,1));--active;
    if(row.postId===2)throw new Error('缺图保留');
    return `favorite-preview-${session}-yandere-${row.postId}`;
  });
  await f.loader.start([1,2,3,4].map(item),async()=>'1');
  assert.equal(maximum,2);assert.deepEqual(calls,[1,2,3,4]);assert.equal(f.busy,false);
  assert.equal(f.states['2'].token,null);assert.match(f.states['2'].error,/缺图保留/);assert.ok(f.states['4'].token);
});
test('换页取消旧会话，迟到成功或失败不污染新页且旧队列不再启动',async()=>{
  const old=deferred<string>();let oldCalls=0;
  const f=fixture(async(session,row)=>{if(session==='1'){++oldCalls;return old.promise;}return `favorite-preview-${session}-yandere-${row.postId}`;});
  const before=f.loader.start([1,2,3].map(item),async()=>'1');await Promise.resolve();
  await f.loader.start([item(4)],async()=>'2');old.resolve('favorite-preview-1-yandere-1');await before;
  assert.equal(oldCalls,2);assert.deepEqual(f.cancelled,['1']);assert.deepEqual(Object.keys(f.states),['4']);assert.equal(f.states['4'].token,'favorite-preview-2-yandere-4');assert.equal(f.busy,false);
});
test('关闭期间迟到的开始回执按原会话撤销，不能启动读取',async()=>{
  const begin=deferred<string>();let loads=0;const f=fixture(async()=>{++loads;return '';});
  const pending=f.loader.start([item(1)],()=>begin.promise);f.loader.stop();begin.resolve('1');await pending;
  assert.deepEqual(f.cancelled,['1']);assert.equal(loads,0);assert.deepEqual(f.states,{});assert.equal(f.busy,false);
});
test('拒绝越界页面与错绑回执，不接受其它图片令牌',async()=>{
  const f=fixture(async()=>'favorite-preview-1-yandere-10');let begins=0;
  await f.loader.start(Array.from({length:25},(_,id)=>item(id+1)),async()=>{++begins;return '1';});assert.equal(begins,0);assert.ok(f.error);
  await f.loader.start([item(1)],async()=>'1');assert.equal(f.states['1'].token,null);assert.match(f.states['1'].error,/回执无效/);
});
test('挑战、登录及会话错误停止整页并撤销会话，迟到结果不恢复缩略图',async()=>{
  for(const code of ['challenge','login_required','html_layout_changed','access_session_closed','cancelled']) {
    const late=deferred<string>();const calls:number[]=[];
    const f=fixture(async(session,row)=>{
      if(session==='2')return `favorite-preview-${session}-yandere-${row.postId}`;
      calls.push(Number(row.postId));
      if(row.postId===1)throw {code};
      return late.promise;
    });
    const reading=f.loader.start([1,2,3,4].map(item),async()=>'1');
    await new Promise(resolve=>setTimeout(resolve,0));
    assert.deepEqual(calls,[1,2]);assert.deepEqual(f.cancelled,['1']);
    late.resolve('favorite-preview-1-yandere-2');await reading;
    assert.deepEqual(f.states,{});assert.ok(f.error);assert.equal(f.busy,false);
    f.loader.stop();assert.deepEqual(f.cancelled,['1']);
    await f.loader.start([item(3)],async()=>'2');
    assert.equal(f.states['3'].token,'favorite-preview-2-yandere-3');assert.equal(f.error,'');
  }
});
