import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validCapabilities, installCapabilities, sitePolicy } from '../src/lib/capabilities.ts';
import { createAccountSession, validAccountStatus, webpageRecoveryStatus } from '../src/lib/account-session.ts';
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
  assert.equal(sitePolicy('konachan').accountRead, true);
  const duplicate = structuredClone(fixture.capabilities);
  duplicate.sites[1] = duplicate.sites[0];
  assert.equal(validCapabilities(duplicate), false);
  assert.throws(() => installCapabilities({...fixture.capabilities, version:2}));
  assert.equal(sitePolicy('konachan').images, true);
  assert.equal(sitePolicy('konachan').accountWrite, true);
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
test('钱包恢复只传站点与代次，保存状态必须为布尔值且恢复回执核对站点', async () => {
  const calls: {command:string;args?:Record<string,unknown>}[] = [];
  let saved: unknown = true;
  const client=createAccountSession(async(command,args)=>{
    calls.push({command,args});
    return command==='has_saved_account_login'?saved:fixture.accountStatus;
  });
  assert.equal(await client.saved('konachan'),true);
  assert.deepEqual(calls.at(-1),{command:'has_saved_account_login',args:{site:'konachan'}});
  saved='true';await assert.rejects(client.saved('konachan'),{code:'contract'});
  await assert.rejects(client.restore('konachan',9),{code:'contract'});
  assert.deepEqual(calls.at(-1),{command:'restore_account_login',args:{site:'konachan',generation:9}});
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
  assert.equal(canRetryDownload({taskId:1,site:'konachan',postId:42,destination:'/isolated/x.jpg',variant:'sample',format:'jpeg',state:'paused',revision:1,expectedBytes:1,committedBytes:0,sha256:null,width:1,height:1,needsVerification:false,errorCode:null}),true);
});

test('登录恢复回执严格绑定站点和有限状态，不将不可能组合或私有字段展示为已恢复', () => {
  const status={site:'yandere',remembered:true,canRemember:true,state:'restored'};
  assert.deepEqual(webpageRecoveryStatus(status,'yandere'),status);
  for(const state of ['waiting','checking','network','challenge','login_required','identity_mismatch','cancelled','failed'])
    assert.equal(webpageRecoveryStatus({...status,state},'yandere').state,state);
  for(const value of [null,[],{}, {...status,site:'konachan'}, {...status,remoteUserId:7},
    {...status,state:'private_response'}, {...status,remembered:false}, {...status,canRemember:false},
    {...status,state:'blocked'}, {...status,state:'not_saved'}, {...status,state:'unavailable'}])
    assert.throws(()=>webpageRecoveryStatus(value,'yandere'),/session_recovery_contract/);
  for(const value of [
    {site:'yandere',remembered:false,canRemember:false,state:'not_saved'},
    {site:'yandere',remembered:false,canRemember:false,state:'blocked'},
    {site:'yandere',remembered:true,canRemember:false,state:'unavailable'},
  ]) assert.equal(webpageRecoveryStatus(value,'yandere').state,value.state);
});

test('网页登录取消按原请求的记住选择分流，内存取消不退出，记住取消绑定原代次并申请更新清理代次', async()=>{
  const calls:{command:string;args?:Record<string,unknown>}[]=[];
  const client=createAccountSession(async(command,args)=>{calls.push({command,args});return null;});
  await client.cancelWebpageLogin('konachan',7,false);
  assert.deepEqual(calls.at(-1),{command:'cancel_account_read',args:{site:'konachan',generation:7}});
  await client.cancelWebpageLogin('yandere',8,true);
  assert.equal(calls.at(-1)?.command,'cancel_account_read');
  assert.equal(calls.at(-1)?.args?.site,'yandere');assert.equal(calls.at(-1)?.args?.generation,8);
  assert.equal(typeof calls.at(-1)?.args?.cleanupGeneration,'number');
  assert.ok(Number.isSafeInteger(calls.at(-1)?.args?.cleanupGeneration));
  assert.ok(Number(calls.at(-1)?.args?.cleanupGeneration)>8);
});
