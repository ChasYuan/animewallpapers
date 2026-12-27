const { spawn } = require('node:child_process');
const { EventEmitter } = require('node:events');
const {mkdtempSync,copyFileSync,chmodSync,statSync,rmSync}=require('node:fs');
const {join}=require('node:path');
const {tmpdir}=require('node:os');
const { validClearRequest: validRequest, KINDS } = require('./webpages.cjs');
const { validApiRequest, validApiVoteRequest, KINDS: API_KINDS, MAX_BYTES } = require('./session-api.cjs');
const { validJpegRequest, CHUNK: JPEG_CHUNK } = require('./frame-jpeg.cjs');
const { workerFilename, isWindows } = require('./platform.cjs');
const budgets = require('./protocol.json');

const MAX_HEADER = 1024 * 1024;
const MAX_BODY = 64 * 1024;
const COMMANDS = new Set([
  'has_saved_account_login', 'restore_account_login',
  'get_account_vote_availability', 'review_account_vote', 'confirm_account_vote', 'cancel_account_vote_review',
  'open_post_link',
  'get_account_read_status', 'connect_account_read', 'disconnect_account_read', 'cancel_account_read', 'get_login_persistence_notice',
  'probe_account_post',
  'get_account_sync_history', 'inspect_account_sync',
  'get_recovery_selection', 'review_recovery_selection', 'confirm_recovery_selection', 'cancel_recovery_selection',
  'open_database_snapshot_directory', 'get_database_snapshots', 'create_database_snapshot', 'verify_database_snapshot', 'rehearse_database_snapshot', 'create_snapshot_preview_backup', 'verify_snapshot_preview_backup', 'rehearse_snapshot_preview_backup', 'get_recovery_profiles', 'create_recovery_profile', 'create_database_recovery_profile', 'verify_recovery_profile',
  'suggest_tags', 'cancel_tag_suggestions', 'get_uploader_profile',
  'get_preview_cache_status', 'get_capabilities', 'get_settings', 'get_running_build', 'list_posts',
  'cancel_list_request', 'cancel_requests', 'acquire_preview', 'release_preview',
  'acquire_viewer_sample', 'acquire_viewer_image',
  'set_preview_priority', 'get_preview_failure', 'save_rating', 'save_display',
  'save_cache_limit', 'clear_preview_cache', 'save_search', 'get_saved_searches',
  'change_saved_search', 'checkpoint_navigation', 'restore_navigation', 'is_local_favorite',
  'add_local_favorite', 'remove_local_favorite', 'remove_local_favorites', 'get_local_favorites',
  'begin_favorite_previews', 'load_favorite_preview', 'cancel_favorite_previews', 'reopen_saved_post',
  'release_saved_post', 'cancel_saved_post', 'record_view', 'get_view_history',
  'clear_view_history', 'get_search_history', 'clear_search_history',
  'get_favorite_export_directory', 'use_default_favorite_export_directory', 'export_local_favorites',
  'save_post_preview', 'save_post_sample', 'save_post_jpeg', 'save_post_original', 'get_download_tasks',
  'get_download_activity', 'get_download_recovery', 'verify_download', 'cancel_download', 'retry_download',
  'get_download_directory', 'get_download_directory_preferences', 'use_default_download_directory',
  'open_download_file', 'open_download_directory',
  'remember_download_directory', 'review_download_history', 'clear_download_history', 'cancel_download_history_review',
]);
const INTERNAL = new Set([...COMMANDS, 'open_preview', 'read_preview', 'close_preview', 'prepare_download_directory', 'complete_download_directory',
  'prepare_favorite_export_directory', 'complete_favorite_export_directory', 'begin_favorite_import', 'append_favorite_import',
  'review_favorite_import', 'commit_favorite_import', 'cancel_favorite_import']);

