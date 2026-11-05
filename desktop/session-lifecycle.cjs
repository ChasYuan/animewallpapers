const fs = require('node:fs/promises');
const { constants } = require('node:fs');
const { join, dirname } = require('node:path');
const { randomUUID } = require('node:crypto');
const { memoryPartition } = require('./session-policy.cjs');

// 只保存撤权状态及待核对的稳定账号ID；不保存Cookie、凭据或浏览器profile。
class SessionLifecycle {
  states = new Map();
  identities = new Map();
  writes = new Map();
  directoryIdentity = null;
  constructor(directory) { this.directory = directory; }
  static async open(directory) {
    const lifecycle = new SessionLifecycle(directory);
    const parentPath = dirname(directory);
    const parentStat = await fs.lstat(parentPath, {bigint:true});
    if (!parentStat.isDirectory() || parentStat.uid !== BigInt(process.getuid())
      || (parentStat.mode & 0o7777n) !== 0o700n || await fs.realpath(parentPath) !== parentPath)
      throw new Error('unsafe_session_state_directory');
    try { await fs.mkdir(directory, { mode: 0o700 }); }
    catch (error) { if (error.code !== 'EEXIST') throw error; }
    await lifecycle.checkDirectory();
    const parent = await fs.open(dirname(directory), constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW);
    try { await parent.sync(); } finally { await parent.close(); }
    for (const site of ['yandere', 'konachan']) {
      let file;
      try {
        file = await fs.open(lifecycle.path(site), constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
        const stat = await file.stat();
        if (!stat.isFile() || stat.uid !== process.getuid() || stat.nlink !== 1
          || (stat.mode & 0o777) !== 0o600 || stat.size > 128) throw new Error('invalid_session_state');
        const buffer = Buffer.alloc(129);
        const { bytesRead } = await file.read(buffer, 0, buffer.length, 0);
        if (bytesRead > 128) throw new Error('invalid_session_state');
        const value = JSON.parse(buffer.subarray(0, bytesRead).toString('utf8'));
        const revoked = Object.keys(value).sort().join() === 'state,v' && value.v === 1
          && ['cleanup_pending', 'revoked'].includes(value.state);
        const remembered = Object.keys(value).sort().join() === 'remoteUserId,state,v' && value.v === 2
          && value.state === 'remembered' && Number.isSafeInteger(value.remoteUserId) && value.remoteUserId > 0;
        if (!revoked && !remembered) throw new Error('invalid_session_state');
        lifecycle.states.set(site, value.state);
        if (remembered) lifecycle.identities.set(site, value.remoteUserId);
      } catch (error) {
        if (error.code !== 'ENOENT') lifecycle.states.set(site, 'invalid');
      } finally { await file?.close(); }
    }
    return lifecycle;
  }
  path(site) { memoryPartition(site); return join(this.directory, `${site}.json`); }
  blocked(site) { this.path(site); return ['cleanup_pending', 'invalid'].includes(this.states.get(site)); }
  expected(site) { this.path(site); return this.states.get(site) === 'remembered' ? this.identities.get(site) : undefined; }
  async remember(site, remoteUserId) {
    if (!Number.isSafeInteger(remoteUserId) || remoteUserId < 1 || this.blocked(site)) throw new Error('invalid_session_identity');
    await this.write(site, 'remembered', remoteUserId);
  }
  async checkDirectory() {
    const stat = await fs.lstat(this.directory, {bigint:true});
    if (!stat.isDirectory() || stat.uid !== BigInt(process.getuid()) || (stat.mode & 0o7777n) !== 0o700n
      || await fs.realpath(this.directory) !== this.directory
      || (this.directoryIdentity && (stat.dev !== this.directoryIdentity.dev || stat.ino !== this.directoryIdentity.ino)))
      throw new Error('unsafe_session_state_directory');
    this.directoryIdentity ??= {dev:stat.dev,ino:stat.ino};
  }
  write(site, state, remoteUserId) {
    this.path(site);
    // 同站串行提交，避免较早的记住操作在较新的退出之后覆盖撤权记录。
    const pending = (this.writes.get(site) ?? Promise.resolve()).then(() => this.commit(site, state, remoteUserId));
    const settled = pending.catch(() => {}).finally(() => {
      if (this.writes.get(site) === settled) this.writes.delete(site);
    });
    this.writes.set(site, settled);
    return pending;
  }
  async commit(site, state, remoteUserId) {
    const path = this.path(site);
    await this.checkDirectory();
    // 临时文件不承载恢复许可；崩溃遗留文件不覆盖、不作为正式状态读取。
    const temporary = `${path}.${randomUUID()}.tmp`;
    let file, created = false, renamed = false;
    try {
      file = await fs.open(temporary, 'wx', 0o600);
      created = true;
      await file.writeFile(JSON.stringify(state === 'remembered' ? { v: 2, state, remoteUserId } : { v: 1, state }));
      await file.sync();
      await file.close(); file = null;
      await this.checkDirectory();
      await fs.rename(temporary, path); renamed = true;
      await this.checkDirectory();
      const directory = await fs.open(this.directory, constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW);
      try { await directory.sync(); } finally { await directory.close(); }
      if (state !== 'remembered' || this.states.get(site) !== 'cleanup_pending') {
        this.states.set(site, state);
        if (state === 'remembered') this.identities.set(site, remoteUserId);
        else this.identities.delete(site);
      }
    } finally {
      await file?.close();
      if (created && !renamed) await this.checkDirectory().then(() => fs.unlink(temporary)).catch(() => {});
    }
  }
  async revoke(site) {
    this.path(site);
    this.states.set(site, 'cleanup_pending');
    this.identities.delete(site);
    await this.write(site, 'cleanup_pending');
  }
  async cleaned(site) {
    if (this.states.get(site) !== 'cleanup_pending') throw new Error('session_not_revoked');
    // 清理成功只解除网页访问阻断，仍明确保持撤权，不能恢复旧账号许可。
    await this.write(site, 'revoked');
  }
}
module.exports = { SessionLifecycle };
