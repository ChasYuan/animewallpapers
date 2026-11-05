const { spawn } = require('node:child_process');

function manifest(args) {
  if (!args || Object.keys(args).join() !== 'expected' || !args.expected
    || typeof args.expected !== 'object' || Array.isArray(args.expected)) throw failure();
  const value = args.expected;
  // 完整字段与摘要仍由Rust按原Manifest核验；此处先限制进程环境与目录键。
  if (!/^recovered-\d{1,16}-\d{1,20}$/.test(value.id) || 'path' in value
    || Buffer.byteLength(JSON.stringify(value)) > 16 * 1024) throw failure();
  return JSON.parse(JSON.stringify(value));
}
function failure(code = 'recovery_profile_launch') {
  return { code, message: code === 'recovery_profile_busy'
    ? '恢复副本窗口或打开操作仍在运行，请返回已有窗口或稍后再试。'
    : '恢复副本窗口未确认打开，文件保留；请刷新列表并核验后重试。' };
}
class RecoveryWindows {
  children = new Map();
  constructor({ executable, entry, current, runtimeArgs = [], spawnProcess = spawn, timeout = 35_000 }) {
    if (!Array.isArray(runtimeArgs) || !(runtimeArgs.length === 0
      || runtimeArgs.length === 1 && runtimeArgs[0] === '--disable-setuid-sandbox')) throw failure();
    Object.assign(this, { executable, entry, current, runtimeArgs: [...runtimeArgs], spawnProcess, timeout });
  }
  async launch(args, valid = this.current) {
    if (!this.current() || !valid()) throw failure();
    const expected = manifest(args);
    if (this.children.has(expected.id) || this.children.size >= 4) throw failure('recovery_profile_busy');
    const child = this.spawnProcess(this.executable, [...this.runtimeArgs, this.entry], {
      stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
      // 自有进程组：原应用退出后不向已打开的恢复窗口传播终端退出信号。
      detached: true,
      env: { ...process.env, ELECTRON_RUN_AS_NODE: undefined,
        ANIMEWALLPAPER_ELECTRON_RECOVERY: JSON.stringify(expected) },
    });
    this.children.set(expected.id, child);
    child.once('exit', () => { if (this.children.get(expected.id) === child) this.children.delete(expected.id); });
    return new Promise((resolve, reject) => {
      let settled = false;
      const finish = (error) => {
        if (settled) return;
        settled = true; clearTimeout(timer);
        child.removeListener('message', ready);
        if (error) { child.kill(); reject(error); }
        else { if (child.connected) child.disconnect(); child.unref(); resolve(null); }
      };
      const ready = value => {
        if (value?.v !== 1 || value?.event !== 'recovery_ready' || value?.id !== expected.id
          || Object.keys(value).sort().join() !== 'event,id,v' || !this.current() || !valid()) return finish(failure());
        finish();
      };
      const timer = setTimeout(() => finish(failure()), this.timeout);
      child.on('message', ready);
      child.once('error', () => { this.children.delete(expected.id); finish(failure()); });
      child.once('exit', () => finish(failure()));
    });
  }
}
module.exports = { RecoveryWindows, manifest };
