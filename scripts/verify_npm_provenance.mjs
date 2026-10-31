/** 核验锁定原生包的公开来源；复用指定 npm 的 Sigstore，不加载包内代码。 */
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';

export const policy = Object.freeze({
  name: '@rolldown/binding-linux-x64-gnu', version: '1.2.13',
  repository: 'https://github.com/rolldown/rolldown',
  workflow: '.github/workflows/publish-to-npm.yml', ref: 'refs/heads/main',
  issuer: 'https://token.actions.githubusercontent.com',
});
const SLSA = 'https://slsa.dev/provenance/v1';
const PUBLISH = 'https://github.com/npm/attestation/tree/main/specs/publish/v0.1';
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const requireValue = (ok, reason) => { if (!ok) throw new Error(reason); };

export function readBounded(file, limit = 1024 * 1024) {
  const fd = fs.openSync(file, fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW | fs.constants.O_NONBLOCK);
  try {
    const before = fs.fstatSync(fd);
    requireValue(before.isFile() && before.size <= limit, 'unsafe_input');
    const bytes = Buffer.alloc(before.size + 1);
    const count = fs.readSync(fd, bytes, 0, bytes.length, 0);
    const after = fs.fstatSync(fd);
    requireValue(count === before.size && before.size === after.size && before.mtimeMs === after.mtimeMs, 'input_changed');
    return bytes.subarray(0, count);
  } finally { fs.closeSync(fd); }
}

export function statements(attestations, locked, expected = policy) {
  requireValue(locked?.version === expected.version && /^sha512-[A-Za-z0-9+/]{86}==$/.test(locked.integrity), 'invalid_lock_binding');
  requireValue(Array.isArray(attestations) && attestations.length === 2, 'invalid_attestations');
  const result = {};
  for (const entry of attestations) {
    requireValue([SLSA, PUBLISH].includes(entry.predicateType) && !result[entry.predicateType], 'invalid_predicate');
    const envelope = entry.bundle?.dsseEnvelope;
    requireValue(envelope?.payloadType === 'application/vnd.in-toto+json' && envelope.signatures?.length === 1, 'invalid_envelope');
    const logs = entry.bundle.verificationMaterial?.tlogEntries;
    requireValue(Array.isArray(logs) && logs.length > 0 && logs.length <= 8, 'missing_transparency_log');
    for (const log of logs) {
      const proof = log.inclusionProof;
      const checkpoint = proof?.checkpoint?.envelope?.split('\n');
      requireValue(checkpoint?.length >= 5 && proof.rootHash === checkpoint[2]
        && proof.treeSize === checkpoint[1], 'inconsistent_checkpoint');
    }
    const statement = JSON.parse(Buffer.from(envelope.payload, 'base64').toString('utf8'));
    requireValue(statement.predicateType === entry.predicateType && statement.subject?.length === 1, 'invalid_statement');
    const subject = statement.subject[0];
    requireValue(subject.name === `pkg:npm/${expected.name.replace('@', '%40')}@${expected.version}`
      && subject.digest?.sha512 === Buffer.from(locked.integrity.slice(7), 'base64').toString('hex'), 'subject_binding_changed');
    result[entry.predicateType] = { bundle: entry.bundle, statement };
  }
  const predicate = result[SLSA].statement.predicate;
  const definition = predicate.buildDefinition;
  const workflow = definition.externalParameters.workflow;
  requireValue(definition.buildType === 'https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1'
    && workflow.repository === expected.repository && workflow.path === expected.workflow && workflow.ref === expected.ref,
  'workflow_binding_changed');
  const deps = definition.resolvedDependencies;
  requireValue(deps?.length === 1 && deps[0].uri === `git+${expected.repository}@${expected.ref}`
    && /^[a-f0-9]{40}$/.test(deps[0].digest?.gitCommit), 'commit_binding_changed');
  const published = result[PUBLISH].statement.predicate;
  requireValue(published.name === expected.name && published.version === expected.version
    && published.registry === 'https://registry.npmjs.org', 'publish_binding_changed');
  return { ...result, commit: deps[0].digest.gitCommit };
}

