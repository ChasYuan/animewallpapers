const { mkdirSync, lstatSync, realpathSync } = require('node:fs');
const { join, dirname, isAbsolute, resolve } = require('node:path');
const { isPrivateDirectoryStat, sameCanonicalPath } = require('./platform.cjs');

function failure() { return new Error('unsafe_desktop_profile'); }

// 只检查目录元数据，不读取Cookie、Local Storage或其他浏览器正文。
function directory(path, privatePath = false) {
  const stat = lstatSync(path, { bigint: true });
  if (!isPrivateDirectoryStat(stat, privatePath)) throw failure();
  return stat;
}

function prepareProfile(trial, recoveryId = null) {
  if (typeof trial !== 'string' || !isAbsolute(trial) || !sameCanonicalPath(resolve(trial), trial) || dirname(trial) === trial
    || (recoveryId !== null && (typeof recoveryId !== 'string' || !/^recovered-\d{1,16}-\d{1,20}$/.test(recoveryId)))) throw failure();
  const privatePaths = recoveryId === null ? [trial, join(trial, 'profile')]
    : [trial, join(trial, 'recovery-ui'), join(trial, 'recovery-ui', recoveryId)];
  return preparePrivateDirectories(privatePaths);
}

function preparePrivateDirectories(privatePaths) {
  const path = privatePaths.at(-1), missing = [];
  // 先检查整条已有路径，避免recursive mkdir沿链接向外写入。
  for (let current = path; ; current = dirname(current)) {
    try { directory(current, privatePaths.includes(current)); }
    catch (error) {
      if (error.code !== 'ENOENT') throw failure();
      missing.push(current);
    }
    if (dirname(current) === current) break;
  }
  for (const current of missing.reverse()) {
    // 不覆盖、不修复现有目录；并发创建也必须通过同样的核验。
    try { mkdirSync(current, {mode:0o700}); }
    catch (error) { if (error.code !== 'EEXIST') throw error; }
    directory(current, true);
  }
  const pins = privatePaths.map(path => ({path, stat:directory(path, true)}));
  const verify = () => {
    try {
      for (const { path, stat: previous } of pins) {
        const current = directory(path, true);
        if (!sameCanonicalPath(realpathSync(path), path) || current.dev !== previous.dev || current.ino !== previous.ino) throw failure();
      }
    } catch { throw failure(); }
  };
  verify();
  return {path, verify};
}
function prepareSiteProfile(profile, site) {
  if (!['yandere', 'konachan'].includes(site)) throw failure();
  profile.verify();
  const root = join(profile.path, 'webpage-profiles');
  const selected = preparePrivateDirectories([profile.path, root, join(root, site)]);
  return {path: selected.path, verify() { profile.verify(); selected.verify(); }};
}
function hasSiteProfile(profile, site) {
  if (!['yandere', 'konachan'].includes(site)) throw failure();
  profile.verify();
  for (const path of [join(profile.path, 'webpage-profiles'), join(profile.path, 'webpage-profiles', site)]) {
    try {
      directory(path, true);
      if (!sameCanonicalPath(realpathSync(path), path)) throw failure();
    } catch (error) {
      if (error.code === 'ENOENT') return false;
      throw failure();
    }
  }
  return true;
}
module.exports = {prepareProfile, prepareSiteProfile, hasSiteProfile};
