const { ORIGINS, createBrowser } = require('../backend/src/site_access/browser_role.cjs');
const { memoryPartition } = require('./session-policy.cjs');
const { SessionApi } = require('./session-api.cjs');
const { FrameApi } = require('./frame-api.cjs');
const { FrameJpeg } = require('./frame-jpeg.cjs');
const KINDS = new Set(['ready', 'challenge', 'layout', 'limit', 'busy', 'login', 'network', 'timeout', 'cancelled', 'closed', 'protocol']);
const failure = kind => ({ kind, html: '' });
function validClearRequest(request) {
  return !!request && Object.keys(request).sort().join() === 'generation,rid,site,url'
    && Number.isSafeInteger(request.rid) && request.rid > 0
    && Number.isSafeInteger(request.generation) && request.generation > 0
    && Object.hasOwn(ORIGINS, request.site)
    && request.url === ORIGINS[request.site] + '/user/logout';
}
class WebpageRoles {
  roles = new Map();
  requests = new Map();
  stopped = false;
  accountActions = new Map();
  constructor({ BrowserWindow, session, profiles, lifecycle, timeout = 300_000, timings = false, apiAuthorization = false, isolatedApi = false, apiVotes = false, onApiReady = () => {} }) {
    if (typeof apiAuthorization !== 'boolean' || typeof isolatedApi !== 'boolean') throw new Error('invalid_role');
    this.BrowserWindow = BrowserWindow; this.session = session;
    this.timeout = timeout; this.lifecycle = lifecycle; this.profiles = profiles;
    this.timings = timings === true;
    this.onApiReady = onApiReady;
    this.verificationRequest = Number.MAX_SAFE_INTEGER;
    const diagnosticSessions=new WeakMap();let diagnosticCount=0,nextSession=0;
    this.diagnostic=this.timings?(phase,site,isolated,fields)=>{
      if(diagnosticCount++>=64)return;
      if(!diagnosticSessions.has(isolated))diagnosticSessions.set(isolated,++nextSession);
      // 仅进程内编号、阶段和有限分类；不记录URL、正文、账号、凭据或Cookie。
      console.info('desktop_session_api',JSON.stringify({phase,site,session:diagnosticSessions.get(isolated),...fields}));
    }:undefined;
    this.apiAuthorization = apiAuthorization;
    this.isolatedApi = isolatedApi;
    const windowForSite=site=>this.browser(this.role(site));
    const authorizationRequired=site=>{
          // 先返回challenge并归还本次槽，再启动官网授权导航，避免导航取消覆盖错误分类。
          const role=this.role(site);
          if (role.verification) return;
          if (!role.authorizationTimer) role.authorizationTimer=setTimeout(()=>{
            role.authorizationTimer=null;
            try { if (!this.stopped && !role.clearing && !role.blocked && !role.verification) this.prepareApi({site,action:'open'}); }
            catch { /* 状态变化后由主界面显式恢复，不在定时器内重试。 */ }
          },0);
        };
    this.api = new SessionApi({
      onChallenge: site => { if (site === 'konachan') authorizationRequired(site); },
      allowVotes: apiVotes===true,
      accountAllowed:site=>site==='konachan'&&this.profiles?.mode(site)==='memory',
      jpegTransport:isolatedApi?new FrameJpeg({windowForSite,authorizationRequired}):undefined,
      transport: isolatedApi ? new FrameApi({windowForSite,authorizationRequired,diagnostic:this.diagnostic,allowVotes:apiVotes===true}) : undefined,
      sessionForSite: site => {
        const role = this.role(site);
        role.paused = false;
        const win = this.browser(role);
        const isolated = this.profiles?.get(site);
        if (!isolated || win.webContents.session !== isolated) throw new Error('api_session_mismatch');
        return isolated;
      },
      blocked: site => {
        const role = this.role(site);
        return this.stopped || role.clearing || role.blocked || !!this.lifecycle?.blocked(site);
      },
    });
  }
  prepareAccount(site, generation, kind, remember = false) {
    memoryPartition(site);
    if (!Number.isSafeInteger(generation) || generation < 1 || !['login','logout','restore'].includes(kind)
      || typeof remember !== 'boolean') throw new Error('invalid_account_action');
    const previous = this.accountActions.get(site);
    if (previous && generation <= previous.generation) throw {code:'cancelled',message:'账号操作已更新'};
    this.accountActions.set(site, {generation,kind,mode:kind === 'restore' || kind === 'login' && remember ? 'persistent' : 'memory'});
    this.api.cancelSite(site);
  }
  invalidateAccount(site,generation) {if(this.accountActions.get(site)?.generation===generation)this.api.cancelSite(site);}
  accountAction(request) {
    if (!('generation' in request)) return null;
    const action = this.accountActions.get(request.site);
    if (!action || action.generation !== request.generation
      || (request.purpose === 'restore' ? action.kind !== 'restore'
        : request.url.endsWith('/user/home') ? action.kind !== 'login' : action.kind === 'restore'))
      throw {code:'cancelled',message:'账号操作已更新'};
    return action;
  }
  role(site) {
    if (!this.roles.has(site)) this.roles.set(site, { site, tail: Promise.resolve(), window: null,
      paused: false, revision: 0, document: 0, blocked: this.lifecycle?.blocked(site) ?? false });
    return this.roles.get(site);
  }
  browser(role) {
    // 已有窗口同样复核目录和Session，不能只在首次创建时核验。
    this.profiles?.get(role.site);
    if (role.window) return role.window;
    const mode = this.profiles?.mode(role.site);
    const win = createBrowser({ BrowserWindow: this.BrowserWindow, session: this.session, site: role.site,
      sessionForSite: this.profiles ? site => this.profiles.get(site) : undefined,
      partition: memoryPartition(role.site), paused: () => role.paused || this.profiles?.mode(role.site) !== mode,
      apiAuthorization: (this.apiAuthorization || this.isolatedApi) && role.site === 'konachan',
      onNavigation: event => { if (event.isMainFrame) { role.revision++; if (!event.isSameDocument) {
        role.document++; if (this.isolatedApi) this.api.cancelSite(role.site);
      } } },
      onGone: () => { this.destroy(role); },
      onClosed: () => { if (role.window === win) { role.window = null; role.verification = null; } role.revision++; this.api.cancelSite(role.site); } });
    role.window = win;
    win.webContents.on('did-finish-load', () => { void this.verificationFinished(role, win); });
    win.webContents.on('did-stop-loading', () => { void this.verificationFinished(role, win); });
    return win;
  }
  async verificationFinished(role, win) {
    const check = role.verification;
    if (!check || check.busy || check.remaining <= 0 || check.document === role.document
      || this.stopped || role.window !== win || role.clearing || role.blocked
      || win.webContents.isLoadingMainFrame() || win.webContents.getURL() !== require('../backend/src/site_access/browser_role.cjs').API_AUTHORIZATION_URL) return;
    check.document = role.document; check.busy = true; check.remaining--;
    const document = role.document;
    try {
      // 只在用户完成一次页面加载后核验固定只读API，不读DOM、不轮询保活。
      this.api.resume(role.site);
      const found = await this.api.read({ rid: this.verificationRequest--, site: role.site,
        url: require('../backend/src/site_access/browser_role.cjs').API_AUTHORIZATION_URL });
      if (this.stopped || role.verification !== check || role.window !== win || role.document !== document) return;
      if (found.kind !== 'ready') {
        if (found.kind === 'challenge') { win.show(); win.focus(); }
        return;
      }
      let rows;
      try { rows = JSON.parse(found.body); } catch { return; }
      if (!Array.isArray(rows) || rows.length > 1 || rows.some(row => !row || !Number.isSafeInteger(row.id) || row.id <= 0)) return;
      role.verification = null; win.hide(); this.onApiReady(role.site);
    } catch { /* 核验失败保留窗口和手动恢复，不自动重发。 */ } finally {
      check.busy = false;
      if (role.verification === check && role.document !== document) void this.verificationFinished(role, win);
    }
  }
  destroy(role) {
    role.verification = null;
    clearTimeout(role.authorizationTimer);role.authorizationTimer=null;
    this.api.cancelSite(role.site);
    const win = role.window;
    role.window = null; role.revision++; role.paused = true;
    if (win && !win.isDestroyed()) { win.webContents.stop(); win.destroy(); }
    // 仅回收窗口与在途脚本；本站Session继续隔离保留，不导出Cookie。
  }
  async read(request) {
    if (!validClearRequest(request) || this.stopped || this.requests.has(request.rid)) return failure('protocol');
    try { this.accountAction(request); } catch { return failure('cancelled'); }
    return this.clear(this.role(request.site), request);
  }
  async clear(role, request) {
    if (role.clearing) return failure('busy');
    role.clearing = true; role.blocked = true;
    this.api.cancelSite(role.site);
    for (const active of this.requests.values()) if (active.site === role.site) active.controller.abort('cancelled');
    this.destroy(role);
    const controller = new AbortController();
    this.requests.set(request.rid, {controller, site: role.site});
    // 不导航退出路由；清本站两种旧状态，失败后继续阻止访问，等待显式重试。
    const previous = role.tail;
    const run = (async () => {
      // 先持久撤权再等旧任务；排空卡住或超时也不能让重启恢复旧账号。
      // 落盘失败不开始清理、不解除本站阻断。
      await this.lifecycle?.revoke(role.site);
      await previous;
      if (this.profiles) await this.profiles.clear(role.site);
      else {
        const isolated = this.session.fromPartition(memoryPartition(role.site), {cache:false});
        await isolated.closeAllConnections();
        await isolated.clearStorageData();
        await isolated.clearCache();
      }
      const action = this.accountAction(request);
      if (action) this.profiles?.select(role.site, action.mode);
      this.profiles?.get(role.site);
      await this.lifecycle?.cleaned(role.site);
      role.blocked = false;
      return failure(controller.signal.aborted || this.stopped ? 'cancelled' : 'ready');
    })();
    const cleanup = run.catch(() => failure('protocol')).finally(() => {
      role.clearing = false; this.requests.delete(request.rid);
    });
    role.tail = cleanup;
    let timer;
    try { return await Promise.race([cleanup, new Promise(resolve => { timer = setTimeout(() => resolve(failure('timeout')), Math.min(this.timeout, 10_000)); })]); }
    finally { clearTimeout(timer); }
  }
  cancel(request) {
    const active = this.requests.get(request.rid);
    if (active?.site === request.site) active.controller.abort('cancelled');
    this.api.cancel(request);
  }
  prepareApi(args) {
    if (!args || Object.keys(args).sort().join() !== 'action,site' || args.site !== 'konachan'
      || !['open','resume'].includes(args.action) || !this.isolatedApi) throw {code:'invalid_input',message:'API验证请求无效'};
    const role=this.role(args.site);
    if (this.stopped || role.clearing || role.blocked || this.lifecycle?.blocked(args.site))
      throw {code:'busy',message:'本站状态仍在清理，请稍后重试'};
    role.paused=false;
    const win=this.browser(role);
    if (args.action === 'resume') {
      if (win.webContents.isLoadingMainFrame() || !win.webContents.getURL().startsWith(ORIGINS[args.site]+'/'))
        throw {code:'challenge',message:'请先完成官网验证并等待加载结束'};
      role.verification = null;
      this.api.resume(args.site);this.diagnostic?.('resume',args.site,win.webContents.session,{frameReady:true});win.hide();return null;
    }
    const {API_AUTHORIZATION_URL}=require('../backend/src/site_access/browser_role.cjs');
    role.verification = { document: -1, remaining: 4, busy: false };
    this.api.cancelSite(args.site);
    // 仅需建立访问环境或API已返回挑战时自动进入；页面加载前即显示以供人工验证。
    win.show();win.focus();
    // 显式打开也刷新已显示的固定API，不能拿过期JSON页面冒充本次验证。
    if (!win.webContents.isLoadingMainFrame())
      void win.loadURL(API_AUTHORIZATION_URL).catch(()=>{});
    return null;
  }
  closeWindow(args) {
    if (!args || Object.keys(args).join() !== 'site' || !Object.hasOwn(ORIGINS, args.site))
      throw { code: 'invalid_input', message: '网页窗口请求无效' };
    if (this.stopped) throw { code: 'desktop_unavailable', message: '网页宿主已停止' };
    const role = this.roles.get(args.site);
    if (!role) return null;
    if (role.clearing || role.blocked) throw { code: 'busy', message: '本站登录状态仍在清理，请完成后重试' };
    // 只中止本站队列并回收窗口；关闭窗口与退出账号分开，不清隔离分区。
    for (const active of this.requests.values()) if (active.site === role.site) active.controller.abort('cancelled');
    this.api.cancelSite(role.site);
    this.destroy(role);
    return null;
  }
  close() {
    this.stopped = true;
    this.api.close();
    for (const request of this.requests.values()) request.controller.abort('cancelled');
    for (const role of this.roles.values()) this.destroy(role);
  }
}
module.exports = { WebpageRoles, validClearRequest, KINDS };
