import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { candidateIndex, completionTarget, insertCompletion, CompletionController, type CompletionState, type TagSuggestion, type SuggestionPage } from '../src/lib/completion.ts';

test('上下键从未选中项进入首尾并循环，不选择空列表',()=>{
  assert.equal(candidateIndex(-1,'ArrowDown',8),0);assert.equal(candidateIndex(-1,'ArrowUp',8),7);
  assert.equal(candidateIndex(0,'ArrowUp',8),7);assert.equal(candidateIndex(7,'ArrowDown',8),0);
  assert.equal(candidateIndex(-1,'ArrowDown',0),-1);assert.equal(candidateIndex(0,'ArrowUp',1),0);
});

test('光标定位支持排除、Unicode及替换整项，保留其他草稿', () => {
  const input = 'animal_ears -tat';
  const target = completionTarget(input, input.length)!;
  assert.equal(target.prefix, 'tat'); assert.equal(target.excluded, true);
  assert.deepEqual(insertCompletion(input,target,'tattoo'), {value:'animal_ears -tattoo',caret:19});
  const middle = completionTarget('tatxyz scenic',3)!;
  assert.equal(insertCompletion('tatxyz scenic',middle,'tattoo').value,'tattoo scenic');
  const unicode = completionTarget('fortune×',8)!;
  assert.equal(insertCompletion('fortune×',unicode,'fortune×world').value,'fortune×world');
});
test('补全不接受元语法、单字符、冲突、迟到草稿或非前缀名称', () => {
  for(const input of ['a','-','--ta','ta*','rating:safe','a b ta','ta -ta','ta ','猫'.repeat(43)]) assert.equal(completionTarget(input,input.length),null);
  const target = completionTarget('ta',2)!;
  assert.throws(()=>insertCompletion('new',target,'tattoo'));
  for(const name of ['other','ta*','ta x','-tattoo']) assert.throws(()=>insertCompletion('ta',target,name));
  const conflicting = completionTarget('tattoo -tat',11)!;
  assert.throws(()=>insertCompletion('tattoo -tat',conflicting,'tattoo'));
});
function harness() {
  const scheduled: { callback:()=>void; cancelled:boolean; delay:number }[]=[];
  const requests: {query:{prefix:string;generation:number}; resolve:(value:TagSuggestion[] | SuggestionPage)=>void; reject:(reason:unknown)=>void}[]=[];
  const cancelled:number[]=[]; const states:CompletionState[]=[];
  const controller=new CompletionController(
    query=>new Promise((resolve,reject)=>requests.push({query,resolve:(value)=>resolve(Array.isArray(value)?{items:value,connection:query.mode==='offline'?'offline':query.connection==='webpage'?'webpage':'api',fallbackReason:null}:value),reject})),
    async generation=>{cancelled.push(generation);}, state=>states.push(state),
    (callback,delay)=>{const job={callback,cancelled:false,delay};scheduled.push(job);return()=>{job.cancelled=true;};},
  );
  const update=(prefix:string)=>controller.update({prefix,site:'yandere',mode:'live',connection:'api'});
  const flush=()=>{for(const job of scheduled.splice(0))if(!job.cancelled)job.callback();};
  return {controller,update,flush,scheduled,requests,cancelled,states};
}
const rows:TagSuggestion[]=[{name:'tattoo',postCount:1,tagType:0}];
test('300ms防抖合并输入，相同条件不重复请求', () => {
  const h=harness();h.update('ta');h.update('tat');h.update('tat');
  assert.equal(h.scheduled.length,2);assert.equal(h.scheduled[0].delay,300);
  assert.equal(h.requests.length,0);h.flush();assert.equal(h.requests.length,1);
  assert.equal(h.requests[0].query.prefix,'tat');h.controller.dispose();
});
test('迟到结果和错误不覆盖较新输入，清除取消在途代次', async () => {
  const h=harness();h.update('ta');h.flush();h.update('se');h.flush();
  h.requests[1].resolve([{name:'seifuku',postCount:null,tagType:null}]);await Promise.resolve();
  h.requests[0].resolve(rows);await Promise.resolve();assert.equal(h.states.at(-1)?.items[0].name,'seifuku');
  h.update('tat');h.flush();h.controller.clear();h.requests[2].reject(new Error('network'));await Promise.resolve();
  assert.deepEqual(h.states.at(-1),{items:[],busy:false,failed:false});
  assert.ok(h.cancelled.at(-1)!>h.requests[2].query.generation);h.controller.dispose();
});
test('网页补全可用，路径变化和未验证站点隔离旧结果', async () => {
  const h=harness();h.update('tat');h.flush();
  h.controller.update({site:'yandere',mode:'live',connection:'webpage',prefix:'tat'});
  h.requests[0].resolve(rows);await Promise.resolve();assert.equal(h.states.at(-1)?.items.length,0);
  h.flush();assert.equal(h.requests[1].query.connection,'webpage');h.requests[1].resolve(rows);await Promise.resolve();assert.equal(h.states.at(-1)?.items.length,rows.length);
  h.controller.update({site:'konachan',mode:'offline',connection:'auto',prefix:'tat'});h.flush();assert.equal(h.requests.length,2);
  h.controller.update({site:'yandere',mode:'offline',connection:'auto',prefix:'tat'});h.flush();
  h.controller.dispose();h.requests[2].resolve(rows);await Promise.resolve();
  h.update('se');h.flush();assert.equal(h.requests.length,3);assert.equal(h.states.at(-1)?.items.length,0);
});
test('当前请求失败有显式状态，重试可恢复',async()=>{
  const h=harness();h.update('tat');h.flush();h.requests[0].reject({code:'challenge',message:'网页包含访问挑战'});await Promise.resolve();
  assert.equal(h.states.at(-1)?.failed,true);assert.equal(h.states.at(-1)?.errorMessage,'网页包含访问挑战');h.controller.clear();h.update('tat');h.flush();
  h.requests[1].resolve(rows);await Promise.resolve();assert.equal(h.states.at(-1)?.failed,false);h.controller.dispose();
});

test('回退路径包含空结果，切换／迟到响应不能污染路径提示', async () => {
  const h=harness();h.update('tat');h.flush();
  h.requests[0].resolve({items:[],connection:'webpage',fallbackReason:'tag_contract'});await Promise.resolve();
  assert.equal(h.states.at(-1)?.connection,'webpage');assert.equal(h.states.at(-1)?.fallbackReason,'tag_contract');
  h.update('ta');h.flush();assert.equal(h.states.at(-1)?.connection,undefined);
  h.update('se');h.flush();h.requests[2].resolve({items:rows,connection:'api',fallbackReason:null});await Promise.resolve();
  h.requests[1].resolve({items:rows,connection:'webpage',fallbackReason:'access_restricted'});await Promise.resolve();
  assert.equal(h.states.at(-1)?.connection,'api');assert.equal(h.states.at(-1)?.fallbackReason,null);h.controller.dispose();
});


test('回显元条件后仍可补全普通标签，候选替换保留评分与排序',()=>{
  const input='score:>=31 order:score ta',target=completionTarget(input,input.length)!;
  assert.equal(target.prefix,'ta');assert.equal(insertCompletion(input,target,'tattoo').value,'score:>=31 order:score tattoo');
  assert.equal(completionTarget('sky score:>=31',14),null);
  assert.equal(completionTarget('score: ta',9)?.prefix,'ta');
  assert.equal(completionTarget('a b ta',6,3)?.prefix,'ta');
  assert.equal(completionTarget('a'.repeat(1025),1025),null);
});