class Frames extends EventEmitter {
  chunks = [];
  buffered = 0;
  pending = null;
  get buffer() {
    if (this.chunks.length === 0) return Buffer.alloc(0);
    return this.chunks.length === 1 ? this.chunks[0] : Buffer.concat(this.chunks, this.buffered);
  }
  take(length, wipe = false) {
    if (this.chunks.length === 1 && this.chunks[0].length === length) {
      const only = this.chunks.pop();
      this.buffered = 0;
      return only;
    }
    const merged = this.chunks.length === 1 ? this.chunks[0] : Buffer.concat(this.chunks, this.buffered);
    if (wipe && this.chunks.length > 1) { for (const part of this.chunks) part.fill(0); }
    const slice = merged.subarray(0, length);
    if (length === merged.length) {
      this.chunks = [];
      this.buffered = 0;
    } else {
      const rest = merged.subarray(length);
      this.chunks = [rest];
      this.buffered = rest.length;
    }
    return slice;
  }
  push(chunk) {
    if (!chunk.length) return;
    this.chunks.push(chunk);
    this.buffered += chunk.length;
    for (;;) {
      if (!this.pending) {
        if (this.buffered < 4) return;
        if (this.chunks[0].length < 4) {
          const merged = Buffer.concat(this.chunks, this.buffered);
          this.chunks = [merged];
        }
        const size = this.chunks[0].readUInt32BE();
        if (!size || size > MAX_HEADER) throw new Error('invalid_header_size');
        if (this.buffered < size + 4) return;
        const headerBytes = this.take(size + 4);
        const header = JSON.parse(headerBytes.subarray(4).toString('utf8'));
        const api = ['api_read', 'api_cancel','api_login','api_vote'].includes(header.event);
        const jpeg=['jpeg_read','jpeg_cancel'].includes(header.event);
        const jpegScope=header.event==='jpeg_read'?validJpegRequest(header.request)
          :!!header.request&&Object.keys(header.request).sort().join()==='rid,site,url'&&validJpegRequest({...header.request,bytes:1});
        const event = header.id === 0 && ['webpage_read', 'webpage_cancel', 'api_read', 'api_cancel','api_login','api_vote','jpeg_read','jpeg_cancel'].includes(header.event)
          && Object.keys(header).sort().join() === 'bodyBytes,event,id,request,v'
          && (jpeg?jpegScope:api ? (header.event==='api_vote'?validApiVoteRequest(header.request):header.event==='api_cancel'?(validApiRequest(header.request)||validApiVoteRequest(header.request)):validApiRequest(header.request)) : validRequest(header.request)) && (header.event==='api_login'
            ? header.request?.site==='konachan'&&header.request?.url==='https://konachan.com/user/check.json'&&header.bodyBytes>0&&header.bodyBytes<=8192
            :header.bodyBytes===0);
        if (header.v !== 1 || !Number.isSafeInteger(header.id) || (header.id <= 0 && !event) || (header.id > 0 && 'event' in header)
          || !Number.isSafeInteger(header.bodyBytes) || header.bodyBytes < 0 || header.bodyBytes > MAX_BODY
          || (header.error && header.bodyBytes)) throw new Error('invalid_frame');
        this.pending = header;
      }
      const header = this.pending;
      if (this.buffered < header.bodyBytes) return;
      this.pending = null;
      let body;
      if (header.bodyBytes === 0) {
        body = Buffer.alloc(0);
      } else {
        const isLogin = header.event === 'api_login';
        const raw = this.take(header.bodyBytes, isLogin);
        if (isLogin) {
          body = Buffer.from(raw);
          raw.fill(0);
        } else {
          body = raw.buffer.byteLength === raw.byteLength ? raw : Buffer.from(raw);
        }
      }
      this.emit('frame', header, body);
    }
  }
}
class Worker extends EventEmitter {
  next = 0;
  pending = new Map();
  ordinaryPending = 0;
  controlPending = 0;
  releaseInflight = 0;
  previewReleases = new Map();
  previewCloses = new Map();
  closed = false;
  stopping = null;
  spawnFailed = false;
  webRequests = new Set();
  jpegRequests = new Map();
  cleanupFrozen() {
    if (!this.frozenDirectory) return;
    const directory = this.frozenDirectory;
    this.frozenDirectory = null;
    try { rmSync(directory, { recursive: true, force: true }); } catch { /* 清理失败不阻断退出。 */ }
  }
  constructor(binary, data, { webpages = null, recoveryProfile = null, sessionApi = false, freeze = false } = {}) {
    super();
    this.webpages = webpages;
    if (freeze) {
      const stat = statSync(binary); if (!stat.isFile() || stat.size < 1 || stat.size > 512 * 1024 * 1024) throw new Error('invalid_worker');
      this.frozenDirectory = mkdtempSync(join(tmpdir(), 'animewallpaper-worker-'));
      try {
        const fixed = join(this.frozenDirectory, workerFilename());
        copyFileSync(binary, fixed);
        if (!isWindows()) chmodSync(fixed, 0o700);
        binary = fixed;
      } catch (error) { rmSync(this.frozenDirectory, { recursive: true, force: true }); throw error; }
    }
    this.child = spawn(binary, [], { stdio: ['pipe', 'pipe', 'pipe'], env: {
      ...process.env, ANIMEWALLPAPER_DESKTOP_DATA: data, ANIMEWALLPAPER_DESKTOP_WEBPAGES: webpages ? '1' : '0',
      ANIMEWALLPAPER_DESKTOP_SESSION_API: webpages && sessionApi ? '1' : undefined,
      ANIMEWALLPAPER_PARENT_PID: isWindows() ? String(process.pid) : undefined,
      // 不继承启动器环境中的副本选择；只有主进程核定的清单可传给worker。
      ANIMEWALLPAPER_DESKTOP_RECOVERY: recoveryProfile === null ? undefined : JSON.stringify(recoveryProfile),
    } });
    const frames = new Frames();
    frames.on('frame', (header, body) => {
      // 关闭后不再发布业务结果；宽限期内的迟到回执不应触发协议失败或强杀。
      if (this.closed) { if (header.event === 'api_login') body.fill(0); return; }
      if (header.id === 0) {
        if (!this.webpages) { if (header.event === 'api_login') body.fill(0); return this.fail(new Error('unexpected_webpage_request')); }
        if(header.event==='jpeg_cancel') {const active=this.jpegRequests.get(header.request.rid);if(active)active.cancelled=true;this.webpages.api.cancel(header.request);}
        else if(header.event==='jpeg_read')void this.readJpeg(header.request);
        else if (['webpage_cancel','api_cancel'].includes(header.event)) { this.webRequests.delete(header.request.rid); this.webpages.cancel(header.request); }
        else void this.readWebpage(header.request, ['api_read','api_login','api_vote'].includes(header.event),header.event==='api_login'?body:null);
        return;
      }
      const task = this.pending.get(header.id);
      if (!task) return this.fail(new Error('unexpected_reply'));
      this.pending.delete(header.id);
      if (task.control) this.controlPending--;
      else this.ordinaryPending--;
      if (task.release) this.releaseInflight--;
      clearTimeout(task.timer);
      if (header.error) task.reject(header.error);
      else task.resolve({ result: header.result, body });
      this.drainPreviewReleases();
    });
    // 仅当存在登录帧时由 Frames 内部清零凭据缓冲，避免对每块 64KiB 图片流执行冗余拷贝与全量清零。
    this.child.stdout.on('data', chunk => { try { frames.push(chunk); } catch (error) { this.fail(error); } });
    // Rust 只输出固定分类；不把进程环境或业务正文写入桌面日志。
    this.child.stderr.resume();
    this.child.stdin.on('error', () => { if (!this.closed) this.fail(new Error('worker_pipe_closed')); });
    this.child.on('error', () => { this.spawnFailed = true; this.cleanupFrozen(); this.fail(new Error('worker_start_failed')); });
    this.child.on('close', () => { this.fail(new Error('worker_exited'));
      this.cleanupFrozen(); this.emit('exit'); });
  }
  closeRequests(error) {
    const wasClosed = this.closed;
    this.closed = true;
    if (!wasClosed) this.webpages?.close();
    for (const task of this.pending.values()) { clearTimeout(task.timer); task.reject(error); }
    this.pending.clear();
    this.ordinaryPending = 0;
    this.controlPending = 0;
    this.releaseInflight = 0;
    for (const task of this.previewReleases.values()) task.reject(error);
    this.previewReleases.clear();
    for (const task of this.previewCloses.values()) task.reject(error);
    this.previewCloses.clear();
    this.webRequests.clear();
    this.jpegRequests.clear();
  }
  fail(error) {
    this.closeRequests(error);
    // 正在优雅停机宽限期内不抢先 SIGKILL，交给 stop() 计时器收尾。
    if (!this.stopping && !this.spawnFailed && this.child.exitCode === null && this.child.signalCode === null) this.child.kill('SIGKILL');
  }
  request(command, args) {
    if (this.closed || !INTERNAL.has(command)) return Promise.reject(new Error('unsupported_command'));
    if (command === 'close_preview') {
      const stream = args?.stream;
      if (!Number.isSafeInteger(stream) || stream < 1)
        return Promise.reject(new Error('invalid_preview_stream'));
      const existing = this.previewCloses.get(stream);
      if (existing) return existing.promise;
      if (this.previewCloses.size >= 16)
        return Promise.reject({ code: 'busy', message: '预览流关闭队列已满' });
      const task = Promise.withResolvers();
      this.previewCloses.set(stream, task);
      this.drainPreviewReleases();
      return task.promise;
    }
    if (command === 'release_preview') {
      const resource = args?.resource;
      if (typeof resource !== 'string' || !/^[a-zA-Z0-9~-]{1,160}$/.test(resource))
        return Promise.reject(new Error('invalid_preview_resource'));
      const existing = this.previewReleases.get(resource);
      if (existing) return existing.promise;
      // 与 Rust 的租约上限一致（512）。合并重复释放，等待已发送命令归还槽位。
      if (this.previewReleases.size >= 512)
        return Promise.reject({ code: 'busy', message: '预览释放队列已满' });
      const task = Promise.withResolvers();
      this.previewReleases.set(resource, task);
      this.drainPreviewReleases();
      return task.promise;
    }
    return this.sendRequest(command, args);
  }
  drainPreviewReleases() {
    while (!this.closed && this.controlPending < 16 && this.previewCloses.size) {
      const [stream, task] = this.previewCloses.entries().next().value;
      this.previewCloses.delete(stream);
      this.sendRequest('close_preview', { stream }).then(task.resolve, task.reject);
    }
    // 限制在途 release_preview 并发为 4，既不挤占普通业务槽，也始终为 close_preview / cancel_* 预留独立控制槽。
    while (!this.closed && this.releaseInflight < 4 && this.controlPending < 12 && this.previewReleases.size) {
      const [resource, task] = this.previewReleases.entries().next().value;
      this.previewReleases.delete(resource);
      this.sendRequest('release_preview', { resource }).then(task.resolve, task.reject);
    }
  }
  sendRequest(command, args) {
    // 普通请求与控制请求独立计数（分别对应 Rust slots=16 与 control_slots=16），避免释放潮引发优先级反转。
    const control = command.startsWith('cancel_') || command.startsWith('close_')
      || command.startsWith('release_') || command === 'set_preview_priority';
    const release = command === 'release_preview';
    if (control ? this.controlPending >= 16 : this.ordinaryPending >= 12)
      return Promise.reject({ code: 'busy', message: '桌面请求繁忙，请稍后重试' });
    if (process.env.ANIMEWALLPAPER_DESKTOP_TIMINGS === '1'
      && ['get_download_tasks', 'get_download_recovery', 'get_download_activity'].includes(command)) {
      this.downloadReads = (this.downloadReads ?? 0) + 1;
      if (this.downloadReads <= 60) console.info('desktop_download_read', JSON.stringify({command, count:this.downloadReads}));
    }
    const id = ++this.next;
    const wire = JSON.stringify({ v: 1, id, command, ...(args === undefined ? {} : { args }) }) + '\n';
    if (Buffer.byteLength(wire) > 16 * 1024) return Promise.reject(new Error('request_too_large'));
    return new Promise((resolve, reject) => {
      const webpage = budgets.webpageCommands.includes(command) || budgets.liveCommands.includes(command) && args?.mode === 'live';
      const seconds = webpage ? budgets.webpageSeconds + 5 : (command === 'open_preview' ? budgets.streamSeconds : budgets.ordinarySeconds) + 2;
      const timer = setTimeout(() => this.fail(new Error('worker_timeout')), seconds * 1000);
      this.pending.set(id, { resolve, reject, timer, control, release });
      if (control) this.controlPending++;
      else this.ordinaryPending++;
      if (release) this.releaseInflight++;
      this.child.stdin.write(wire, error => { if (error && !this.closed) this.fail(new Error('worker_pipe_closed')); });
    });
  }
  async readWebpage(request, api = false, loginBody = null) {
    if (this.webRequests.size+this.jpegRequests.size >= 4 || this.webRequests.has(request.rid)) {
      if (loginBody) loginBody.fill(0);
      return this.fail(new Error('webpage_request_limit'));
    }
    this.webRequests.add(request.rid);
    try {
      let result;
      const field = api ? 'body' : 'html';
      try {
        let credential;
        if(loginBody){try{credential=JSON.parse(loginBody.toString('utf8'));}finally{loginBody.fill(0);loginBody=null;}}
        result = await (api ? this.webpages.api.read(request,credential) : this.webpages.read(request));
        credential=undefined;
      }
      catch { result = { kind: 'protocol', [field]: '' }; }
      if (this.closed || !this.webRequests.has(request.rid)) return;
      if (!result || !(api ? API_KINDS : KINDS).has(result.kind) || typeof result[field] !== 'string'
        || (!api && result.html.length > 500000) || Buffer.byteLength(result[field]) > MAX_BYTES
        || Object.keys(result).sort().join() !== `${field},kind` || result.kind !== 'ready' && result[field] !== '')
        throw new Error('invalid_webpage_result');
      // 反向读取回复是单向完成消息，不占业务请求槽，也不等待第二次回执。
      const id=++this.next;
      const encode=value=>JSON.stringify({ v: 1, id, command: api ? 'api_result' : 'webpage_result', args: { ...request, ...value } }) + '\n';
      let wire=encode(result);
      if (Buffer.byteLength(wire) > 4 * 1024 * 1024) {
        if (!api) throw new Error('webpage_reply_limit');
        wire=encode({kind:'limit',body:''});
      }
      // 写入完成帧前先释放本地活动登记，避免 Rust 收到回执后先于 JS finally 微任务发来新请求撞上 4 槽硬上限。
      this.webRequests.delete(request.rid);
      await new Promise((resolve, reject) => this.child.stdin.write(wire, error => error ? reject(error) : resolve()));
    } catch { if (!this.closed) this.fail(new Error('webpage_protocol')); }
    finally { this.webRequests.delete(request.rid); }
  }
  async readJpeg(request) {
    if(!validJpegRequest(request)||this.webRequests.size+this.jpegRequests.size>=4||this.jpegRequests.has(request.rid))return this.fail(new Error('jpeg_request_limit'));
    const active={cancelled:false};this.jpegRequests.set(request.rid,active);let offset=0, finalized=false;
    let writeTail=Promise.resolve();
    const write=(kind,done,chunk)=>{
      // 同一请求的所有 jpeg_chunk 严格串行写入，防止取消/超时与在途 chunk 并发发出重复 offset 或乱序 done 帧。
      const task=writeTail.then(async()=>{
        if(this.closed||finalized)return;
        if(!done&&active.cancelled)throw new Error('cancelled');
        if(!Buffer.isBuffer(chunk)||chunk.length>JPEG_CHUNK||chunk.length>request.bytes-offset)throw new Error('jpeg_chunk_limit');
        const currentOffset=offset;
        offset+=chunk.length;
        if(done) {
          finalized=true;
          // 发送终态 done 帧前先释放活动槽，防止 Rust 侧收到 done 立即派发新事件引发竞态。
          if(this.jpegRequests.get(request.rid)===active)this.jpegRequests.delete(request.rid);
        }
        const header=JSON.stringify({v:1,id:++this.next,command:'jpeg_chunk',args:{rid:request.rid,site:request.site,url:request.url,
          offset:currentOffset,kind,done,bodyBytes:chunk.length}})+'\n';
        await new Promise((resolve,reject)=>this.child.stdin.write(Buffer.concat([Buffer.from(header),chunk]),error=>error?reject(error):resolve()));
      });
      writeTail=task.catch(()=>{});
      return task;
    };
    try {
      let result;
      try {result=await this.webpages.api.readJpeg(request,async chunk=>{
        if(active.cancelled||finalized)throw new Error('cancelled');await write('ready',false,chunk);
      });}catch{result={kind:active.cancelled?'cancelled':'protocol'};}
      const kind=active.cancelled?'cancelled':API_KINDS.has(result?.kind)?result.kind:'protocol';
      await write(kind,true,Buffer.alloc(0));
    }catch{ if (!this.closed) this.fail(new Error('jpeg_protocol')); }
    finally{this.jpegRequests.delete(request.rid);}
  }
  stop() {
    if (this.stopping) return this.stopping;
    // 先终结调用方和旧请求计时器，再给Rust EOF清理宽限期。
    this.closeRequests(new Error('worker_stopped'));
    this.stopping = new Promise(resolve => {
      if (this.spawnFailed || this.child.exitCode !== null || this.child.signalCode !== null) {
        this.cleanupFrozen();
        resolve();
        return;
      }
      let settled = false, killGrace;
      const done = () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        clearTimeout(killGrace);
        this.cleanupFrozen();
        resolve();
      };
      const timer = setTimeout(() => {
        try { this.child.kill('SIGKILL'); } catch {}
        killGrace = setTimeout(done, 500);
        killGrace.unref?.();
      }, 5000);
      timer.unref?.();
      this.child.once('close', done);
      if (!this.child.stdin.destroyed) this.child.stdin.end();
    });
    return this.stopping;
  }
}
function trusted(event, window) {
  return !!window && !window.isDestroyed() && event.sender === window.webContents
    && event.senderFrame === window.webContents.mainFrame
    && event.senderFrame?.url === 'app://ui/index.html';
}
async function verifyIdentity(worker, expected) {
  const valid = value => value && typeof value === 'object' && !Array.isArray(value)
    && Object.keys(value).sort().join() === 'bytes,sha256,version'
    && typeof value.version === 'string' && value.version.trim() && value.version.length <= 128
    && typeof value.sha256 === 'string' && /^[a-f0-9]{64}$/.test(value.sha256)
    && Number.isSafeInteger(value.bytes) && value.bytes > 0 && value.bytes <= 512 * 1024 * 1024;
  if (!valid(expected)) throw new Error('desktop_worker_build_mismatch');
  const identity = (await worker.request('get_running_build')).result;
  if (!valid(identity) || identity.sha256 !== expected.sha256 || identity.version !== expected.version || identity.bytes !== expected.bytes)
    throw new Error('desktop_worker_build_mismatch');
  return identity;
}
module.exports = { Worker, Frames, COMMANDS, trusted, verifyIdentity };
