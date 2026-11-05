const { memoryPartition } = require('./session-policy.cjs');
const { prepareSiteProfile, hasSiteProfile } = require('./profile.cjs');
const { configureSession } = require('../backend/src/site_access/browser_role.cjs');

// 只由宿主创建，主界面和远端页面不能指定模式、目录或Session。
// 持久分支供安全验收后的接线使用；当前生产门控始终返回memory。
class SessionProfiles {
  #sessions = new Map();
  #owners = new WeakMap();
  #modes = new Map();
  constructor({session, profile, security, recovery = false}) {
    this.session = session; this.profile = profile;
    this.persistent = !recovery && security?.mode === 'persistent';
  }
  get(site) {
    return this.open(site, this.mode(site));
  }
  mode(site) { memoryPartition(site); return this.#modes.get(site) ?? 'memory'; }
  select(site, mode) {
    if (!['memory','persistent'].includes(mode)) throw new Error('invalid_session_mode');
    const isolated = this.open(site, mode);
    this.#modes.set(site, mode);
    return isolated;
  }
  open(site, mode) {
    const partition = memoryPartition(site); // 未知站点在任何目录／Session操作前拒绝。
    if (mode === 'persistent' && !this.persistent) throw new Error('session_persistence_unavailable');
    this.profile?.verify();
    const key = `${site}:${mode}`;
    let selected = this.#sessions.get(key);
    if (!selected) {
      const directory = mode === 'persistent' ? prepareSiteProfile(this.profile, site) : null;
      const isolated = directory ? this.session.fromPath(directory.path, {cache:false})
        : this.session.fromPartition(partition, {cache:false});
      selected = {isolated, directory};
      this.verify(selected);
      // 尚未创建窗口、仅为清理打开的旧profile也先禁止请求／权限／下载。
      configureSession(isolated, {site,partition,paused:()=>true});
      const owner = this.#owners.get(isolated);
      if (owner && owner !== key) throw new Error('session_isolation');
      this.#owners.set(isolated, key);
      this.#sessions.set(key, selected);
    }
    this.verify(selected);
    return selected.isolated;
  }
  async clear(site) {
    memoryPartition(site);
    this.profile?.verify();
    // 只检查固定路径元数据；旧持久状态即使本次尚未打开也必须清理。
    const disk = this.#sessions.has(`${site}:persistent`) || this.profile && hasSiteProfile(this.profile,site);
    const modes = disk ? ['memory','persistent'] : ['memory'];
    // 安全条件不足时不尝试打开旧持久目录，也不假称已退出。
    if (disk && !this.persistent) throw new Error('session_persistence_unavailable');
    for (const mode of modes) {
      const isolated = this.open(site, mode);
      await isolated.closeAllConnections();
      await isolated.clearStorageData();
      await isolated.clearCache();
      if (mode === 'persistent') await this.flush(site, mode);
      this.open(site, mode);
    }
  }
  async flush(site, mode = this.mode(site)) {
    if (mode !== 'persistent') throw new Error('session_not_persistent');
    const isolated = this.open(site, mode);
    isolated.flushStorageData();
    let timer;
    try {
      await Promise.race([isolated.cookies.flushStore(), new Promise((_,reject) => {
        timer = setTimeout(() => reject(new Error('session_flush_timeout')),5000);
      })]);
    } finally { clearTimeout(timer); }
    this.open(site, mode);
  }
  verify({isolated, directory}) {
    directory?.verify();
    // Electron43的storagePath在内存Session中必须为null。
    // 接口缺失或路径不符不创建窗口，也不回退到另一份profile。
    if (isolated.storagePath !== (directory?.path ?? null)) throw new Error('session_storage_mismatch');
  }
}
module.exports = {SessionProfiles};
