import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_PAGE, Pagination, mergePageWindow, type WindowPage } from '../src/lib/pagination.ts';
import type { Page, Post, Site } from '../src/lib/contracts.ts';

function post(id: number, site: Site = 'yandere', token = `fresh-${id}`): Post {
  return { site, postId: id, previewToken: token, width: 300, height: 200,
    uploader: '', contentRating: 'safe', aggregateScore: 0, tags: [], tagTypes: {}, sourceUrl: null, imageVariants: [] };
}

test('连续二十页仅保留五页，回滚补页去重且不修改旧窗口', () => {
  let pages: WindowPage[] = [];
  for (let page = 1; page <= 20; page++) {
    pages = mergePageWindow(pages, {page,posts:Array.from({length:48},(_,i)=>post(page*100+i))});
    assert.ok(pages.length <= 5); assert.ok(pages.flatMap(item=>item.posts).length <= 240);
  }
  assert.deepEqual(pages.map(item=>item.page),[16,17,18,19,20]);
  const prior = pages;
  pages = mergePageWindow(pages,{page:15,posts:[post(1500),post(1500),post(1600)]},true);
  assert.deepEqual(pages.map(item=>item.page),[15,16,17,18,19]);
  assert.deepEqual(pages[0].posts.map(item=>item.postId),[1500]);
  assert.equal(prior[0].page,16);
});
function result(page: number, ids: number[], hasNext: boolean | null = null): Page {
  return { page, posts: ids.map((id) => post(id)), mode: 'live', connection: 'api', fallbackReason: null, hasNext };
}
function begin(pagination: Pagination, generation: number, page: number, site: Site = 'yandere') {
  pagination.begin({ generation, page, site, mode: 'live', path: 'api' });
}
function read(pagination: Pagination, generation: number, page: number, ids: number[], hasNext: boolean | null = null) {
  begin(pagination, generation, page);
  return pagination.accept(generation, result(page, ids, hasNext))!;
}

test('有限热门停止翻页，换周期／分级只接受最新代次，越界或缺结束标志是错误', () => {
  const pagination = new Pagination();
  const request = {generation:1,page:1,site:'yandere' as const,mode:'live' as const,path:'api' as const,finite:true};
  pagination.begin(request);
  assert.equal(pagination.accept(1,result(1,[1,2],false))?.canNext,false);
  pagination.reset(); pagination.begin({...request,generation:2}); pagination.begin({...request,generation:3});
  assert.equal(pagination.accept(2,result(1,[1,2],false)),null);
  assert.equal(pagination.accept(3,result(1,[],false))?.canNext,false);
  for (const response of [result(1,[1],null),result(1,[1],true),result(1,Array.from({length:41},(_,i)=>i+1),false)]) {
    pagination.begin(request); assert.throws(()=>pagination.accept(1,response),/pagination_contract/);
  }
});

