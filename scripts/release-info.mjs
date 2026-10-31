import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/** @param {unknown} value */
function validVersion(value) {
  if (typeof value !== 'string') return false;
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-([^+]+))?(?:\+(.+))?$/.exec(value);
  if (!match || match.slice(1, 4).some(part => part.length > 1 && part.startsWith('0'))) return false;
  return [match[4], match[5]].every((group, index) => group === undefined || group.split('.').every(part =>
    /^[0-9A-Za-z-]+$/.test(part) && (index === 1 || !/^\d+$/.test(part) || part.length === 1 || !part.startsWith('0'))));
}

/** 构建和打包共用版本来源；当前工程要求Cargo显式声明package.version。
 * @param {string | URL} root
 */
export function readReleaseInfo(root = new URL('../', import.meta.url)) {
  const directory = root instanceof URL ? fileURLToPath(root) : root;
  const npm = JSON.parse(readFileSync(resolve(directory, 'package.json'), 'utf8'));
  const tauri = JSON.parse(readFileSync(resolve(directory, 'src-tauri/tauri.conf.json'), 'utf8'));
  const sections = readFileSync(resolve(directory, 'src-tauri/Cargo.toml'), 'utf8').split(/^\s*\[([^\]]+)\][ \t]*$/m);
  const packageSections = sections.filter((value, index) => index % 2 === 1 && value === 'package');
  const packageIndex = sections.findIndex((value, index) => index % 2 === 1 && value === 'package');
  const section = packageIndex >= 0 ? sections[packageIndex + 1] : '';
  const versions = [...section.matchAll(/^version[ \t]*=[ \t]*"([^"\r\n]+)"[ \t]*(?:#.*)?$/gm)];
  if (packageSections.length !== 1 || versions.length !== 1) throw new Error('Cargo必须显式声明唯一的package.version');
  const version = npm.version;
  if (!validVersion(version)
    || version !== tauri.version || version !== versions[0][1]) throw new Error('npm、Tauri与Cargo版本不一致或无效，停止构建／打包');
  if (typeof tauri.productName !== 'string' || !tauri.productName.trim()
    || typeof tauri.identifier !== 'string' || !tauri.identifier.trim()) throw new Error('缺少应用名称或标识');
  return { version, name: tauri.productName, identifier: tauri.identifier };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { process.stdout.write(JSON.stringify(readReleaseInfo()) + '\n'); }
  catch (error) { process.stderr.write((error instanceof Error ? error.message : '版本核对失败') + '\n'); process.exitCode = 1; }
}
