#!/usr/bin/env python3
"""把已核对的统一Electron普通版本封装成AppImage；不覆盖发行目录或接触用户数据。"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import struct
import tarfile
import tempfile

from build_desktop import ROOT, digest, release_info
from package_desktop import package as package_directory
from prepare_appimage_tools import prepare, LOCK


def verify_checksums(root):
    names = set()
    for line in (root / 'SHA256SUMS').read_text().splitlines():
        expected, name = line.split('  ', 1)
        relative = Path(name)
        if relative.is_absolute() or '..' in relative.parts or name in names:
            raise ValueError('unsafe_distribution_path')
        path = root / relative
        if path.is_symlink() or not path.resolve().is_relative_to(root.resolve()) or not path.is_file() or digest(path) != expected:
            raise ValueError('distribution_content_changed: ' + name)
        names.add(name)
    actual = {str(p.relative_to(root)) for p in root.rglob('*') if not p.is_dir()}
    if actual != names | {'SHA256SUMS'}:
        raise ValueError('distribution_file_set_changed')
    return len(names)


def readable_directories(appdir):
    for directory in [appdir, *(p for p in appdir.rglob('*') if p.is_dir() and not p.is_symlink())]:
        directory.chmod(0o755)


def runtime_sources(tools, output):
    lock = json.loads(LOCK.read_text())
    with tarfile.open(output, 'w:gz') as archive:
        archive.add(LOCK, arcname='runtime-sources/toolchain.json')
        for row in lock['artifacts']:
            if row['role'] == 'source':
                archive.add(tools / row['file'], arcname='runtime-sources/' + row['file'])
    return lock


def build(output, tools):
    info = release_info(ROOT)
    version = info['version']
    if output.exists() or output.is_symlink():
        raise ValueError('new_release_directory_required')
    release_notes = ROOT / f'docs/releases/appimage-{version}.md'
    if not release_notes.is_file():
        raise ValueError('matching_release_notes_required')
    prepare(tools)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f'appimage-{version}-', dir=ROOT / '.tools') as temporary:
        staging = Path(temporary)
        appdir = staging / 'animewallpapers.AppDir'
        appdir.mkdir()
        package_directory(appdir / 'payload', tools / 'electron-v43.8.6-linux-x64.zip')
        payload_count = verify_checksums(appdir / 'payload')
        (appdir / 'AppRun').write_text('#!/usr/bin/env bash\nset -euo pipefail\n'
            'appdir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"\n'
            'exec "$appdir/payload/animewallpapers" "$@"\n')
        (appdir / 'AppRun').chmod(0o755)
        (appdir / 'animewallpapers.desktop').write_text('[Desktop Entry]\nType=Application\n'
            'Name=animewallpapers\nComment=Browse, collect and download anime wallpapers\n'
            'Exec=animewallpapers\nIcon=animewallpapers\nCategories=Graphics;\nTerminal=false\n')
        shutil.copyfile(ROOT / 'backend/icons/128x128@2x.png', appdir / 'animewallpapers.png')
        (appdir / 'usr/bin').mkdir(parents=True)
        (appdir / 'usr/bin/animewallpapers').symlink_to('../../AppRun')
        # 临时目录的0700只保护构建工作区；只读镜像内的程序目录须可供普通用户遍历。
        readable_directories(appdir)
        result = staging / 'release'
        result.mkdir()
        image = result / f'animewallpapers-{version}-x86_64.AppImage'
        environment = dict(os.environ, ARCH='x86_64', APPIMAGE_EXTRACT_AND_RUN='1')
        subprocess.run([str(tools / 'appimagetool-x86_64.AppImage'),
            '--runtime-file', str(tools / 'runtime-x86_64'), '--comp', 'zstd',
            '--mksquashfs-opt=-processors', '--mksquashfs-opt=2',
            str(appdir), str(image)], env=environment, check=True)
        image.chmod(0o755)
        runtime = (tools / 'runtime-x86_64').read_bytes()
        with image.open('rb') as stream:
            # appimagetool可填入AppImage摘要区；ELF主体与运行时代码必须仍匹配。
            embedded = stream.read(len(runtime))
        if len(embedded) != len(runtime) or runtime[:5] != b'\x7fELF\x02':
            raise ValueError('appimage_runtime_truncated')
        phoff = struct.unpack_from('<Q', runtime, 32)[0]
        entry_size, count = struct.unpack_from('<HH', runtime, 54)
        executable_segments = 0
        for index in range(count):
            kind, flags, offset, _, _, size, _, _ = struct.unpack_from(
                '<IIQQQQQQ', runtime, phoff + index * entry_size)
            if kind == 1 and flags & 1:
                executable_segments += 1
                if offset + size > len(runtime) or embedded[offset:offset + size] != runtime[offset:offset + size]:
                    raise ValueError('appimage_runtime_code_changed')
        if not executable_segments:
            raise ValueError('appimage_runtime_code_missing')
        extracted = staging / 'extract'
        extracted.mkdir()
        subprocess.run([str(image), '--appimage-extract'], cwd=extracted, check=True,
                       stdout=subprocess.DEVNULL)
        payload = extracted / 'squashfs-root/payload'
        if verify_checksums(payload) != payload_count:
            raise ValueError('appimage_payload_count_changed')
        layout = json.loads((payload / 'app/desktop-distribution.json').read_text())
        worker = payload / 'app/worker/desktop-worker'
        worker_sha = layout['files']['worker/desktop-worker']
        subprocess.run(['node', str(ROOT / 'scripts/verify-desktop-worker.cjs'),
                        str(worker), version, worker_sha, str(worker.stat().st_size)], check=True)
        subprocess.run(['node', '-e', 'require(process.argv[1]).loadLayout(process.argv[2])',
            str(payload / 'app/desktop/layout.cjs'), str(payload / 'app')], check=True)
        sources = result / f'appimage-runtime-sources-{version}.tar.gz'
        toolchain = runtime_sources(tools, sources)
        shutil.copyfile(release_notes, result / 'README.md')
        for name in ['PRIVACY.md', 'UPGRADE_RECOVERY.md', 'APPLICATION_LICENSE.md']:
            shutil.copyfile(ROOT / 'docs' / name, result / name)
        shutil.copyfile(payload / 'native-requirements.txt', result / 'native-requirements.txt')
        git_base = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        dirty = bool(subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT))
        manifest = dict(schema_version=1, version=version, kind='electron-appimage',
            source_revision=git_base, source_worktree_dirty=dirty,
            build_inputs=json.loads((ROOT / '.tools/desktop-build-release.json').read_text())['files'],
            image=dict(file=image.name, sha256=digest(image), bytes=image.stat().st_size),
            worker=dict(sha256=worker_sha, bytes=worker.stat().st_size),
            runtime_commit=toolchain['runtime_commit'],
            runtime_sha256=digest(tools / 'runtime-x86_64'),
            electron_version='43.8.6', payload_checksums=payload_count,
            checks=dict(extraction=True, checksums=True, layout=True, actual_worker_identity=True,
                        ordinary_gui=False, live_wallet_restart=False, cpu_pss=False),
            data_identifier=layout['identifier'],
            limits=['本轮GUI、真实钱包重启及CPU/PSS未验；已接受的旧候选证据不外推。',
                    '不捆绑宿主动态库或secret-tool；适用系统要求见native-requirements.txt。',
                    '故障恢复专项按用户决定后移；不自动迁移旧正式或源码试用数据。'])
        (result / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
        files = {p.name: digest(p) for p in sorted(result.iterdir())}
        (result / 'SHA256SUMS').write_text(''.join(f'{value}  {name}\n' for name, value in files.items()))
        output.mkdir(mode=0o700)
        for path in result.iterdir():
            path.rename(output / path.name)
    return manifest


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / 'releases' / release_info(ROOT)['version'])
    parser.add_argument('--tools', type=Path, default=ROOT / '.tools/appimage-1.0.4-tools')
    args = parser.parse_args()
    result = build(args.output.absolute(), args.tools.absolute())
    print(json.dumps({k: result[k] for k in ['version', 'image', 'worker']}, ensure_ascii=False))
