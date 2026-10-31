import assert from 'node:assert/strict';
import { test } from 'node:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { statements, policy, verify, readBounded } from './verify_npm_provenance.mjs';

const SLSA = 'https://slsa.dev/provenance/v1';
const PUBLISH = 'https://github.com/npm/attestation/tree/main/specs/publish/v0.1';
const locked = { version: policy.version, integrity: `sha512-${Buffer.alloc(64, 7).toString('base64')}` };
function fixture() {
  const subject = [{ name: `pkg:npm/%40rolldown/binding-linux-x64-gnu@${policy.version}`, digest: { sha512: '07'.repeat(64) } }];
  const make = (predicateType, predicate) => ({ predicateType, bundle: { verificationMaterial: {
    tlogEntries: [{ inclusionProof: { rootHash: 'hash', treeSize: '1', checkpoint: { envelope: 'log\n1\nhash\n\nsignature' } } }],
  }, dsseEnvelope: {
    payloadType: 'application/vnd.in-toto+json', signatures: [{ sig: 'fixture' }],
    payload: Buffer.from(JSON.stringify({ subject, predicateType, predicate })).toString('base64'),
  } } });
  return [make(SLSA, { buildDefinition: {
    buildType: 'https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1',
    externalParameters: { workflow: { repository: policy.repository, path: policy.workflow, ref: policy.ref } },
    resolvedDependencies: [{ uri: `git+${policy.repository}@${policy.ref}`, digest: { gitCommit: 'a'.repeat(40) } }],
  } }), make(PUBLISH, { name: policy.name, version: policy.version, registry: 'https://registry.npmjs.org' })];
}
test('正文只绑定唯一包、精确锁摘要、工作流与来源提交', () => {
  assert.equal(statements(fixture(), locked).commit, 'a'.repeat(40));
  for (const mutation of [
    s => { s.subject[0].name += '-other'; },
    s => { s.subject[0].digest.sha512 = '0'.repeat(128); },
    s => { s.subject.push(s.subject[0]); },
    s => { s.predicate.buildDefinition.externalParameters.workflow.repository += '-other'; },
    s => { s.predicate.buildDefinition.externalParameters.workflow.path = 'other.yml'; },
    s => { s.predicate.buildDefinition.externalParameters.workflow.ref = 'refs/heads/other'; },
    s => { s.predicate.buildDefinition.resolvedDependencies[0].digest.gitCommit = 'main'; },
    s => { s.predicateType = PUBLISH; },
  ]) {
    const entries = fixture(); const statement = JSON.parse(Buffer.from(entries[0].bundle.dsseEnvelope.payload, 'base64'));
    mutation(statement); entries[0].bundle.dsseEnvelope.payload = Buffer.from(JSON.stringify(statement)).toString('base64');
    assert.throws(() => statements(entries, locked));
  }
  for (const entries of [[], fixture().slice(0, 1), [...fixture(), fixture()[0]], [fixture()[0], fixture()[0]]]) {
    assert.throws(() => statements(entries, locked));
  }
  assert.throws(() => statements(fixture(), { ...locked, version: '2.0.0' }));
});

// 显式传入本批公开证明和TUF缓存才执行真实密码学反例；普通离线组不依赖宿主npm内部模块。
if (process.env.PROVENANCE_INPUT) {
  test('真实证明与发布签名通过，篡改／缺日志／错误身份拒绝', async () => {
    const entries = JSON.parse(readBounded(process.env.PROVENANCE_INPUT)).attestations;
    const lock = JSON.parse(readBounded('package-lock.json', 4 * 1024 * 1024)).packages[`node_modules/${policy.name}`];
    const options = { npmRoot: process.env.PROVENANCE_NPM_ROOT, cache: process.env.PROVENANCE_TUF_CACHE, offline: true };
    assert.equal((await verify(entries, lock, options)).provenance_and_publish_verified, true);
    for (const type of [SLSA, PUBLISH]) {
      for (const change of ['signature', 'payload', 'logs', 'checkpoint', 'signed-checkpoint', 'promise']) {
        const copy = structuredClone(entries); const bundle = copy.find(x => x.predicateType === type).bundle;
        if (change === 'signature') bundle.dsseEnvelope.signatures[0].sig = Buffer.alloc(70).toString('base64');
        if (change === 'payload') bundle.dsseEnvelope.payload = Buffer.from(Buffer.from(bundle.dsseEnvelope.payload, 'base64').toString() + ' ').toString('base64');
        if (change === 'logs') bundle.verificationMaterial.tlogEntries = [];
        if (change === 'checkpoint') bundle.verificationMaterial.tlogEntries[0].inclusionProof.rootHash = Buffer.alloc(32).toString('base64');
        if (change === 'signed-checkpoint') {
          const proof = bundle.verificationMaterial.tlogEntries[0].inclusionProof;
          proof.checkpoint.envelope = proof.checkpoint.envelope.replace('rekor.sigstore.dev -', 'forged.sigstore.dev -');
        }
        if (change === 'promise') bundle.verificationMaterial.tlogEntries[0].inclusionPromise.signedEntryTimestamp = Buffer.alloc(70).toString('base64');
        await assert.rejects(() => verify(copy, lock, options), `${type}: ${change}`);
      }
    }
    await assert.rejects(() => verify(entries, lock, { ...options, expected: { ...policy, issuer: 'https://wrong.invalid' } }));
    const wrongSource = structuredClone(entries); const source = wrongSource.find(x => x.predicateType === SLSA).bundle.dsseEnvelope;
    const statement = JSON.parse(Buffer.from(source.payload, 'base64')); statement.predicate.buildDefinition.resolvedDependencies[0].digest.gitCommit = 'a'.repeat(40);
    source.payload = Buffer.from(JSON.stringify(statement)).toString('base64');
    await assert.rejects(() => verify(wrongSource, lock, options));
    const noTrust = fs.mkdtempSync(path.join(os.tmpdir(), 'animewallpaper-provenance-offline-'));
    const originalFetch = globalThis.fetch;
    try { await assert.rejects(() => verify(entries, lock, { ...options, cache: noTrust })); }
    finally { fs.rmSync(noTrust, { recursive: true }); }
    assert.equal(globalThis.fetch, originalFetch);
  });
}