export async function verify(attestations, locked, options) {
  // tufForceCache在缓存缺失／过期时仍会联网；离线CLI必须阻止该回退。
  const originalFetch = globalThis.fetch;
  if (options.offline) globalThis.fetch = async () => { throw new Error('offline_network_refused'); };
  try { return await verifyWithTrust(attestations, locked, options); }
  finally { globalThis.fetch = originalFetch; }
}

async function verifyWithTrust(attestations, locked, { npmRoot, cache, offline = false, expected = policy }) {
  const parsed = statements(attestations, locked, expected);
  const require = createRequire(path.join(path.resolve(npmRoot), 'package.json'));
  const sigstore = require('sigstore');
  const tuf = require('@sigstore/tuf');
  const options = { cachePath: path.resolve(cache), forceCache: offline, retry: 0, timeout: 10000 };
  const client = await tuf.initTUF(options);
  const keyBytes = await client.getTarget('registry.npmjs.org/keys.json');
  const keys = JSON.parse(keyBytes).keys;
  const provenance = parsed[SLSA].bundle;
  const identity = `${expected.repository}/${expected.workflow}@${expected.ref}`;
  const verifierOptions = {
    tufCachePath: options.cachePath, tufForceCache: true, retry: 0, timeout: 10000,
    ctLogThreshold: 1, tlogThreshold: 1,
  };
  const signer = await sigstore.verify(provenance, {
    ...verifierOptions,
    certificateIdentityURI: `^${identity.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`,
    certificateIssuer: expected.issuer,
  });
  // 使用签名证书中的旧版原始扩展校验来源；不能只相信可由构建者改写的正文。
  const oid = suffix => signer.identity.oids.find(x => x.oid.id.join('.') === `1.3.6.1.4.1.57264.1.${suffix}`)?.value.toString('utf8');
  requireValue(oid(3) === parsed.commit && oid(5) === expected.repository.slice('https://github.com/'.length)
    && oid(6) === expected.ref, 'certificate_source_changed');
  const publish = parsed[PUBLISH].bundle;
  const keyId = publish.dsseEnvelope.signatures[0].keyid;
  const times = publish.verificationMaterial.tlogEntries.map(x => Number(x.integratedTime) * 1000);
  requireValue(times.length > 0 && times.every(Number.isSafeInteger), 'invalid_publish_time');
  const key = keys.find(x => x.keyId === keyId && x.keyUsage === 'npm:attestations'
    && times.every(time => time >= Date.parse(x.publicKey.validFor.start)
      && (!x.publicKey.validFor.end || time < Date.parse(x.publicKey.validFor.end))));
  requireValue(key, 'untrusted_registry_key');
  await sigstore.verify(publish, {
    ...verifierOptions, keySelector: hint => hint === keyId
      ? `-----BEGIN PUBLIC KEY-----\n${key.publicKey.rawBytes}\n-----END PUBLIC KEY-----` : undefined,
  });
  return {
    schema_version: 1, verified_at: new Date().toISOString(),
    name: expected.name, version: expected.version, integrity: locked.integrity,
    repository: expected.repository, commit: parsed.commit,
    certificate_identity: signer.identity.subjectAlternativeName,
    certificate_issuer: signer.identity.extensions.issuer,
    registry_key_id: keyId, registry_keys_sha256: sha256(keyBytes),
    sigstore_version: require('sigstore/package.json').version,
    npm_version: require('./package.json').version,
    verifier_script_sha256: sha256(readBounded(new URL(import.meta.url))),
    ctlog_threshold: 1, tlog_threshold: 1,
    provenance_and_publish_verified: true,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const [input, lockFile, npmRoot, cache, mode] = process.argv.slice(2);
    requireValue(input && lockFile && npmRoot && cache && (!mode || mode === '--offline'),
      'usage: node scripts/verify_npm_provenance.mjs INPUT LOCK NPM_ROOT PROJECT_CACHE [--offline]');
    const raw = readBounded(input);
    const lock = readBounded(lockFile, 4 * 1024 * 1024);
    const result = await verify(JSON.parse(raw).attestations,
      JSON.parse(lock).packages[`node_modules/${policy.name}`], { npmRoot, cache, offline: !!mode });
    console.log(JSON.stringify({ ...result, attestations_sha256: sha256(raw), lock_sha256: sha256(lock) }, null, 2));
  } catch (error) { console.error(`${error.code || 'PROVENANCE_REJECTED'}: ${error.message}`); process.exitCode = 1; }
}
