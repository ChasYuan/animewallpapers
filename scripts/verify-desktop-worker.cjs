// 构建收尾复用真正的worker管道／身份校验；只创建任务专属临时业务目录。
const { mkdtempSync, rmSync } = require('node:fs');
const { join, resolve } = require('node:path');
const { tmpdir } = require('node:os');
const { Worker, verifyIdentity } = require('../desktop/worker.cjs');

async function verify(binary, expected) {
  const directory = mkdtempSync(join(tmpdir(), 'anime-desktop-identity-'));
  let worker;
  try {
    worker = new Worker(resolve(binary), directory);
    return await verifyIdentity(worker, expected);
  } finally {
    await worker?.stop();
    rmSync(directory, {recursive:true,force:true});
  }
}
module.exports = { verify };
if (require.main === module) {
  const [binary, version, sha256, bytes, ...extra] = process.argv.slice(2);
  if (!binary || extra.length) process.exitCode = 1;
  else verify(binary, {version,sha256,bytes:Number(bytes)}).then(identity => {
    process.stdout.write(JSON.stringify({passed:true,...identity}) + '\n');
  }).catch(() => { process.stderr.write('desktop_worker_identity_preflight_failed\n'); process.exitCode = 1; });
}
