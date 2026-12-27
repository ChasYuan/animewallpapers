#!/usr/bin/env python3
"""将已核对的统一 Electron Windows 普通版本封装为单文件免安装便携 EXE；拒绝覆盖旧输出，复用锁定运行时与校验链。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import urllib.request
import zlib

from build_desktop import ROOT, IDENTIFIER, cargo_env, digest, release_info
from appimage.electron_runtime import HERE as RUNTIME_DIR, stage_windows, verified_windows_files, sha as runtime_sha
from package_materials import document_materials, source_materials

EXE_NAME = 'animewallpapers.exe'
WORKER_REL = '.tools/target/release/desktop-worker.exe'
LAUNCHER_NAME = 'portable-launcher.exe' if sys.platform == 'win32' else 'portable-launcher'
LAUNCHER_REL = f'.tools/target/release/{LAUNCHER_NAME}'
TRAILER_MAGIC = b'AWPORT01'
ARCHIVE_MAGIC = b'AWPE0001'
TRAILER_SIZE = 64
RUNTIME_CACHE_DIR = r'%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime'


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


def build_launcher():
    """使用锁定离线依赖编译原生便携启动器（附带图标与 PerMonitorV2/asInvoker 清单）。"""
    subprocess.run(
        ['cargo', 'build', '--locked', '--offline', '--manifest-path', 'backend/Cargo.toml',
         '--bin', 'portable-launcher', '--release'],
        cwd=ROOT,
        env=cargo_env(ROOT),
        check=True,
    )
    launcher = ROOT / LAUNCHER_REL
    if not launcher.is_file():
        raise ValueError('portable_launcher_missing: ' + str(launcher))
    return launcher


def write_portable_archive(portable_dir, payload_path):
    """按 AWPE0001 流式格式打包并用 zlib 压缩，返回 (payload_sha256, compressed_bytes, unpacked_bytes)。"""
    compressor = zlib.compressobj(level=6)
    hasher = hashlib.sha256()
    compressed_bytes = 0
    unpacked_bytes = 0

    def emit(raw):
        nonlocal compressed_bytes
        chunk = compressor.compress(raw)
        if chunk:
            hasher.update(chunk)
            out.write(chunk)
            compressed_bytes += len(chunk)

    with payload_path.open('wb') as out:
        emit(ARCHIVE_MAGIC)
        for item in sorted(portable_dir.rglob('*')):
            if item.is_symlink():
                raise ValueError('portable_archive_symlink_rejected: ' + str(item))
            if not item.is_file():
                continue
            rel = item.relative_to(portable_dir).as_posix()
            rel_bytes = rel.encode('utf-8')
            size = item.stat().st_size
            emit(struct.pack('<I', len(rel_bytes)))
            emit(rel_bytes)
            emit(struct.pack('<Q', size))
            with item.open('rb') as src:
                remaining = size
                while remaining > 0:
                    data = src.read(min(1024 * 1024, remaining))
                    if not data:
                        raise ValueError('portable_archive_short_read: ' + rel)
                    emit(data)
                    remaining -= len(data)
            unpacked_bytes += size
        emit(struct.pack('<I', 0))
        tail = compressor.flush()
        if tail:
            hasher.update(tail)
            out.write(tail)
            compressed_bytes += len(tail)

    return hasher.hexdigest(), compressed_bytes, unpacked_bytes


def assemble_portable_exe(launcher_path, payload_path, output_exe, *, payload_sha256, unpacked_bytes):
    """将原生启动器、zlib 负载与 64 字节 AWPORT01 尾标拼装为单文件便携可执行文件。"""
    launcher_size = launcher_path.stat().st_size
    payload_size = payload_path.stat().st_size
    if launcher_size == 0 or payload_size == 0 or unpacked_bytes == 0:
        raise ValueError('portable_exe_invalid_component_size')
    sha_bytes = bytes.fromhex(payload_sha256)
    if len(sha_bytes) != 32:
        raise ValueError('portable_exe_invalid_payload_sha256')
    trailer = TRAILER_MAGIC + struct.pack('<QQQ', launcher_size, payload_size, unpacked_bytes) + sha_bytes
    assert len(trailer) == TRAILER_SIZE
    with output_exe.open('wb') as out:
        with launcher_path.open('rb') as src:
            shutil.copyfileobj(src, out, length=1024 * 1024)
        with payload_path.open('rb') as src:
            shutil.copyfileobj(src, out, length=1024 * 1024)
        out.write(trailer)
    if output_exe.stat().st_size != launcher_size + payload_size + TRAILER_SIZE:
        raise ValueError('portable_exe_size_mismatch')
    return output_exe


def package_directory(target, archive, build, *, verify_runtime=True):
    """在空目标目录构建完整运行时内容并做逐字节核验（不接触用户数据）。"""
    stage_windows(archive, target, encrypt_cookies=True, exe_name=EXE_NAME)
    app = target / 'resources' / 'app'
    app.mkdir(parents=True)
    shutil.copytree(ROOT / 'desktop', app / 'desktop', ignore=shutil.ignore_patterns('__pycache__'))
    shutil.copytree(ROOT / '.tools/electron-ui', app / 'ui')
    (app / 'worker').mkdir()
    shutil.copy2(ROOT / WORKER_REL, app / 'worker/desktop-worker.exe')
    (app / 'package.json').write_text(
        json.dumps({'name': 'animewallpapers', 'version': build['version'], 'main': 'desktop/main.cjs'}, indent=2) + '\n',
        encoding='utf-8', newline='\n',
    )
    files = {p.relative_to(app).as_posix(): digest(p) for p in sorted(app.rglob('*')) if p.is_file()}
    (app / 'desktop-distribution.json').write_text(
        json.dumps(dict(v=1, profile='release', identifier=IDENTIFIER, version=build['version'], files=files),
                   ensure_ascii=False, indent=2) + '\n',
        encoding='utf-8', newline='\n',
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
        f'animewallpapers Windows x64 单文件便携版 {build["version"]}\n'
        '启动：直接双击 animewallpapers-<version>-win32-x64-portable.exe（免安装、不写注册表，首次自动释放并校验运行时，二次启动秒开）。\n'
        f'worker 身份：{build["files"][WORKER_REL]}\n'
        f'运行时缓存：{RUNTIME_CACHE_DIR}\\\n'
        f'用户数据目录：%LOCALAPPDATA%\\{IDENTIFIER}\\\n'
        '升级与回退：正常退出旧版后直接运行新版便携 EXE 即可延续原数据并自动清理旧运行时缓存；同 SQLite schema 23 版本间可直接回退。\n'
        '账号与安全：双站凭据由 Windows 凭据管理器（Credential Manager）保存；Konachan 通过 EnableCookieEncryption 与 DPAPI/App-Bound 加密门控后跨重启保留加密访问会话，弱后端自动降级内存。\n'
        '只读模式（禁用 Konachan 评分写回）：命令行设置 ANIMEWALLPAPER_K_API_WRITE=0 后启动。\n'
        '回退系统标题栏：命令行设置 ANIMEWALLPAPER_SYSTEM_TITLEBAR=1 后启动。\n'
        '首次运行提示：本私有版本未购买商业代码签名，Windows SmartScreen 首次提示时点击“更多信息 → 仍要运行”即可。\n',
        encoding='utf-8',
    )
    manifest = {p.relative_to(target).as_posix(): digest(p) for p in sorted(target.rglob('*')) if p.is_file()}
    (target / 'SHA256SUMS').write_text(''.join(f'{sha}  {name}\n' for name, sha in manifest.items()), encoding='utf-8', newline='\n')
    if verify_runtime:
        subprocess.run(['node', '-e', 'require(process.argv[1]).loadLayout(process.argv[2])',
                        str(app / 'desktop/layout.cjs'), str(app)], check=True)
        worker = app / 'worker/desktop-worker.exe'
        subprocess.run(['node', str(ROOT / 'scripts/verify-desktop-worker.cjs'),
                        str(worker), build['version'], files['worker/desktop-worker.exe'],
                        str(worker.stat().st_size)], check=True, timeout=45)
    return len(manifest), files['worker/desktop-worker.exe']


def verify_portable_exe(portable_exe, archive, build, *, expected_payload_sha256, expected_unpacked_bytes, worker_sha):
    """在真实 Windows 上端到端执行单文件便携 EXE 自检：校验首次自解压、逐文件完整性、worker 身份及二次缓存命中。"""
    with tempfile.TemporaryDirectory(prefix='win-portable-verify-', dir=ROOT / '.tools') as temp:
        temp_dir = Path(temp)
        cache_dir = temp_dir / 'runtime-cache'
        report1_path = temp_dir / 'verify-1.json'
        report2_path = temp_dir / 'verify-2.json'
        env = dict(os.environ)
        env['ANIMEWALLPAPER_PORTABLE_RUNTIME_DIR'] = str(cache_dir)

        subprocess.run([str(portable_exe), f'--portable-verify-only={report1_path}'], env=env, check=True, timeout=180)
        report1 = json.loads(report1_path.read_text(encoding='utf-8'))
        if (report1.get('version') != build['version']
                or report1.get('extracted') is not True
                or report1.get('payloadSha256') != expected_payload_sha256
                or report1.get('unpackedBytes') != expected_unpacked_bytes):
            raise ValueError('portable_exe_first_extract_verification_failed')

        runtime_dir = Path(report1['runtimeDir'])
        verified_windows_files(archive, runtime_dir, encrypt_cookies=True, exe_name=EXE_NAME)
        app = runtime_dir / 'resources' / 'app'
        subprocess.run(['node', '-e', 'require(process.argv[1]).loadLayout(process.argv[2])',
                        str(app / 'desktop/layout.cjs'), str(app)], check=True)
        worker = Path(report1['workerExe'])
        subprocess.run(['node', str(ROOT / 'scripts/verify-desktop-worker.cjs'),
                        str(worker), build['version'], worker_sha,
                        str(worker.stat().st_size)], check=True, timeout=45)

        subprocess.run([str(portable_exe), f'--portable-verify-only={report2_path}'], env=env, check=True, timeout=60)
        report2 = json.loads(report2_path.read_text(encoding='utf-8'))
        if report2.get('extracted') is not False or report2.get('runtimeDir') != report1['runtimeDir']:
            raise ValueError('portable_exe_cache_reuse_verification_failed')


def build(output, archive, *, download_runtime=False):
    info = release_info(ROOT)
    version = info['version']
    if output.exists() or output.is_symlink():
        raise ValueError('new_release_directory_required')
    ensure_runtime_archive(archive, download=download_runtime)
    subprocess.run(['node', '-e', "require('./desktop/layout.cjs').loadLayout(process.cwd())"], cwd=ROOT, check=True)
    build_manifest = json.loads((ROOT / '.tools/desktop-build-release.json').read_text(encoding='utf-8'))
    launcher_path = build_launcher()
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f'win-portable-{version}-', dir=ROOT / '.tools') as temporary:
        staging = Path(temporary)
        bundle_name = f'animewallpapers-{version}-win32-x64'
        portable = staging / bundle_name
        file_count, worker_sha = package_directory(portable, archive, build_manifest)
        payload_path = staging / 'payload.zlib'
        payload_sha256, compressed_bytes, unpacked_bytes = write_portable_archive(portable, payload_path)

        result = staging / 'release'
        result.mkdir()
        portable_exe = result / f'{bundle_name}-portable.exe'
        assemble_portable_exe(
            launcher_path,
            payload_path,
            portable_exe,
            payload_sha256=payload_sha256,
            unpacked_bytes=unpacked_bytes,
        )
        self_extract_verified = False
        if sys.platform == 'win32':
            verify_portable_exe(
                portable_exe,
                archive,
                build_manifest,
                expected_payload_sha256=payload_sha256,
                expected_unpacked_bytes=unpacked_bytes,
                worker_sha=worker_sha,
            )
            self_extract_verified = True

        for name in ['PRIVACY.md', 'UPGRADE_RECOVERY.md', 'APPLICATION_LICENSE.md']:
            shutil.copyfile(ROOT / 'docs' / name, result / name)
        git_base = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        dirty = bool(subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT))
        worker_bytes = (ROOT / WORKER_REL).stat().st_size
        manifest = dict(
            schema_version=2,
            version=version,
            kind='electron-windows-portable-exe',
            source_revision=git_base,
            source_worktree_dirty=dirty,
            build_inputs=build_manifest['files'],
            portable_exe=dict(
                file=portable_exe.name,
                sha256=digest(portable_exe),
                bytes=portable_exe.stat().st_size,
                payload_sha256=payload_sha256,
                payload_bytes=compressed_bytes,
                unpacked_bytes=unpacked_bytes,
            ),
            launcher=dict(sha256=digest(launcher_path), bytes=launcher_path.stat().st_size),
            worker=dict(sha256=worker_sha, bytes=worker_bytes),
            electron_version='43.8.6',
            payload_checksums=file_count,
            runtime_cache_dir=RUNTIME_CACHE_DIR,
            data_identifier=IDENTIFIER,
            checks=dict(
                layout=True,
                checksums=True,
                actual_worker_identity=True,
                portable_self_extract=self_extract_verified,
                ordinary_gui=False,
            ),
        )
        (result / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8', newline='\n')
        sums = {p.name: digest(p) for p in sorted(result.iterdir())}
        (result / 'SHA256SUMS').write_text(''.join(f'{sha}  {name}\n' for name, sha in sums.items()), encoding='utf-8', newline='\n')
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
    print(json.dumps({k: report[k] for k in ['version', 'portable_exe', 'worker']}, ensure_ascii=False))
