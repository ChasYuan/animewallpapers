const SITES = ['yandere', 'konachan'];
const ACTIONS = new Set(['connect_account_read', 'restore_account_login', 'disconnect_account_read', 'cancel_account_read']);

// 复用Rust账号协调器授予／撤销许可；本层的磁盘ID始终只是待核对提示。
class AccountRecovery {
  active = new Map();
  revisions = new Map();
  generations = new Map();
  outcomes = new Map();
  rememberedLogins = new Map();
  started = false;
  constructor({ worker, lifecycle, eligible, prepare, flush, invalidate }) {
    this.worker = worker; this.lifecycle = lifecycle; this.eligible = eligible;
    this.prepare = prepare;
    this.flush = flush; this.invalidate=invalidate;
  }
  allowed(site) { return SITES.includes(site) && !this.lifecycle.blocked(site) && this.eligible(site) === true; }
  status(args) {
    if (!args || Array.isArray(args) || Object.keys(args).join() !== 'site' || !SITES.includes(args.site))
      throw {code:'invalid_input',message:'账号恢复状态参数无效'};
    const site = args.site, remembered = this.lifecycle.expected(site) !== undefined;
    const state = this.lifecycle.blocked(site) ? 'blocked' : !remembered ? 'not_saved'
      : !this.allowed(site) ? 'unavailable' : this.outcomes.get(site) ?? 'waiting';
    return {site, remembered, canRemember: this.allowed(site), state};
  }
  async request(command, args) {
    if (!ACTIONS.has(command)) return this.worker.request(command, args);
    if (command === 'cancel_account_read' && args && Object.hasOwn(args, 'cleanupGeneration')) {
      if (Object.keys(args).sort().join() !== 'cleanupGeneration,generation,site' || !SITES.includes(args.site)
        || !Number.isSafeInteger(args.generation) || args.generation < 1
        || !Number.isSafeInteger(args.cleanupGeneration) || args.cleanupGeneration <= args.generation)
        throw {code:'invalid_input',message:'登录取消参数无效'};
      // 关闭旧弹窗不能用新代次退出后来连接的账号；只处理它自己的记住登录。
      const login = this.rememberedLogins.get(args.site);
      if (login?.generation !== args.generation || login.revision !== this.revisions.get(args.site)) {
        // 取消可能先于原登录到达；仅封住迟到请求，不退出原有账号。
        if (args.generation > (this.generations.get(args.site) ?? 0))
          this.generations.set(args.site, args.cleanupGeneration);
        return {result:null};
      }
      command = 'disconnect_account_read';
      args = {site:args.site,generation:Math.max(args.cleanupGeneration, this.generations.get(args.site) ?? 0)};
    }
    const apiLogin = command === 'connect_account_read';
    const restoring = command === 'restore_account_login';
    if (restoring && (!args || Object.keys(args).sort().join() !== 'generation,site' || args.site !== 'konachan'))
      throw {code:'invalid_input',message:'恢复登录参数无效'};
    const connecting = apiLogin || restoring;
    if (apiLogin) {
      if (!args || Object.keys(args).sort().join() !== 'generation,input,remember'
        || !args.input || Object.keys(args.input).sort().join() !== 'password,site,username'
        || !SITES.includes(args.input.site) || typeof args.input.username !== 'string'
        || typeof args.input.password !== 'string' || typeof args.remember !== 'boolean'
        || Buffer.byteLength(args.input.username) > 128 || Buffer.byteLength(args.input.password) > 1024)
        throw {code:'invalid_input',message:'API登录参数无效'};
    }
    const remember = connecting && args?.remember === true;
    const site = apiLogin ? args.input.site : args?.site;
    if (!SITES.includes(site) || (!apiLogin && Object.keys(args).sort().join() !== 'generation,site')
      || !Number.isSafeInteger(args.generation) || args.generation < 1)
      throw {code:'invalid_input',message:'账号操作参数无效'};
    const previousGeneration = this.generations.get(site) ?? 0;
    // 登录／重核必须推进代次；重复请求不能进入失败清理并撤销当前账号绑定。
    if (args.generation < previousGeneration
      || args.generation === previousGeneration && connecting) {
      if (command === 'cancel_account_read') return {result:null};
      throw {code:'cancelled',message:'账号操作已更新'};
    }
    if (false && !this.allowed(site)) throw {code:'session_persistence_unavailable',message:'当前仅支持本次登录'};
    if(command==='cancel_account_read')this.invalidate?.(site,args.generation);
    this.generations.set(site, args.generation);
    const revision = (this.revisions.get(site) ?? 0) + 1;
    this.revisions.set(site, revision);
    if (connecting) {
      if (remember) this.rememberedLogins.set(site, {generation:args.generation,revision});
      else this.rememberedLogins.delete(site);
    }
    this.outcomes.set(site, command === 'cancel_account_read' ? 'cancelled' : 'waiting');
    if (this.revisions.get(site) !== revision || this.generations.get(site) !== args.generation)
      throw {code:'cancelled',message:'账号操作已更新'};
    let result;
    try {
      if (connecting || command === 'disconnect_account_read')
        this.prepare?.(site, args.generation, connecting ? 'login' : 'logout', false);
      const pending = this.worker.request(command, args);
      // 发送后账号协调帧不再保留输入对象；磁盘记录仍只有有限状态与待核对ID。
      if (apiLogin) args = {site,generation:args.generation};
      result = await pending;
    }
    catch (error) {
      if((apiLogin||restoring)&&site==='konachan')this.invalidate?.(site,args.generation);
      if (this.revisions.get(site) === revision) this.outcomes.set(site, 'failed');
      throw error;
    }
    if (connecting && (this.revisions.get(site) !== revision || this.generations.get(site) !== args.generation))
      throw {code:'cancelled',message:'账号操作已更新'};
    return result;
  }
}
module.exports = { AccountRecovery };
