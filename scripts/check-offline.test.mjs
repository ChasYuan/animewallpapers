import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { planChecks, runChecks } from './check-offline.mjs';

const { scripts } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));

test('完整入口包含全部现有及新增测试组，前端与工具划分无遗漏或重复', () => {
  const expanded = { ...scripts, 'test:new-risk': 'node new-risk.test.mjs' };
  const all = planChecks(expanded);
  const frontend = planChecks(expanded, 'frontend');
  const tools = planChecks(expanded, 'tools');
  assert.deepEqual(all, ['check', ...Object.keys(expanded).filter(name => name.startsWith('test:'))]);
  assert.ok(frontend.includes('test:new-risk'));
  assert.deepEqual(new Set([...frontend, ...tools]), new Set(all));
  assert.equal(frontend.length + tools.length, all.length);
  assert.ok(!all.includes('check:offline'));
});

test('错误范围或缺失基础检查拒绝执行，不静默少跑', () => {
  assert.throws(() => planChecks(scripts, 'typo'), /范围/);
  for (const key of ['check', 'test:performance', 'test:validation', 'test:workflow']) {
    const incomplete = { ...scripts };
    delete incomplete[key];
    assert.throws(() => planChecks(incomplete), /缺少/);
  }
});

test('失败、启动错误或信号终止后不运行后续组，保留非零状态', () => {
  for (const failure of [{ status: 7 }, { status: null, signal: 'SIGTERM' },
    { status: null, error: new Error('spawn failed') }]) {
    const called = [];
    const result = runChecks(['check', 'test:a', 'test:b'], name => {
      called.push(name);
      return name === 'test:a' ? failure : { status: 0 };
    });
    assert.deepEqual(called, ['check', 'test:a']);
    assert.equal(result.failed, 'test:a');
    assert.equal(result.status, failure.status ?? 1);
  }
});

test('成功按清单顺序执行全部组', () => {
  const called = [];
  assert.deepEqual(runChecks(['check', 'test:a'], name => {
    called.push(name);
    return { status: 0 };
  }), { failed: null, status: 0 });
  assert.deepEqual(called, ['check', 'test:a']);
});
