// 仅固定单条公开API的原生正文实验，不接任意URL／保存路径／账号参数。
const fs = require('node:fs');
const {join} = require('node:path');
const {execFileSync} = require('node:child_process');
const {API_AUTHORIZATION_URL} = require('../backend/src/site_access/browser_role.cjs');
const {validApiRequest, MAX_BYTES} = require('../desktop/session-api.cjs');
const DISK_LIMIT = 8 * 1024 * 1024;
const failure = kind => ({kind, body:''});
function limitedFiles() {
  try {
    const match = fs.readFileSync('/proc/self/limits','utf8').match(/^Max file size\s+(\d+)\s+(?:\d+|unlimited)\s+bytes\s*$/m);
    return !!match && Number(match[1]) > 0 && Number(match[1]) <= DISK_LIMIT;
  } catch { return false; }
}
function fileLimit() {
  // prlimit只针对本次诊断主进程；不修改硬上限、宿主shell或其他Electron应用。
  const run = (code,...args) => execFileSync('python3',['-c',code,String(process.pid),...args],
    {encoding:'utf8',timeout:2000,maxBuffer:1024,stdio:['ignore','pipe','pipe']});
  // 保留Python整数原文，避免无限值或64位上限经JS Number丢失精度。
  const original = run('import json,resource,sys; p=int(sys.argv[1]); old=resource.prlimit(p,resource.RLIMIT_FSIZE); cap=min([8388608]+[n for n in old if n!=resource.RLIM_INFINITY]); resource.prlimit(p,resource.RLIMIT_FSIZE,(cap,old[1])); print(json.dumps(old))');
  const restore = () => run('import json,resource,sys; resource.prlimit(int(sys.argv[1]),resource.RLIMIT_FSIZE,tuple(json.loads(sys.argv[2])))',original);
  if (!limitedFiles()) { restore(); throw new Error('file_limit_unavailable'); }
  return restore;
}
function responseKind(details) {
  const header = name => {
    const entries = Object.entries(details.responseHeaders ?? {}).filter(([key]) => key.toLowerCase() === name);
    return entries.length === 1 && Array.isArray(entries[0][1]) && entries[0][1].length === 1 ? entries[0][1][0] : null;
  };
  const status = details.statusCode;
  if (header('cf-mitigated') === 'challenge') return 'challenge';
  if (status === 401) return 'login';
  if (status === 403) return 'restricted';
  if ([421,429].includes(status)) return 'rate_limited';
  if (status >= 300 && status < 400) return 'redirect';
  if (status !== 200) return 'http';
  if (header('content-type')?.split(';')[0].trim().toLowerCase() !== 'application/json') return 'unexpected_response';
  const length = header('content-length');
  if (length !== null && (!/^[0-9]+$/.test(length) || Number(length) > MAX_BYTES)) return 'limit';
  return 'ready';
}
class KonachanApiBody {
  constructor(win, directory) {
    this.win = win; this.session = win.webContents.session; this.directory = directory;
    this.attempted = false; this.stopped = false; this.bytes = 0;
    this.session.webRequest.onHeadersReceived({urls:[API_AUTHORIZATION_URL]}, (details, callback) => {
      // 授权窗口首次导航仍由官网正常处理；输入probe后才接管固定API响应。
      if (!this.attempted && !this.stopped) { callback({}); return; }
      const pending = this.pending;
      if (!pending || pending.settled || details.url !== API_AUTHORIZATION_URL) { callback({cancel:true}); return; }
      const kind = responseKind(details);
      if (kind !== 'ready') { callback({cancel:true}); pending.finish(failure(kind)); return; }
      if (pending.headerReady) { callback({cancel:true}); return; }
      pending.headerReady = true;
      callback({});
    });
  }
  resume(site) { return site === 'konachan' && !this.stopped && !this.attempted; }
  cancel(request) { if (this.pending?.rid === request?.rid && request?.site === 'konachan') this.close(); }
  cancelSite(site) { if (site === 'konachan') this.close(); }
  close() {
    this.stopped = true;
    const pending = this.pending;
    if (pending && !pending.settled) { pending.finish(failure('cancelled')); pending.item?.cancel(); }
  }
  async read(request) {
    if (!validApiRequest(request) || request.site !== 'konachan' || request.url !== API_AUTHORIZATION_URL
      || this.stopped || this.attempted) return failure('protocol');
    this.attempted = true;
    if (this.win.isDestroyed() || this.win.webContents.session !== this.session
      || this.win.webContents.getURL() !== API_AUTHORIZATION_URL || this.win.webContents.isLoadingMainFrame())
      return failure('cancelled');
    const directory = fs.mkdtempSync(join(this.directory,'api-body-'));
    const path = join(directory,'response.json');
    let timer, restoreLimit;
    try {
      // 官网验证及字体初始化完成后才限制本次正文写入，结束立即恢复原软上限。
      restoreLimit = fileLimit();
      return await new Promise(resolve => {
        const pending = this.pending = {rid:request.rid,path,settled:false,headerReady:false};
        pending.finish = result => {
          if (pending.settled) return;
          pending.settled = true; resolve(result);
        };
        timer = setTimeout(() => { pending.finish(failure('timeout')); pending.item?.cancel(); },20_000);
        this.win.webContents.downloadURL(API_AUTHORIZATION_URL);
      });
    } catch { return failure('network'); }
    finally {
      clearTimeout(timer);
      // 已接受的下载实际终结前仍保留OS限制，取消不能提前解除磁盘上限。
      await this.pending?.downloadFinished;
      // 迟到DownloadItem仍由settled门控拒绝；本次临时文件不向业务目录提交。
      try { fs.rmSync(directory,{recursive:true,force:true}); }
      finally { restoreLimit?.(); }
    }
  }
  accept(item, contents) {
    const pending = this.pending;
    if (!pending || pending.settled || pending.item || !pending.headerReady || this.stopped
      || contents !== this.win.webContents || item.getURL() !== API_AUTHORIZATION_URL
      || item.getURLChain().length !== 1 || item.getMimeType() !== 'application/json') return false;
    const total = item.getTotalBytes();
    if (!Number.isSafeInteger(total) || total < 0 || total > MAX_BYTES) { pending.finish(failure('limit')); return false; }
    pending.item = item;
    pending.downloadFinished = new Promise(resolve => { pending.downloadComplete = resolve; });
    item.setSavePath(pending.path);
    item.on('updated', () => {
      if (item.getReceivedBytes() > MAX_BYTES) { pending.finish(failure('limit')); item.cancel(); }
    });
    item.once('done', (_event,state) => {
      pending.downloadComplete();
      if (pending.settled) return;
      if (state !== 'completed') { pending.finish(failure('network')); return; }
      let fd;
      try {
        fd = fs.openSync(pending.path,fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW);
        const stat = fs.fstatSync(fd);
        if (!stat.isFile() || stat.nlink !== 1 || stat.size > MAX_BYTES || stat.size < 1) {
          pending.finish(failure('limit')); return;
        }
        const bytes = Buffer.alloc(stat.size);
        let offset = 0;
        while (offset < bytes.length) {
          const count = fs.readSync(fd,bytes,offset,bytes.length-offset,offset);
          if (!count) throw new Error('short_read');
          offset += count;
        }
        const after = fs.fstatSync(fd);
        if (after.size !== stat.size || after.mtimeMs !== stat.mtimeMs) throw new Error('changed');
        const body = new TextDecoder('utf-8',{fatal:true}).decode(bytes);
        const parsed = JSON.parse(body);
        if (!Array.isArray(parsed)) throw new Error('contract');
        this.bytes = bytes.length;
        pending.finish({kind:'ready',body});
      } catch { pending.finish(failure('contract')); }
      finally { if (fd !== undefined) fs.closeSync(fd); }
    });
    return true;
  }
}
module.exports = {KonachanApiBody, limitedFiles, fileLimit, responseKind, DISK_LIMIT};
