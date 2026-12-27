// 构建清单绑定宿主、界面和worker；拒绝混用旧二进制或部分构建。
const { readFileSync, lstatSync, realpathSync, readdirSync, openSync, closeSync, readSync, fstatSync } = require('node:fs');
const { join, resolve, relative, isAbsolute } = require('node:path');
const { createHash } = require('node:crypto');
const { workerFilename, sameCanonicalPath, openReadOnlyFlags, assertNotSymlinkSync } = require('./platform.cjs');
const MAX_BUILD_FILE_BYTES = 512 * 1024 * 1024;
function digestFile(path) {
  assertNotSymlinkSync(path, 'file');
  const fd = openSync(path, openReadOnlyFlags());
  try {
    const before = fstatSync(fd);
    if (!before.isFile() || !Number.isSafeInteger(before.size) || before.size > MAX_BUILD_FILE_BYTES)
      throw new Error('desktop_build_file_limit');
    const digest = createHash('sha256'), buffer = Buffer.allocUnsafe(64 * 1024);
    let total = 0;
    for (;;) {
      const count = readSync(fd, buffer, 0, Math.min(buffer.length, before.size + 1 - total), null);
      if (!count) break;
      total += count;
      if (total > before.size) throw new Error('desktop_build_file_changed');
      digest.update(buffer.subarray(0, count));
    }
    const after = fstatSync(fd);
    if (total !== before.size || after.size !== before.size || after.mtimeMs !== before.mtimeMs)
      throw new Error('desktop_build_file_changed');
    return digest.digest('hex');
  } finally { closeSync(fd); }
}
function checkedPath(root, name) {
  if (typeof name !== 'string' || !name || name.includes('\\') || name.split('/').some(p => !p || p === '.' || p === '..'))
    throw new Error('desktop_build_path');
  const path = resolve(root, name), rel = relative(root, path);
  if (isAbsolute(rel) || rel.startsWith('..') || !sameCanonicalPath(realpathSync(path), path) || !lstatSync(path).isFile()) throw new Error('desktop_build_path');
  return path;
}
function loadLayout(root, profile = 'release') {
  if (!['debug', 'release'].includes(profile)) throw new Error('desktop_build_profile');
  let manifest, packaged = false;
  try {
    manifest = JSON.parse(readFileSync(join(root, 'desktop-distribution.json'), 'utf8'));
    packaged = true;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    manifest = JSON.parse(readFileSync(join(root, '.tools', `desktop-build-${profile}.json`), 'utf8'));
  }
  if (manifest.v !== 1 || manifest.profile !== (packaged ? 'release' : profile)
    || manifest.identifier !== 'io.github.ChasYuan.animewallpaper.electron-trial'
    || typeof manifest.version !== 'string' || !manifest.files || typeof manifest.files !== 'object'
    || Array.isArray(manifest.files) || Object.keys(manifest.files).length > 4096) throw new Error('desktop_build_manifest');
  // app内只允许固定布局；主界面／worker不能由环境变量或清单指向任意位置。
  const workerName = workerFilename();
  const worker = packaged ? `worker/${workerName}` : `.tools/target/${profile}/${workerName}`;
  const ui = packaged ? 'ui' : profile === 'debug' ? '.tools/electron-debug-ui' : '.tools/electron-ui';
  for (const required of [worker, `${ui}/index.html`, 'desktop/main.cjs', 'desktop/preload.cjs',
    'desktop/browser-role.cjs']) {
    if (!Object.hasOwn(manifest.files, required)) throw new Error('desktop_build_incomplete');
  }
  for (const [name, digest] of Object.entries(manifest.files)) {
    if (!/^[a-f0-9]{64}$/.test(digest) || digestFile(checkedPath(root, name)) !== digest)
      throw new Error('desktop_build_changed: 请重新构建完整桌面入口');
  }
  for (const name of readdirSync(join(root, 'desktop'))) {
    if (!Object.hasOwn(manifest.files, `desktop/${name}`)) throw new Error('desktop_build_extra_module');
  }
  for (const name of readdirSync(join(root, ui, 'assets'))) {
    if (!Object.hasOwn(manifest.files, `${ui}/assets/${name}`)) throw new Error('desktop_build_extra_asset');
  }
  // 窗口与界面共用同一份已核验品牌图，不依赖源码路径或系统Electron图标。
  const icons = Object.keys(manifest.files).filter(name => name.startsWith(`${ui}/assets/`)
    && /^brand-tile-[\w-]+\.png$/.test(name.slice(`${ui}/assets/`.length)));
  if (icons.length !== 1) throw new Error('desktop_build_icon');
  return { packaged, manifest, worker: join(root, worker), workerSha: manifest.files[worker], workerBytes: lstatSync(join(root, worker)).size, ui: join(root, ui), icon: join(root, icons[0]) };
}
module.exports = { loadLayout, digestFile, MAX_BUILD_FILE_BYTES };
