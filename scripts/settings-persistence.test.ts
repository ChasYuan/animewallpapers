import { test } from 'node:test';
import assert from 'node:assert/strict';
import { confirmPreference, savedRating, savedDisplay, sameDisplay, savedCacheLimit } from '../src/lib/settings-persistence.ts';

test('缓存大小只接受有界整数，丢失保存回执时读回核对且不重复写入', async () => {
  for (const limit of [1,5,100]) assert.equal(savedCacheLimit({cacheLimitGib:limit}),limit);
  for (const limit of [0,101,-1,NaN,Infinity,1.5,'5',null,undefined]) assert.equal(savedCacheLimit({cacheLimitGib:limit}),null);
  let writes=0;
  assert.equal(await confirmPreference(8,async()=>{writes++;throw Error('lost');},async()=>({cacheLimitGib:8}),savedCacheLimit,(a,b)=>a===b),'readBack');
  assert.equal(writes,1);
});

test('分级保存成功不追加读取；丢回执时只写一次并核对持久值', async () => {
  for (const lost of [false, true]) {
    let writes = 0, reads = 0;
    const result = await confirmPreference('safe', async () => { writes++; if (lost) throw { code: 'storage' }; return { rating: 'safe' }; },
      async () => { reads++; return { rating: 'safe' }; }, savedRating, (a,b) => a === b);
    assert.equal(result, lost ? 'readBack' : 'saved');
    assert.equal(writes, 1); assert.equal(reads, lost ? 1 : 0);
  }
});

test('保存拒绝后读回其他值与读回未知分开，不自动重新发送', async () => {
  for (const value of [{rating:'all'}, {}, {rating:'SAFE'}, null]) {
    let writes = 0, reads = 0;
    const result = await confirmPreference('safe', async () => {writes++; throw Error('private');}, async () => {reads++; return value;}, savedRating, (a,b) => a === b);
    assert.equal(result, savedRating(value) === 'all' ? 'different' : 'unknown');
    assert.equal(writes,1); assert.equal(reads,1);
  }
  assert.equal(await confirmPreference('safe', async()=>{throw 'lost';}, async()=>{throw 'read failed';}, savedRating, (a,b)=>a===b),'unknown');
});

test('错误或畸形成功回执也必须核对，不接受其他分级为当前保存成功', async () => {
  for (const receipt of [{rating:'all'}, {}, {rating:null}, undefined]) {
    let reads=0;
    assert.equal(await confirmPreference('safe', async()=>receipt, async()=>{reads++;return {rating:'safe'};}, savedRating, (a,b)=>a===b),'readBack');
    assert.equal(reads,1);
  }
});

test('显示设置必须逐项匹配且接受明确false，拒绝缺失／非法枚举', () => {
  const display = {glass:false,showInfo:false,theme:'dark' as const,density:'compact' as const};
  assert.deepEqual(savedDisplay({display}),display);
  for (const change of [{glass:undefined},{glass:0},{showInfo:undefined},{showInfo:0},{theme:'auto'},{density:'large'}]) assert.equal(savedDisplay({display:{...display,...change}}),null);
  for (const change of [{glass:true},{showInfo:true},{theme:'light' as const},{density:'standard' as const}]) assert.equal(sameDisplay(display,{...display,...change}),false);
  for (const value of [null,undefined,{}, {display:null}]) assert.equal(savedDisplay(value),null);
});
test('旧显示回执缺少玻璃字段时按开启兼容，但不能冒认关闭选择已保存',()=>{
  const old={showInfo:true,theme:'system' as const,density:'standard' as const};
  assert.deepEqual(savedDisplay({display:old}),{...old,glass:true});
  assert.equal(sameDisplay({...old,glass:false},savedDisplay({display:old})!),false);
});

test('显示保存未知只核对相关字段，不用旧保存值覆盖当前选择', async () => {
  const requested = {glass:false,showInfo:false,theme:'dark' as const,density:'compact' as const};
  const old = {glass:true,showInfo:true,theme:'light',density:'standard'};
  const result=await confirmPreference(requested,async()=>{throw 'lost';},async()=>({rating:'explicit',display:old}),savedDisplay,sameDisplay);
  assert.equal(result,'different');assert.deepEqual(requested,{glass:false,showInfo:false,theme:'dark',density:'compact'});
});

test('等待读回期间不触发第二次写入，独立的分级与显示确认互不污染', async () => {
  const held=Promise.withResolvers<unknown>();let writes=0;
  const rating=confirmPreference('safe',async()=>{writes++;throw 'lost';},()=>held.promise,savedRating,(a,b)=>a===b);
  const display={theme:'dark' as const,density:'compact' as const,glass:true,showInfo:true};
  assert.equal(await confirmPreference(display,async()=>({display}),async()=>assert.fail('无需读取'),savedDisplay,sameDisplay),'saved');
  held.resolve({rating:'all',display});assert.equal(await rating,'different');assert.equal(writes,1);
});

test('磁盘缓存明确可用、仅内存与无法确认分开，不信任路径或畸形回执', async () => {
  const { persistentCacheStatus } = await import('../src/lib/settings-persistence.ts');
  assert.equal(persistentCacheStatus({persistent:true}),true);
  assert.equal(persistentCacheStatus({persistent:false}),false);
  for(const value of [null,undefined,{},'disk',{persistent:1},{persistent:'true'},{persistent:null},{persistent:true,path:'/outside'}])
    assert.equal(persistentCacheStatus(value),null);
});
