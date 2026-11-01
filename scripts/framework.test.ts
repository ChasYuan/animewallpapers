import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validCapabilities, installCapabilities, sitePolicy } from '../src/lib/capabilities.ts';
import { createAccountSession, validAccountStatus } from '../src/lib/account-session.ts';
import { restorePageWindows } from '../src/lib/navigation.ts';
import { canViewImage, imageViewIssue } from '../src/lib/viewer.ts';
import { canRetryDownload } from '../src/lib/download-state.ts';
import { submitDownload } from '../src/lib/download-actions.ts';

// 由Rust序列化生成，并由Rust集成测试核对；不维护另一份手写DTO。
const fixture = JSON.parse(readFileSync(new URL('../src/lib/fixtures/backend-contract.json', import.meta.url), 'utf8'));
test('Rust能力契约通过校验，未开放站点及损坏能力不能获得许可', () => {
  assert.equal(sitePolicy('yandere').browsing, false);
  assert.equal(validCapabilities(fixture.capabilities), true);
  installCapabilities(fixture.capabilities);
  assert.equal(sitePolicy('yandere').browsing, true);
  assert.equal(sitePolicy('konachan').accountRead, false);
  const duplicate = structuredClone(fixture.capabilities);
  duplicate.sites[1] = duplicate.sites[0];
  assert.equal(validCapabilities(duplicate), false);
  assert.throws(() => installCapabilities({...fixture.capabilities, version:2}));
  assert.equal(sitePolicy('konachan').images, true);
  assert.equal(sitePolicy('konachan').accountWrite, false);
});
test('后端查看能力区分可下载与可查看，不由UI重新扩大预算', () => {
  assert.equal(canViewImage(fixture.post.imageVariants, 'sample'), true);
  assert.equal(fixture.post.imageVariants[1].downloadAvailable, true);
  assert.equal(imageViewIssue(fixture.post.imageVariants, 'original'), 'budget');
});
test('账号公共动作拒绝跨站回执，并绑定取消站点与代次', async () => {
  const calls: {command:string;args?:Record<string,unknown>}[] = [];
  const client = createAccountSession(async (command,args) => {calls.push({command,args}); return fixture.accountStatus;});
  assert.equal(validAccountStatus(fixture.accountStatus,'yandere'),true);
  assert.equal(validAccountStatus(fixture.accountStatus,'konachan'),false);
  assert.equal((await client.status('yandere')).identity?.remoteUserId,9);
  await assert.rejects(client.status('konachan'), {code:'contract'});
  await client.cancel('konachan',7);
  assert.deepEqual(calls.at(-1),{command:'cancel_account_read',args:{site:'konachan',generation:7}});
});
test('导航恢复拒绝同ID跨站及重复回执', () => {
  const post=fixture.post;
  const windows=[{page:2,ids:[post.postId]}];
  assert.equal(restorePageWindows(windows,[post],'yandere')[0].posts[0],post);
  assert.throws(() => restorePageWindows(windows,[{...post,site:'konachan'}],'yandere'));
  assert.throws(() => restorePageWindows(windows,[post,post],'yandere'));
});
test('下载提交的错误回执不自动重发，未开放站点不能重试', async () => {
  let calls=0;
  await assert.rejects(submitDownload(async () => {++calls; return {taskId:42};}, {site:'yandere',postId:42,variant:'sample',token:'fixture'}));
  assert.equal(calls,1);
  assert.equal(canRetryDownload({taskId:1,site:'konachan',postId:42,destination:'/isolated/x.jpg',variant:'sample',format:'jpeg',state:'paused',revision:1,expectedBytes:1,committedBytes:0,sha256:null,width:1,height:1,needsVerification:false,errorCode:null}),false);
});
