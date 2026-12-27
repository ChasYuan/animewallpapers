const { ORIGINS, API_AUTHORIZATION_URL, createBrowser } = require('./browser-role.cjs');
const { memoryPartition } = require('./session-policy.cjs');
const { SessionApi } = require('./session-api.cjs');
const { FrameApi } = require('./frame-api.cjs');
const { FrameJpeg } = require('./frame-jpeg.cjs');
const KINDS = new Set(['ready', 'challenge', 'layout', 'limit', 'busy', 'login', 'network', 'timeout', 'cancelled', 'closed', 'protocol']);
const failure = kind => ({ kind, html: '' });
function headerValue(headers, name) {
  if (!headers) return null;
  const target = name.toLowerCase();
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === target) return Array.isArray(value) ? value.join(', ') : String(value);
  }
  return null;
}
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
    this.hookedSessions = new WeakSet();
    this.api = new SessionApi({
      onChallenge: site => { if (site === 'konachan') authorizationRequired(site); },
      allowVotes: apiVotes===true,
      accountAllowed:site=>site==='konachan'&&['memory','persistent'].includes(this.profiles?.mode(site)),
      prepareSite: (site, { signal }) => {
        const securityReady = !this.profiles?.ready || this.profiles.ready(site);
        const frameReady = !(this.isolatedApi && site === 'konachan') || this.isFrameReady(site);
        if (securityReady && frameReady) return null;
        return (async () => {
          if (!securityReady) await this.profiles?.ensure?.(site);
          if (signal?.aborted) return { kind: signal.reason === 'timeout' ? 'timeout' : 'cancelled' };
          if (this.isolatedApi && site === 'konachan') return this.ensureFrameReady(site, { signal });
          return { kind: 'ready' };
        })();
      },
      jpegTransport:isolatedApi?new FrameJpeg({windowForSite,authorizationRequired}):undefined,
      transport: isolatedApi ? new FrameApi({windowForSite,authorizationRequired,diagnostic:this.diagnostic,allowVotes:apiVotes===true}) : undefined,
      sessionForSite: site => {
        const role = this.role(site);
        role.paused = false;
        const isolated = this.profiles?.get(site);
        const win = this.browser(role, { verified: true });
        if (!isolated || win.webContents.session !== isolated) throw new Error('api_session_mismatch');
        return isolated;
      },
      sameSession: (site, isolated) => {
        const role = this.roles.get(site);
        if (!role || role.paused || !role.window || role.window.isDestroyed()) return false;
        const current = this.profiles?.current ? this.profiles.current(site) : this.profiles?.get(site);
        return !!current && current === isolated && role.window.webContents.session === isolated;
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
    const persistentKonachan = site === 'konachan' && this.profiles?.persistent === true;
    this.accountActions.set(site, {
      generation,
      kind,
      mode: persistentKonachan || kind === 'restore' || kind === 'login' && remember ? 'persistent' : 'memory',
    });
    const role = this.roles.get(site);
    if (role) this.finishWarmup(role, { kind: 'cancelled' });
    this.api.cancelSite(site);
  }
  invalidateAccount(site,generation) {
    if (this.accountActions.get(site)?.generation === generation) {
      const role = this.roles.get(site);
      if (role) this.finishWarmup(role, { kind: 'cancelled' });
      this.api.cancelSite(site);
    }
  }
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
      paused: false, document: 0, lastMainResponse: null, warmup: null,
      blocked: this.lifecycle?.blocked(site) ?? false });
    return this.roles.get(site);
  }
  flushSite(site) {
    return Promise.resolve().then(() => this.profiles?.flushOpened?.(site)).catch(() => {});
  }
  finishWarmup(role, outcome) {
    const warmup = role?.warmup;
    if (!warmup || warmup.settled) return;
    warmup.settled = true;
    clearTimeout(warmup.timer);
    if (role.warmup === warmup) role.warmup = null;
    warmup.resolve(outcome);
  }
  hookHeaders(role, isolated) {
    if (role.site !== 'konachan' || this.hookedSessions.has(isolated)
      || typeof isolated?.webRequest?.onHeadersReceived !== 'function') return;
    this.hookedSessions.add(isolated);
    isolated.webRequest.onHeadersReceived({ urls: ['https://konachan.com/*'] }, (details, callback) => {
      try {
        if (details.resourceType === 'mainFrame') {
          const win = role.window;
          const matchingWindow = !!win && !win.isDestroyed()
            && (details.webContentsId === undefined || details.webContentsId === win.webContents?.id);
          if (matchingWindow) {
            const cfMitigated = headerValue(details.responseHeaders, 'cf-mitigated');
            const contentType = headerValue(details.responseHeaders, 'content-type')?.split(';')[0]?.trim()?.toLowerCase() ?? null;
            role.lastMainResponse = { statusCode: details.statusCode, contentType, cfMitigated, url: details.url ?? '' };
            if (role.warmup && role.warmup.win === win && !role.warmup.settled) {
              const challenged = cfMitigated === 'challenge'
                || ([403, 503].includes(details.statusCode) && contentType !== 'application/json');
              if (challenged) {
                role.verification = { document: role.document, remaining: 4, busy: false };
                this.api.paused.set(role.site, 'challenge');
                if (win && !win.isDestroyed()) { win.show(); win.focus(); }
                this.finishWarmup(role, { kind: 'challenge' });
              } else if ([421, 429].includes(details.statusCode)) {
                this.finishWarmup(role, { kind: 'rate_limited' });
              }
            }
          }
        }
      } catch { /* 只读观察响应头，不阻断浏览器网络。 */ }
      callback({});
    });
  }
  isFrameReady(site) {
    if (site !== 'konachan' || !this.isolatedApi) return true;
    const role = this.roles.get(site);
    if (!role || role.warmup || (role.verification && this.api.paused.has(site)) || !role.window || role.window.isDestroyed()) return false;
    let origin;
    try { origin = new URL(role.window.webContents.getURL()).origin; } catch {}
    return origin === ORIGINS[site] && !role.window.webContents.isLoadingMainFrame();
  }
  async ensureFrameReady(site, { signal } = {}) {
    if (site !== 'konachan' || !this.isolatedApi) return { kind: 'ready' };
    const role = this.role(site);
    if (this.stopped || role.clearing || role.blocked || this.lifecycle?.blocked(site)) return { kind: 'busy' };
    if (this.isFrameReady(site)) return { kind: 'ready' };
    if (role.verification) return { kind: 'challenge' };
    if (!role.warmup) {
      role.paused = false;
      const win = this.browser(role);
      let resolve;
      const promise = new Promise(done => { resolve = done; });
      const timer = setTimeout(() => {
        if (win && !win.isDestroyed() && !win.webContents.isDestroyed()) {
          try { win.webContents.stop(); } catch {}
        }
        this.finishWarmup(role, { kind: 'timeout' });
      }, 15_000);
      timer.unref?.();
      role.lastMainResponse = null;
      role.warmup = { promise, resolve, settled: false, win, timer };
      void win.loadURL(API_AUTHORIZATION_URL).catch(error => {
        if (error?.errno !== -3 && error?.code !== 'ERR_ABORTED' && role.warmup?.win === win) {
          this.finishWarmup(role, { kind: 'network' });
        }
      });
      // 同步测试替身可能在 loadURL 中直接置好 URL 且不触发事件，若尚未加载则保持异步等待。
    }
    const warmup = role.warmup;
    if (!warmup) return { kind: 'ready' };
    if (!signal) return warmup.promise;
    if (signal.aborted) return { kind: signal.reason === 'timeout' ? 'timeout' : 'cancelled' };
    let onAbort;
    try {
      return await Promise.race([
        warmup.promise,
        new Promise(resolve => {
          onAbort = () => resolve({ kind: signal.reason === 'timeout' ? 'timeout' : 'cancelled' });
          signal.addEventListener('abort', onAbort, { once: true });
        }),
      ]);
    } finally {
      if (onAbort) signal.removeEventListener('abort', onAbort);
    }
  }
  documentLoaded(role, win) {
    const warmup = role.warmup;
    if (warmup && warmup.win === win && !warmup.settled) {
      if (this.stopped || role.window !== win || role.clearing || role.blocked || win.webContents.isLoadingMainFrame()) return;
      const currentUrl = win.webContents.getURL();
      const response = role.lastMainResponse;
      if (currentUrl === API_AUTHORIZATION_URL
        && (!response || response.statusCode === 200 && response.contentType === 'application/json' && response.cfMitigated !== 'challenge')) {
        void this.flushSite(role.site);
        this.finishWarmup(role, { kind: 'ready' });
        return;
      }
      if (response && [421, 429].includes(response.statusCode)) {
        this.finishWarmup(role, { kind: 'rate_limited' });
        return;
      }
      if (!currentUrl || currentUrl === 'about:blank') {
        this.finishWarmup(role, { kind: 'redirect' });
        return;
      }
      if (response && response.cfMitigated !== 'challenge'
        && ((response.statusCode >= 500 && response.statusCode !== 503) || response.statusCode === 404)) {
        this.finishWarmup(role, { kind: 'http' });
        return;
      }
      role.verification = { document: role.document, remaining: 4, busy: false };
      this.api.paused.set(role.site, 'challenge');
      if (!win.isDestroyed()) { win.show(); win.focus(); }
      this.finishWarmup(role, { kind: 'challenge' });
      return;
    }
    void this.verificationFinished(role, win);
  }
  browser(role, { verified = false } = {}) {
    // 已有窗口同样复核目录和Session；若安全门控重试后从内存升级到持久Session，先销毁旧窗再重建避免 session 错配。
    const expectedSession = !verified ? this.profiles?.get(role.site) : this.profiles?.current?.(role.site);
    if (role.window) {
      if (expectedSession && !role.window.isDestroyed() && role.window.webContents.session !== expectedSession) {
        this.destroy(role, { preserveLogin: true });
      } else {
        return role.window;
      }
    }
    const mode = this.profiles?.mode(role.site);
    const win = createBrowser({ BrowserWindow: this.BrowserWindow, session: this.session, site: role.site,
      sessionForSite: this.profiles ? site => this.profiles.get(site) : undefined,
      partition: memoryPartition(role.site), paused: () => role.paused || this.profiles?.mode(role.site) !== mode,
      apiAuthorization: (this.apiAuthorization || this.isolatedApi) && role.site === 'konachan',
      onNavigation: event => { if (event.isMainFrame && !event.isSameDocument) {
        role.document++; if (this.isolatedApi) this.api.cancelSite(role.site, { keepWarming: !!role.warmup, preserveLogin: true });
      } },
      onGone: () => { this.destroy(role, { preserveLogin: true }); },
      onClosed: () => {
        if (role.window === win) { role.window = null; role.verification = null; this.finishWarmup(role, { kind: 'cancelled' }); }
        this.api.cancelSite(role.site, { preserveLogin: true });
      } });
    role.window = win;
    this.hookHeaders(role, win.webContents.session);
    win.webContents.on('did-finish-load', () => { this.documentLoaded(role, win); });
    win.webContents.on('did-stop-loading', () => { this.documentLoaded(role, win); });
    win.webContents.on('did-fail-load', (_event, errorCode, _desc, _url, isMainFrame = true) => {
      if (isMainFrame && errorCode !== -3 && role.warmup?.win === win) this.finishWarmup(role, { kind: 'network' });
    });
    return win;
  }
  async verificationFinished(role, win) {
    const check = role.verification;
    if (!check || check.busy || check.remaining <= 0 || check.document === role.document
      || this.stopped || role.window !== win || role.clearing || role.blocked
      || win.webContents.isLoadingMainFrame() || win.webContents.getURL() !== API_AUTHORIZATION_URL) return;
    check.document = role.document; check.busy = true; check.remaining--;
    const document = role.document;
    try {
      // 只在用户完成一次页面加载后核验固定只读API，不读DOM、不轮询保活。
      // 核验期间保持业务暂停态（bypassPause 仅放行本次固定探针），确认有效 JSON 后才恢复业务请求。
      const found = await this.api.read({ rid: this.verificationRequest--, site: role.site,
        url: API_AUTHORIZATION_URL }, undefined, { bypassPause: true });
      if (this.stopped || role.verification !== check || role.window !== win || role.document !== document) return;
      if (found.kind !== 'ready') {
        if (found.kind === 'challenge' && !win.isDestroyed()) { win.show(); win.focus(); }
        return;
      }
      let rows;
      try { rows = JSON.parse(found.body); } catch {
        return;
      }
      if (!Array.isArray(rows) || rows.length > 1 || rows.some(row => !row || !Number.isSafeInteger(row.id) || row.id <= 0)) {
        return;
      }
      role.verification = null; this.api.resume(role.site); if (!win.isDestroyed()) win.hide(); void this.flushSite(role.site); this.onApiReady(role.site);
    } catch { /* 核验失败保留窗口和手动恢复，不自动重发。 */ } finally {
      check.busy = false;
      if (role.verification === check && role.document !== document) void this.verificationFinished(role, win);
    }
  }
  destroy(role, { preserveLogin = false } = {}) {
    role.verification = null;
    this.finishWarmup(role, { kind: 'cancelled' });
    clearTimeout(role.authorizationTimer);role.authorizationTimer=null;
    this.api.cancelSite(role.site, { preserveLogin });
    const win = role.window;
    role.window = null; role.paused = true; role.lastMainResponse = null;
    if (win && !win.isDestroyed()) {
      try { if (!win.webContents.isDestroyed()) win.webContents.stop(); } catch {}
      win.destroy();
    }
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
      if (action) {
        const nextMode = role.site === 'konachan' && this.profiles?.persistent ? 'persistent' : action.mode;
        this.profiles?.select(role.site, nextMode);
      }
      this.profiles?.get(role.site);
      await this.lifecycle?.cleaned(role.site);
      role.blocked = false;
      if (this.api.paused.get(role.site) === 'login') this.api.resume(role.site);
      return failure(controller.signal.aborted || this.stopped ? 'cancelled' : 'ready');
    })();
    const cleanup = run.catch(() => failure('protocol')).finally(() => {
      role.clearing = false; this.requests.delete(request.rid);
    });
    role.tail = cleanup;
    let timer;
    try { return await Promise.race([cleanup, new Promise(resolve => { timer = setTimeout(() => resolve(failure('timeout')), Math.min(this.timeout, 20_000)); timer.unref?.(); })]); }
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
      this.finishWarmup(role, { kind: 'cancelled' });
      this.api.resume(args.site);this.diagnostic?.('resume',args.site,win.webContents.session,{frameReady:true});win.hide();void this.flushSite(args.site);return null;
    }
    this.finishWarmup(role, { kind: 'cancelled' });
    role.verification = { document: -1, remaining: 4, busy: false };
    this.api.cancelSite(args.site, { preserveLogin: true });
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
    // 只中止本站队列并回收窗口；关闭窗口与退出账号分开，不清隔离分区，也不把会话重置误报为凭据拒绝。
    for (const active of this.requests.values()) if (active.site === role.site) active.controller.abort('cancelled');
    this.destroy(role, { preserveLogin: true });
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
