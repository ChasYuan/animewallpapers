#!/usr/bin/env python3
"""将已核对的统一 Electron Windows 普通版本封装为免安装便携 ZIP；拒绝覆盖旧输出，复用锁定运行时与校验链。"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import urllib.request
import zipfile

from build_desktop import ROOT, IDENTIFIER, digest, release_info
from appimage.electron_runtime import HERE as RUNTIME_DIR, stage_windows, verified_windows_files, sha as runtime_sha
from package_materials import document_materials, source_materials

EXE_NAME = 'animewallpapers.exe'
WORKER_REL = '.tools/target/release/desktop-worker.exe'


def ensure_runtime_archive(archive, *, download=False):
    lock = json.loads((RUNTIME_DIR / 'electron-runtime.json').read_text(encoding='utf-8'))['win32_x64']
    if archive.is_file():
        if runtime_sha(archive) != lock['sha256']:
            raise ValueError('windows_electron_archive_checksum_mismatch')
        return archive
    if not download:
        raise ValueError('windows_electron_archive_missing: ' + str(archive))
    archive.parent.mkdir(parents=True, exist_ok=True)
    temporary = archive.with_suffix('.part')
    try:
        with urllib.request.urlopen(lock['url'], timeout=120) as response, temporary.open('wb') as out:
            shutil.copyfileobj(response, out)
        if runtime_sha(temporary) != lock['sha256']:
            raise ValueError('windows_electron_archive_checksum_mismatch')
        temporary.replace(archive)
    finally:
        temporary.unlink(missing_ok=True)
    return archive


def package_directory(target, archive, build, *, verify_runtime=True):
    """在空目标目录构建完整免安装便携目录（不接触用户数据）。"""
    stage_windows(archive, target, encrypt_cookies=True, exe_name=EXE_NAME)
    app = target / 'resources' / 'app'
    app.mkdir(parents=True)
    shutil.copytree(ROOT / 'desktop', app / 'desktop', ignore=shutil.ignore_patterns('__pycache__'))
    shutil.copytree(ROOT / '.tools/electron-ui', app / 'ui')
    (app / 'worker').mkdir()
    shutil.copy2(ROOT / WORKER_REL, app / 'worker/desktop-worker.exe')
    (app / 'package.json').write_text(
        json.dumps({'name': 'animewallpapers', 'version': build['version'], 'main': 'desktop/main.cjs'}, indent=2) + '\n',
        encoding='utf-8',
    )
    files = {p.relative_to(app).as_posix(): digest(p) for p in sorted(app.rglob('*')) if p.is_file()}
    (app / 'desktop-distribution.json').write_text(
        json.dumps(dict(v=1, profile='release', identifier=IDENTIFIER, version=build['version'], files=files),
                   ensure_ascii=False, indent=2) + '\n',
        encoding='utf-8',
    )
    verified_windows_files(archive, target, encrypt_cookies=True, exe_name=EXE_NAME)
    names = ['APPLICATION_LICENSE.md', 'THIRD_PARTY_NOTICES.md', 'DEPENDENCY_LICENSES.md',
             'dependency-licenses.json', 'DEPENDENCY_LICENSE_TEXTS.md', 'dependency-license-texts.json',
             'THIRD_PARTY_LICENSE_TEXTS.txt', 'dependency-license-supplements.json']
    paths = ['docs/' + name for name in names]
    paths += [p.relative_to(ROOT).as_posix() for p in sorted((ROOT / 'docs/licenses').rglob('*')) if p.is_file()]
    paths += ['backend/icons/README.md', 'backend/icons/LICENSE.moebooru']
    documents = document_materials(ROOT, paths)
    inventory = json.loads(documents['docs/dependency-licenses.json'])
    for key, path in [('cargo_lock_sha256', 'backend/Cargo.lock'), ('package_lock_sha256', 'package-lock.json')]:
        if inventory['inputs'][key] != build['files'][path]:
            raise ValueError('desktop_license_build_mismatch')
    for name, body in {**documents, **source_materials(ROOT, documents)}.items():
        dst = target / 'materials' / name
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(body)
    (target / 'README.txt').write_text(
        f'animewallpapers Windows x64 便携版 {build["version"]}\n'
        f'启动：解压整份目录后直接双击 {EXE_NAME}（免安装，不写注册表）。\n'
        f'worker 身份：{build["files"][WORKER_REL]}\n'
        f'数据目录：%LOCALAPPDATA%\\{IDENTIFIER}\\\n'
        '升级与回退：正常退出旧版后直接解压运行新版便携目录即可延续原数据；同 SQLite schema 23 版本间可直接回退。\n'
        '账号与安全：双站凭据由 Windows 凭据管理器（Credential Manager）保存；Konachan 通过 EnableCookieEncryption 与 DPAPI/App-Bound 加密门控后跨重启保留加密访问会话，弱后端自动降级内存。\n'
        '只读模式（禁用 Konachan 评分写回）：命令行设置 ANIMEWALLPAPER_K_API_WRITE=0 后启动。\n'
        '回退系统标题栏：命令行设置 ANIMEWALLPAPER_SYSTEM_TITLEBAR=1 后启动。\n'
        '首次运行提示：本私有版本未购买商业代码签名，Windows SmartScreen 首次提示时点击“更多信息 → 仍要运行”即可。\n',
        encoding='utf-8',
    )
    manifest = {p.relative_to(target).as_posix(): digest(p) for p in sorted(target.rglob('*')) if p.is_file()}
    (target / 'SHA256SUMS').write_text(''.join(f'{sha}  {name}\n' for name, sha in manifest.items()), encoding='utf-8')
    if verify_runtime:
        subprocess.run(['node', '-e', 'require(process.argv[1]).loadLayout(process.argv[2])',
                        str(app / 'desktop/layout.cjs'), str(app)], check=True)
        worker = app / 'worker/desktop-worker.exe'
        subprocess.run(['node', str(ROOT / 'scripts/verify-desktop-worker.cjs'),
                        str(worker), build['version'], files['worker/desktop-worker.exe'],
                        str(worker.stat().st_size)], check=True, timeout=45)
    return len(manifest), files['worker/desktop-worker.exe']


def build(output, archive, *, download_runtime=False):
    info = release_info(ROOT)
    version = info['version']
    if output.exists() or output.is_symlink():
        raise ValueError('new_release_directory_required')
    ensure_runtime_archive(archive, download=download_runtime)
    subprocess.run(['node', '-e', "require('./desktop/layout.cjs').loadLayout(process.cwd())"], cwd=ROOT, check=True)
    build_manifest = json.loads((ROOT / '.tools/desktop-build-release.json').read_text(encoding='utf-8'))
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f'win-portable-{version}-', dir=ROOT / '.tools') as temporary:
        staging = Path(temporary)
        bundle_name = f'animewallpapers-{version}-win32-x64'
        portable = staging / bundle_name
        file_count, worker_sha = package_directory(portable, archive, build_manifest)
        result = staging / 'release'
        result.mkdir()
        zip_path = result / f'{bundle_name}.zip'
        with zipfile.ZipFile(zip_path, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
            for item in sorted(portable.rglob('*')):
                if item.is_file():
                    zf.write(item, arcname=f'{bundle_name}/{item.relative_to(portable).as_posix()}')
        for name in ['PRIVACY.md', 'UPGRADE_RECOVERY.md', 'APPLICATION_LICENSE.md']:
            shutil.copyfile(ROOT / 'docs' / name, result / name)
        git_base = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        dirty = bool(subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT))
        worker_bytes = (ROOT / WORKER_REL).stat().st_size
        manifest = dict(
            schema_version=1,
            version=version,
            kind='electron-windows-portable',
            source_revision=git_base,
            source_worktree_dirty=dirty,
            build_inputs=build_manifest['files'],
            archive=dict(file=zip_path.name, sha256=digest(zip_path), bytes=zip_path.stat().st_size),
            worker=dict(sha256=worker_sha, bytes=worker_bytes),
            electron_version='43.8.6',
            payload_checksums=file_count,
            data_identifier=IDENTIFIER,
            checks=dict(layout=True, checksums=True, actual_worker_identity=True, ordinary_gui=False),
        )
        (result / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        sums = {p.name: digest(p) for p in sorted(result.iterdir())}
        (result / 'SHA256SUMS').write_text(''.join(f'{sha}  {name}\n' for name, sha in sums.items()), encoding='utf-8')
        subprocess.run(['node', '-e', "require('./desktop/layout.cjs').loadLayout(process.cwd())"], cwd=ROOT, check=True)
        output.mkdir(mode=0o700)
        for path in result.iterdir():
            shutil.move(str(path), str(output / path.name))
    return manifest


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / 'releases' / f"{release_info(ROOT)['version']}-windows")
    parser.add_argument('--archive', type=Path, default=ROOT / '.tools/runtime/electron-v43.8.6-win32-x64.zip')
    parser.add_argument('--download-runtime', action='store_true')
    args = parser.parse_args()
    report = build(args.output.absolute(), args.archive.absolute(), download_runtime=args.download_runtime)
    print(json.dumps({k: report[k] for k in ['version', 'archive', 'worker']}, ensure_ascii=False))
