import { test } from 'node:test';
import assert from 'node:assert/strict';
import { runningBuild } from '../src/lib/build-identity.ts';

const valid = { version: '0.1.0', sha256: 'ab'.repeat(32), bytes: 1000 };
test('运行程序标识必须有完整摘要、版本和有界精确字节', () => {
  assert.deepEqual(runningBuild(valid), valid);
  assert.deepEqual(runningBuild({ ...valid, version: '0.1.0-rc.1+local', bytes: 256 * 1024 * 1024 }), { ...valid, version: '0.1.0-rc.1+local', bytes: 256 * 1024 * 1024 });
  assert.deepEqual(runningBuild({ ...valid, bytes: 512 * 1024 * 1024 }), { ...valid, bytes: 512 * 1024 * 1024 });
  for (const version of ['', ' ', 1, null, 'a'.repeat(129)]) assert.equal(runningBuild({ ...valid, version }), null);
  for (const sha256 of ['', 'a'.repeat(63), 'A'.repeat(64), 'g'.repeat(64), null, 1]) assert.equal(runningBuild({ ...valid, sha256 }), null);
  for (const bytes of [0, -1, 1.1, NaN, Infinity, '1000', 512 * 1024 * 1024 + 1]) assert.equal(runningBuild({ ...valid, bytes }), null);
});
test('缺字段、附加路径和原始错误均不能冒充程序标识', () => {
  for (const value of [null, [], 'private-path', {}, { version: valid.version },
    { ...valid, path: 'private-path' }, { code: 'storage', message: 'private-error' }]) assert.equal(runningBuild(value), null);
  const observed = runningBuild(valid); assert.notEqual(observed, valid);
});
