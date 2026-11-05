import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const toolGroups = new Set(['test:performance', 'test:validation', 'test:workflow', 'test:appimage', 'test:desktop', 'test:desktop-delivery']);

// 测试组只维护在 package.json；新增 test:* 自动进入完整回归。
export function planChecks(scripts, scope = 'all') {
  if (!['all', 'frontend', 'tools'].includes(scope)) {
    throw new Error('范围必须为 all、frontend 或 tools');
  }
  const tests = Object.keys(scripts).filter(name => name.startsWith('test:'));
  if (!scripts.check || tests.length === 0 || [...toolGroups].some(name => !scripts[name])) {
    throw new Error('缺少类型检查或工具测试组，拒绝缩减回归');
  }
  const selected = tests.filter(name => scope === 'all'
    || (scope === 'tools' ? toolGroups.has(name) : !toolGroups.has(name)));
  return scope === 'tools' ? selected : ['check', ...selected];
}

export function runChecks(plan, run) {
  for (const name of plan) {
    const result = run(name);
    if (result.error || result.signal || result.status !== 0) {
      return { failed: name, status: result.status > 0 ? result.status : 1 };
    }
  }
  return { failed: null, status: 0 };
}

function main(args) {
  const list = args.includes('--list');
  const scopes = args.filter(arg => arg !== '--list');
  if (scopes.length > 1 || args.filter(arg => arg === '--list').length > 1) {
    throw new Error('用法：npm run check:offline -- [all|frontend|tools] [--list]');
  }
  const root = fileURLToPath(new URL('../', import.meta.url));
  const { scripts } = JSON.parse(readFileSync(resolve(root, 'package.json'), 'utf8'));
  const plan = planChecks(scripts, scopes[0] ?? 'all');
  if (list) {
    console.log(plan.join('\n'));
    return 0;
  }
  // 复用启动本命令的 npm，避免 PATH 中另一个 npm 改变执行环境。
  const npm = process.env.npm_execpath;
  const result = runChecks(plan, name => {
    console.log(`\n[离线检查] ${name}`);
    return spawnSync(npm ? process.execPath : 'npm',
      npm ? [npm, 'run', name] : ['run', name], { cwd: root, stdio: 'inherit' });
  });
  if (result.failed) console.error(`离线检查失败：${result.failed}，后续组未执行。`);
  else console.log(`\n离线检查通过：${plan.length}组（不含 Rust、GUI 与真实源站验收）。`);
  return result.status;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { process.exitCode = main(process.argv.slice(2)); }
  catch (error) { console.error(error.message); process.exitCode = 1; }
}
