const { memoryPartition } = require('./session-policy.cjs');
const { prepareSiteProfile, hasSiteProfile } = require('./profile.cjs');
const { configureSession } = require('./browser-role.cjs');

// 只由宿主创建，主界面和远端页面不能指定模式、目录或Session。
// 仅在非恢复副本且加密门控通过时允许开启受控持久站点Profile。
class SessionProfiles {
  #sessions = new Map();
  #owners = new WeakMap();
  #modes = new Map();
  #resolveSecurity = null;
  #securityPromise = null;
  #securitySettled = false;
  #defaultPersistentSites = new Set();
  #flushing = new Map();
  constructor({session, profile, security, recovery = false, resolveSecurity = null, defaultPersistentSites = []}) {
    this.session = session; this.profile = profile;
    this.recovery = !!recovery;
    this.persistent = !this.recovery && security?.mode === 'persistent';
    this.#resolveSecurity = !this.recovery && typeof resolveSecurity === 'function' ? resolveSecurity : null;
    for (const site of defaultPersistentSites) {
      memoryPartition(site);
      this.#defaultPersistentSites.add(site);
    }
  }
  ready(site) {
    memoryPartition(site);
    if (this.#resolveSecurity && !this.#securitySettled) return false;
    if (this.persistent && this.#defaultPersistentSites.has(site) && !this.#modes.has(site)) {
      this.#modes.set(site, 'persistent');
    }
    return true;
  }
  async ensure(site) {
    memoryPartition(site);
    if (this.#resolveSecurity && !this.#securityPromise) {
      const pending = Promise.resolve().then(() => this.#resolveSecurity()).then(status => {
        if (!this.recovery && status?.mode === 'persistent') {
          this.persistent = true;
          this.#securitySettled = true;
        } else if (['storage_unavailable', 'runtime_unverified'].includes(status?.reason)) {
          // 瞬时超时或密钥环暂锁不永久锁死本次运行，清空缓存允许下次切站或操作重试。
          if (this.#securityPromise === pending) this.#securityPromise = null;
          this.#securitySettled = false;
        } else {
          this.#securitySettled = true;
        }
        return status;
      }).catch(() => {
        if (this.#securityPromise === pending) this.#securityPromise = null;
        this.#securitySettled = false;
        return { mode: 'memory', reason: 'storage_unavailable' };
      });
      this.#securityPromise = pending;
    }
    if (this.#securityPromise) await this.#securityPromise;
    if (this.persistent && this.#defaultPersistentSites.has(site)) {
      this.#modes.set(site, 'persistent');
    }
    return this.mode(site);
  }
  get(site) {
    return this.open(site, this.mode(site));
  }
  current(site) {
    memoryPartition(site);
    return this.#sessions.get(`${site}:${this.mode(site)}`)?.isolated ?? null;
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
    const key = `${site}:${mode}`;
    let selected = this.#sessions.get(key);
    if (!selected) {
      this.profile?.verify();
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
      return selected.isolated;
    }
    if (!selected.directory) this.profile?.verify();
    this.verify(selected);
    return selected.isolated;
  }
  async clear(site) {
    memoryPartition(site);
    await this.ensure(site);
    this.profile?.verify();
    // 无论持久安全资格是否可用，先无条件清理本次运行的内存会话，绝不遗留当前内存 Cookie。
    const memory = this.open(site, 'memory');
    await memory.closeAllConnections();
    await memory.clearStorageData();
    await memory.clearCache();
    this.open(site, 'memory');
    // 只检查固定路径元数据；旧持久状态即使本次尚未打开也必须清理。
    const disk = this.#sessions.has(`${site}:persistent`) || this.profile && hasSiteProfile(this.profile,site);
    if (!disk) return;
    // 安全条件不足时不尝试打开旧持久目录，也不假称已退出。
    if (!this.persistent) throw new Error('session_persistence_unavailable');
    const persistent = this.open(site, 'persistent');
    await persistent.closeAllConnections();
    await persistent.clearStorageData();
    await persistent.clearCache();
    await this.flush(site, 'persistent');
    this.open(site, 'persistent');
  }
  async flushOpened(site) {
    memoryPartition(site);
    if (!this.persistent || !this.#sessions.has(`${site}:persistent`)) return false;
    await this.flush(site, 'persistent');
    return true;
  }
  async flush(site, mode = this.mode(site)) {
    if (mode !== 'persistent') throw new Error('session_not_persistent');
    const key = `${site}:${mode}`;
    const existing = this.#flushing.get(key);
    if (existing) return existing;
    const task = (async () => {
      const isolated = this.open(site, mode);
      isolated.flushStorageData();
      let timer;
      try {
        await Promise.race([isolated.cookies.flushStore(), new Promise((_,reject) => {
          timer = setTimeout(() => reject(new Error('session_flush_timeout')),5000);
          timer.unref?.();
        })]);
      } finally { clearTimeout(timer); }
      this.open(site, mode);
    })().finally(() => { if (this.#flushing.get(key) === task) this.#flushing.delete(key); });
    this.#flushing.set(key, task);
    return task;
  }
  verify({isolated, directory}) {
    directory?.verify();
    // Electron43的storagePath在内存Session中必须为null。
    // 接口缺失或路径不符不创建窗口，也不回退到另一份profile。
    if (isolated.storagePath !== (directory?.path ?? null)) throw new Error('session_storage_mismatch');
  }
}
module.exports = {SessionProfiles};
