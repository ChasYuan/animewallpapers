import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { readReleaseInfo } from './release-info.mjs';

function fixture(run) {
  const root = mkdtempSync(join(tmpdir(), 'animewallpaper-release-'));
  mkdirSync(join(root, 'backend'));
  mkdirSync(join(root, 'desktop'));
  const write = (npm = '0.1.0', tauri = '0.1.0', cargo = '0.1.0') => {
    writeFileSync(join(root, 'package.json'), JSON.stringify({ version: npm }));
    writeFileSync(join(root, 'desktop/app.json'), JSON.stringify({ version: tauri, productName: 'animewallpapers', identifier: 'io.github.ChasYuan.animewallpaper' }));
    writeFileSync(join(root, 'backend/Cargo.toml'), `[package]\nname = "anime-wallpaper"\nversion = "${cargo}"\n\n[dependencies]\nversion = "9.9.9"\n`);
  };
  try { write(); run(root, write); } finally { rmSync(root, { recursive: true }); }
}

test('版本来自同一组清单，不能误取依赖区的version', () => fixture(root => {
  assert.deepEqual(readReleaseInfo(root), { version: '0.1.0', name: 'animewallpapers', identifier: 'io.github.ChasYuan.animewallpaper' });
}));
test('任一清单版本不一致均拒绝，不以某一份为准继续打包', () => fixture((root, write) => {
  for (const versions of [['0.2.0', '0.1.0', '0.1.0'], ['0.1.0', '0.2.0', '0.1.0'], ['0.1.0', '0.1.0', '0.2.0']]) {
    write(...versions); assert.throws(() => readReleaseInfo(root), /版本不一致/);
  }
}));
test('缺失／重复Cargo版本或workspace继承不被猜成当前应用版本', () => fixture(root => {
  for (const cargo of ['[dependencies]\nversion = "0.1.0"', '[package]\nversion.workspace = true', '[package]\nversion = "0.1.0"\nversion = "0.1.0"']) {
    writeFileSync(join(root, 'backend/Cargo.toml'), cargo); assert.throws(() => readReleaseInfo(root), /Cargo必须/);
  }
}));
test('版本不是显示文案或缺失值，正式与预发布版本均可一致读取', () => fixture((root, write) => {
  for (const version of ['', '01.1.0', 'development', null, 1, '0.1.0-01', '0.1.0-a_b', '0.1.0-rc..1', '0.1.0+build..1']) { write(version, version, String(version)); assert.throws(() => readReleaseInfo(root)); }
  write('0.1.0-rc.1+local', '0.1.0-rc.1+local', '0.1.0-rc.1+local'); assert.equal(readReleaseInfo(root).version, '0.1.0-rc.1+local');
}));
