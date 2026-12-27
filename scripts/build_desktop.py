#!/usr/bin/env python3
"""一次构建同版Svelte、默认配置worker及清单；不更新旧正式包或业务数据。"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
IDENTIFIER = 'io.github.ChasYuan.animewallpaper.electron-trial'


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()


def inputs(root):
    files = []
    for folder, pattern in [('src', '*'), ('desktop', '*'), ('backend/src', '*'),
                            ('backend/fixtures', '*'), ('backend/migrations', '*')]:
        files.extend(p for p in (root / folder).rglob(pattern) if p.is_file())
    files.extend(root / p for p in ['index.html', 'package.json', 'package-lock.json', 'vite.config.ts',
        'svelte.config.js', 'tsconfig.json', 'rust-toolchain.toml', 'backend/Cargo.toml', 'backend/Cargo.lock',
        'desktop/app.json', 'scripts/build_desktop.py', 'scripts/release-info.mjs',
        'scripts/verify-desktop-worker.cjs'])
    return {str(p.relative_to(root)): digest(p) for p in sorted(set(files))}


def release_info(root):
    return json.loads(subprocess.check_output(['node', str(root / 'scripts/release-info.mjs')], cwd=root))


def write_manifest(root, profile, before, verified):
    if inputs(root) != before:
        raise ValueError('desktop_sources_changed_during_build')
    ui = '.tools/electron-debug-ui' if profile == 'debug' else '.tools/electron-ui'
    worker = f'.tools/target/{profile}/desktop-worker'
    info = release_info(root)
    identity = dict(version=info['version'], sha256=digest(root / worker), bytes=(root / worker).stat().st_size)
    if identity != verified:
        raise ValueError('desktop_worker_identity_changed')
    files = dict(before)
    for p in (root / ui).rglob('*'):
        if p.is_file():
            files[str(p.relative_to(root))] = digest(p)
    files[worker] = identity['sha256']
    value = dict(v=1, profile=profile, identifier=IDENTIFIER, version=info['version'], files=files)
    output = root / '.tools' / f'desktop-build-{profile}.json'
    temporary = output.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n')
    temporary.replace(output)
    return value


def build(profile):
    before = inputs(ROOT)
    ui = '.tools/electron-debug-ui' if profile == 'debug' else '.tools/electron-ui'
    subprocess.run(['node', 'node_modules/vite/bin/vite.js', 'build', '--outDir', ui], cwd=ROOT, check=True)
    cargo = ['bash', 'scripts/project-env.sh', 'cargo', 'build', '--locked', '--offline',
             '--manifest-path', 'backend/Cargo.toml', '--bin', 'desktop-worker']
    if profile == 'release':
        cargo.append('--release')
    subprocess.run(cargo, cwd=ROOT, check=True)
    worker = ROOT / f'.tools/target/{profile}/desktop-worker'
    identity = dict(version=release_info(ROOT)['version'], sha256=digest(worker), bytes=worker.stat().st_size)
    subprocess.run(['node', 'scripts/verify-desktop-worker.cjs', str(worker),
                    identity['version'], identity['sha256'], str(identity['bytes'])],
                   cwd=ROOT, check=True, timeout=45)
    # 不复用all-features测试偶然留下的受控worker，必须由上面的默认配置构建生成。
    return write_manifest(ROOT, profile, before, identity)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--profile', choices=['debug', 'release'], default='release')
    args = parser.parse_args()
    report = build(args.profile)
    print(json.dumps({'profile': args.profile, 'version': report['version'], 'files': len(report['files'])}))
