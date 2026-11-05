// 复用原收藏审阅／确认界面；大文件分片进入Rust，不扩大普通业务请求边界。
const IMPORTS = new Set(['preview_favorite_import', 'import_local_favorites']);
const MAX_BYTES = 16 * 1024 * 1024;
const validPath = path => typeof path === 'string' && path.startsWith('/') && !path.includes('\0') && path.length <= 4096;
const validReview = value => value && Object.keys(value).sort().join() === 'added,digest,existing,total'
  && typeof value.digest === 'string' && /^[a-f0-9]{64}$/.test(value.digest)
  && ['added', 'existing', 'total'].every(key => Number.isSafeInteger(value[key]) && value[key] >= 0 && value[key] <= 5000)
  && value.added + value.existing === value.total;
class FavoriteActions {
  choosing = false;
  importing = false;
  constructor({ worker, dialog, window, current, fallback }) {
    Object.assign(this, { worker, dialog, window, current, fallback });
  }
  check(current) {
    if (!this.current() || !current()) throw { code: 'cancelled', message: '收藏窗口已关闭' };
  }
  async request(command, args, current = this.current) {
    if (command === 'choose_favorite_export_directory') {
      if (args != null && (typeof args !== 'object' || Object.keys(args).length))
        throw { code: 'invalid_input', message: '目录选择不接受路径参数' };
      if (this.choosing) throw { code: 'export_busy', message: '已有目录选择尚未结束' };
      this.choosing = true;
      try {
        this.check(current);
        const { result: selection } = await this.worker.request('prepare_favorite_export_directory');
        if (!selection || !validPath(selection.path) || !Number.isSafeInteger(selection.revision) || selection.revision < 1)
          throw { code: 'export_directory_changed', message: '导出目录状态无效' };
        this.check(current);
        const selected = await this.dialog.showOpenDialog(this.window, { properties: ['openDirectory'], defaultPath: selection.path });
        this.check(current);
        let path = null;
        if (!selected.canceled) {
          if (!Array.isArray(selected.filePaths) || selected.filePaths.length !== 1 || !validPath(selected.filePaths[0]))
            throw { code: 'export_directory_changed', message: '未取得有效导出目录' };
          path = selected.filePaths[0];
        }
        return (await this.worker.request('complete_favorite_export_directory', { revision: selection.revision, path })).result;
      } finally { this.choosing = false; }
    }
    if (IMPORTS.has(command)) {
      const keys = command === 'preview_favorite_import' ? 'json' : 'expected,json';
      if (!args || Object.keys(args).sort().join() !== keys || typeof args.json !== 'string'
        || Buffer.byteLength(args.json) > MAX_BYTES || command === 'import_local_favorites' && !validReview(args.expected))
        throw { code: 'import_format', message: '收藏文件格式无效或超出16MiB限制' };
      if (this.importing) throw { code: 'import_busy', message: '已有收藏导入尚未结束' };
      this.importing = true;
      let transfer;
      try {
        this.check(current);
        transfer = (await this.worker.request('begin_favorite_import')).result;
        if (!Number.isSafeInteger(transfer) || transfer < 1) throw new Error('invalid_import_transfer');
        for (let offset = 0; offset < args.json.length;) {
          this.check(current);
          // 不在UTF-16代理对中间切开，JSON最坏转义仍小于普通16KiB请求。
          let end = Math.min(offset + 2048, args.json.length);
          if (end < args.json.length && /[\uD800-\uDBFF]/.test(args.json[end - 1])) end--;
          await this.worker.request('append_favorite_import', { transfer, chunk: args.json.slice(offset, end) });
          offset = end;
        }
        this.check(current);
        return (await this.worker.request(command === 'preview_favorite_import' ? 'review_favorite_import' : 'commit_favorite_import',
          { transfer, ...(command === 'import_local_favorites' ? { expected: args.expected } : {}) })).result;
      } finally {
        if (Number.isSafeInteger(transfer)) await this.worker.request('cancel_favorite_import', { transfer }).catch(() => {});
        this.importing = false;
      }
    }
    return this.fallback(command, args, current);
  }
}
module.exports = { FavoriteActions };
