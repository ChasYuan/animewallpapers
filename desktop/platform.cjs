// 跨平台桌面宿主薄适配层：集中收口 Linux/Windows 路径、权限、文件标志与运行时差异。
const { constants, lstatSync, realpathSync } = require('node:fs');
const fs = require('node:fs/promises');
const { dirname, join, resolve } = require('node:path');

function isWindows(platform = process.platform) {
  return platform === 'win32';
}

function isLinux(platform = process.platform) {
  return platform === 'linux';
}

function workerFilename(platform = process.platform) {
  return isWindows(platform) ? 'desktop-worker.exe' : 'desktop-worker';
}

function customTitlebarEnabled(platform = process.platform, env = process.env) {
  return (isLinux(platform) || isWindows(platform)) && env.ANIMEWALLPAPER_SYSTEM_TITLEBAR !== '1';
}

function isValidAbsolutePath(value, platform = process.platform) {
  if (typeof value !== 'string' || !value || value.length > 4096 || value.includes('\0') || /\p{Cc}/u.test(value)) {
    return false;
  }
  if (isWindows(platform)) {
    // 仅接受常规本地盘符绝对路径（如 C:\...）；拒绝 UNC 网络共享、设备路径 \\.\ 与 verbatim \\?\。
    return /^[A-Za-z]:\\/.test(value);
  }
  return value.startsWith('/') && !value.startsWith('//');
}

function appDataRoot(app, layout, root, platform = process.platform, env = process.env) {
  if (!layout.packaged) return join(root, '.tools', 'electron-d1');
  if (isWindows(platform)) {
    const base = isValidAbsolutePath(env.LOCALAPPDATA, 'win32') ? env.LOCALAPPDATA : app.getPath('appData');
    return join(base, layout.manifest.identifier);
  }
  const base = env.XDG_DATA_HOME?.startsWith('/') ? env.XDG_DATA_HOME : join(app.getPath('home'), '.local', 'share');
  return join(base, layout.manifest.identifier);
}

function normalizePathForCompare(value, platform = process.platform) {
  if (!isWindows(platform)) return value;
  return value.replace(/^\\\\\?\\/, '').replaceAll('/', '\\').toLowerCase();
}

function sameCanonicalPath(a, b, platform = process.platform) {
  return normalizePathForCompare(a, platform) === normalizePathForCompare(b, platform);
}

function isSafeRealPathSync(targetPath, platform = process.platform) {
  const real = realpathSync(targetPath);
  if (!isWindows(platform)) return sameCanonicalPath(real, targetPath, platform);
  if (!sameCanonicalPath(resolve(targetPath), targetPath, 'win32')) return false;
  if (sameCanonicalPath(real, targetPath, 'win32')) return !lstatSync(targetPath).isSymbolicLink();
  // Windows 8.3 短路径名（如 RUNNER~1）经 GetFinalPathNameByHandleW 展开后与原字面不同，
  // 仅当整条祖先链无符号链接/联接点、目标 (dev, ino) 一致且目录层数相同时才放行。
  for (let current = targetPath; ; current = dirname(current)) {
    if (lstatSync(current).isSymbolicLink()) return false;
    const parent = dirname(current);
    if (parent === current) break;
  }
  const targetStat = lstatSync(targetPath, { bigint: true });
  const realStat = lstatSync(real, { bigint: true });
  return targetStat.dev === realStat.dev && targetStat.ino === realStat.ino
    && normalizePathForCompare(real, 'win32').split('\\').length === normalizePathForCompare(targetPath, 'win32').split('\\').length;
}

async function isSafeRealPath(targetPath, platform = process.platform) {
  const real = await fs.realpath(targetPath);
  if (!isWindows(platform)) return sameCanonicalPath(real, targetPath, platform);
  if (!sameCanonicalPath(resolve(targetPath), targetPath, 'win32')) return false;
  if (sameCanonicalPath(real, targetPath, 'win32')) return !(await fs.lstat(targetPath)).isSymbolicLink();
  for (let current = targetPath; ; current = dirname(current)) {
    if ((await fs.lstat(current)).isSymbolicLink()) return false;
    const parent = dirname(current);
    if (parent === current) break;
  }
  const targetStat = await fs.lstat(targetPath, { bigint: true });
  const realStat = await fs.lstat(real, { bigint: true });
  return targetStat.dev === realStat.dev && targetStat.ino === realStat.ino
    && normalizePathForCompare(real, 'win32').split('\\').length === normalizePathForCompare(targetPath, 'win32').split('\\').length;
}

function openReadOnlyFlags({ nofollow = true, nonblock = false, platform = process.platform } = {}) {
  if (isWindows(platform)) return constants.O_RDONLY;
  return constants.O_RDONLY
    | (nofollow ? (constants.O_NOFOLLOW ?? 0) : 0)
    | (nonblock ? (constants.O_NONBLOCK ?? 0) : 0);
}

function assertNotSymlinkSync(path, expectedKind) {
  const stat = lstatSync(path);
  if (stat.isSymbolicLink() || (expectedKind === 'file' ? !stat.isFile() : !stat.isDirectory())) {
    throw new Error('unsafe_symlink_or_type');
  }
  return stat;
}

function isPrivateDirectoryStat(stat, privatePath, platform = process.platform) {
  if (!stat.isDirectory() || stat.isSymbolicLink()) return false;
  if (!privatePath || isWindows(platform)) return true;
  const uid = typeof stat.uid === 'bigint' ? BigInt(process.getuid()) : process.getuid();
  const modeMask = typeof stat.mode === 'bigint' ? 0o7777n : 0o7777;
  const modeDir = typeof stat.mode === 'bigint' ? 0o700n : 0o700;
  return stat.uid === uid && (stat.mode & modeMask) === modeDir;
}

function isPrivateFileStat(stat, platform = process.platform) {
  if (!stat.isFile() || stat.isSymbolicLink()) return false;
  if (isWindows(platform)) return stat.nlink === 1 || stat.nlink === 1n;
  const uid = typeof stat.uid === 'bigint' ? BigInt(process.getuid()) : process.getuid();
  const modeMask = typeof stat.mode === 'bigint' ? 0o777n : 0o777;
  const modeFile = typeof stat.mode === 'bigint' ? 0o600n : 0o600;
  return stat.uid === uid && (stat.nlink === 1 || stat.nlink === 1n) && (stat.mode & modeMask) === modeFile;
}

async function syncDirectoryAsync(directoryPath, platform = process.platform) {
  if (isWindows(platform)) {
    const stat = await fs.lstat(directoryPath);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('unsafe_directory');
    return;
  }
  const handle = await fs.open(directoryPath, constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW);
  try { await handle.sync(); } finally { await handle.close(); }
}

function defaultExecutablePath(platform = process.platform) {
  return isLinux(platform) ? '/proc/self/exe' : process.execPath;
}

function allowedRuntimeArgs(runtimeArgs, platform = process.platform) {
  if (!Array.isArray(runtimeArgs)) return false;
  if (runtimeArgs.length === 0) return true;
  return isLinux(platform) && runtimeArgs.length === 1 && runtimeArgs[0] === '--disable-setuid-sandbox';
}

module.exports = {
  isWindows,
  isLinux,
  workerFilename,
  customTitlebarEnabled,
  isValidAbsolutePath,
  appDataRoot,
  sameCanonicalPath,
  isSafeRealPathSync,
  isSafeRealPath,
  openReadOnlyFlags,
  assertNotSymlinkSync,
  isPrivateDirectoryStat,
  isPrivateFileStat,
  syncDirectoryAsync,
  defaultExecutablePath,
  allowedRuntimeArgs,
};
