// 只有本地主窗口可发起选择；路径来自原生对话框，经私有管道交给Rust复核。
const SAVES = new Set(['save_post_preview', 'save_post_sample', 'save_post_jpeg', 'save_post_original']);
class DownloadActions {
  busy = false;
  constructor({ worker, dialog, window, current }) {
    this.worker = worker; this.dialog = dialog; this.window = window; this.current = current;
  }
  async choose(force, current = this.current) {
    if (this.busy) throw { code: 'download_busy', message: '已有目录选择尚未结束' };
    this.busy = true;
    try {
      if (!this.current() || !current()) throw { code: 'cancelled', message: '下载窗口已关闭' };
      const { result: selection } = await this.worker.request('prepare_download_directory', { force });
      if (!selection || typeof selection.path !== 'string' || !selection.path.startsWith('/')
        || selection.path.includes('\0') || selection.path.length > 4096
        || selection.revision !== null && (!Number.isSafeInteger(selection.revision) || selection.revision < 1))
        throw { code: 'download_directory_failed', message: '下载目录状态无效' };
      if (!this.current() || !current()) throw { code: 'cancelled', message: '下载窗口已关闭' };
      if (selection.revision === null) return selection.path;
      const selected = await this.dialog.showOpenDialog(this.window, { properties: ['openDirectory'], defaultPath: selection.path });
      if (!this.current() || !current()) throw { code: 'cancelled', message: '下载窗口已关闭' };
      if (selected.canceled) return null;
      if (!Array.isArray(selected.filePaths) || selected.filePaths.length !== 1
        || typeof selected.filePaths[0] !== 'string' || !selected.filePaths[0].startsWith('/')
        || selected.filePaths[0].includes('\0') || selected.filePaths[0].length > 4096)
        throw { code: 'download_directory_failed', message: '未取得有效下载目录' };
      return (await this.worker.request('complete_download_directory', { revision: selection.revision, path: selected.filePaths[0] })).result;
    } finally { this.busy = false; }
  }
  async request(command, args, current = this.current) {
    if (command === 'choose_download_directory') {
      if (args != null && (typeof args !== 'object' || Object.keys(args).length !== 0))
        throw { code: 'invalid_input', message: '目录选择不接受路径参数' };
      return this.choose(true, current);
    }
    if (SAVES.has(command)) {
      // 参数错误不能先弹窗或扩大目录许可。
      if (!args || Object.keys(args).sort().join() !== 'token' || typeof args.token !== 'string'
        || !/^[a-zA-Z0-9~-]{1,160}$/.test(args.token)) throw { code: 'invalid_input', message: '图片许可无效' };
      if (await this.choose(false, current) === null) throw { code: 'download_directory_cancelled', message: '已取消目录选择，未开始下载' };
      if (!this.current() || !current()) throw { code: 'cancelled', message: '下载窗口已关闭' };
    }
    return (await this.worker.request(command, args)).result;
  }
}
module.exports = { DownloadActions };