test('页内与跨页按身份去重，保持源站顺序及新资源标识', () => {
  const pagination = new Pagination();
  assert.deepEqual(read(pagination, 1, 1, [8, 7, 7, 6]).posts.map((p) => p.postId), [8, 7, 6]);
  const page = read(pagination, 2, 2, [7, 6, 5, 4, 5]);
  assert.deepEqual(page.posts.map((p) => p.postId), [5, 4]);
  assert.equal(page.duplicates, 3);
  assert.equal(page.received, 5);
  assert.equal(page.posts[0].previewToken, 'fresh-5');
});
test('全重复页允许继续，真正空页与明确末页停止', () => {
  const pagination = new Pagination();
  read(pagination, 1, 1, [3, 2, 1]);
  const repeated = read(pagination, 2, 2, [2, 1, 1]);
  assert.equal(repeated.posts.length, 0);
  assert.equal(repeated.duplicates, 3);
  assert.equal(repeated.canNext, true);
  assert.equal(read(pagination, 3, 3, []).canNext, false);
  assert.equal(read(pagination, 4, 3, [], true).canNext, true);
  assert.equal(read(pagination, 5, 3, [4], false).canNext, false);
});
test('返回前页重新显示该页，刷新更新身份并使后页旧快照失效', () => {
  const pagination = new Pagination();
  read(pagination, 1, 1, [8, 7]);
  read(pagination, 2, 2, [7, 6]);
  read(pagination, 3, 3, [6, 5]);
  assert.deepEqual(read(pagination, 4, 2, [7, 6]).posts.map((p) => p.postId), [6]);
  assert.deepEqual(read(pagination, 5, 3, [5, 4]).posts.map((p) => p.postId), [5, 4]);
  assert.deepEqual(read(pagination, 6, 1, [9, 8]).posts.map((p) => p.postId), [9, 8]);
  assert.deepEqual(read(pagination, 7, 2, [7, 6]).posts.map((p) => p.postId), [7, 6]);
});
test('新查询／分级／路径／站点重置身份，站点不共享图片 ID', () => {
  const pagination = new Pagination();
  read(pagination, 1, 1, [42]);
  pagination.reset();
  begin(pagination, 2, 1, 'konachan');
  const other = result(1, [42]); other.posts[0].site = 'konachan';
  assert.equal(pagination.accept(2, other)?.posts.length, 1);
  pagination.reset();
  assert.equal(read(pagination, 3, 1, [42]).posts.length, 1);
});
test('乱序、重复完成与查询重置后的迟到响应不能污染历史', async () => {
  const pagination = new Pagination();
  let resolveOld!: (page: Page) => void;
  const old = new Promise<Page>((resolve) => { resolveOld = resolve; });
  begin(pagination, 1, 1);
  const late = old.then((page) => pagination.accept(1, page));
  pagination.reset();
  read(pagination, 2, 1, [9]);
  resolveOld(result(1, [8]));
  assert.equal(await late, null);
  assert.equal(pagination.accept(2, result(1, [8])), null);
  assert.deepEqual(read(pagination, 3, 2, [9, 8]).posts.map((p) => p.postId), [8]);
  begin(pagination, 4, 3);
  begin(pagination, 5, 2);
  assert.equal(pagination.accept(4, result(3, [7])), null);
  assert.deepEqual(pagination.accept(5, result(2, [7]))?.posts.map((p) => p.postId), [7]);
});
test('失败后同页重试保留前页历史，拒绝错误分页／路径／身份且不提交', () => {
  const pagination = new Pagination();
  read(pagination, 1, 1, [8]);
  begin(pagination, 2, 2); // 模拟网络拒绝：未调用 accept，不提交该页。
  assert.deepEqual(read(pagination, 3, 2, [8, 7]).posts.map((p) => p.postId), [7]);
  for (const invalid of [
    result(4, [6]), { ...result(3, [6]), connection: 'webpage' as const },
    { ...result(3, [6]), mode: 'offline' as const },
    { ...result(3, [6]), posts: [post(6, 'konachan')] }, result(3, [0]), result(3, [2 ** 53]),
    result(3, Array.from({ length: 49 }, (_, i) => i + 1)),
  ]) {
    begin(pagination, 4, 3);
    assert.throws(() => pagination.accept(4, invalid), /pagination_contract/);
  }
  assert.deepEqual(read(pagination, 5, 3, [8, 7, 6]).posts.map((p) => p.postId), [6]);
});
test('页数上限与整段历史有界，遍历后仍记得第一页身份', () => {
  const pagination = new Pagination();
  for (let page = 1; page <= MAX_PAGE; page++) {
    const accepted = read(pagination, page, page, Array.from({ length: 48 }, (_, i) => (page - 1) * 48 + i + 1));
    assert.equal(accepted.posts.length, 48);
    assert.equal(accepted.canNext, page < MAX_PAGE);
  }
  assert.equal(read(pagination, MAX_PAGE + 1, MAX_PAGE, [1, 2, 3]).duplicates, 3);
  for (const page of [0, MAX_PAGE + 1, 1.5]) assert.throws(() => begin(pagination, 2000, page));
});
test('离线千条原型只去重当前页，不能翻页', () => {
  const pagination = new Pagination();
  pagination.begin({ generation: 1, page: 1, site: 'yandere', mode: 'offline', path: 'offline' });
  const offline: Page = { ...result(1, Array.from({ length: 1000 }, (_, i) => i + 1)), mode: 'offline', connection: 'offline' };
  assert.equal(pagination.accept(1, offline)?.posts.length, 1000);
  pagination.begin({ generation: 2, page: 1, site: 'yandere', mode: 'offline', path: 'offline' });
  assert.equal(pagination.accept(2, { ...offline, posts: [post(1), post(1)] })?.duplicates, 1);
});

// 可见范围允许跨源站分页边界；末页不足一屏时也必须能高亮。
test('当前页跟随可见图片占比、触底和跨页窗口淘汰', async () => {
  const { pageAtPosition } = await import('../src/lib/pagination.ts');
  const pages = [1, 2, 3].map(page => ({page, posts:Array.from({length:24},(_,i)=>post(page*100+i))}));
  assert.equal(pageAtPosition(pages,0,12),1);
  assert.equal(pageAtPosition(pages,20,36),2);
  assert.equal(pageAtPosition(pages,24),2);
  assert.equal(pageAtPosition(pages,48,60),3);
  const short = [pages[0],{page:2,posts:[post(999)]}];
  assert.equal(pageAtPosition(short,12,25,true),2);
  assert.equal(pageAtPosition([{page:8,posts:pages[0].posts}],0,3),8);
  assert.equal(pageAtPosition([],0,0),null);
});

test('页码链接保留首页、相邻页和省略号，仅在末页确定时显示末页', async () => {
  const { pageLinks } = await import('../src/lib/pagination.ts');
  assert.deepEqual(pageLinks(1,null),[1,2,3,4,5]);
  assert.deepEqual(pageLinks(8,null),[1,'gap',6,7,8,9,10]);
  assert.deepEqual(pageLinks(1,3),[1,2,3]);
  assert.deepEqual(pageLinks(8,12),[1,'gap',6,7,8,9,10,11,12]);
  assert.deepEqual(pageLinks(12,12),[1,'gap',10,11,12]);
  assert.deepEqual(pageLinks(MAX_PAGE,null),[1,'gap',998,999,1000]);
});

import { parsePageInput } from '../src/lib/pagination.ts';
test('页码输入只接受范围内的十进制整数', () => {
  assert.equal(parsePageInput(' 25 '), 25);
  assert.equal(parsePageInput('1000'), 1000);
  assert.equal(parsePageInput('12', 12), 12);
  assert.equal(parsePageInput('13', 12), null);
  for (const value of ['', '0', '-1', '1001', '1.5', '1e2', '+2', 'NaN', '12345']) assert.equal(parsePageInput(value), null);
});
