#!/usr/bin/env python3
"""离线核验并装入官方Electron档案；拒绝覆盖既有运行时及不安全ZIP条目。"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import stat
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
RELATIVE = Path('usr/lib/animewallpapers/konachan-electron')
SENTINEL = b'dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX'


def encrypted_cookie_binary(data):
    """仅接受锁定43.8.6的v1结构，只改变CookieEncryption一字节。"""
    if data.count(SENTINEL) != 1:
        raise ValueError('electron_fuse_sentinel')
    start = data.index(SENTINEL) + len(SENTINEL)
    if data[start:start + 11] != b'\x01\x09101100011':
        raise ValueError('electron_fuse_schema_or_defaults')
    position = start + 3  # version、length之后的index 1。
    return data[:position] + b'1' + data[position + 1:]


def sha(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()


def archive_files(archive, lock, *, encrypt_cookies=False):
    if sha(archive) != lock['sha256']:
        raise ValueError('electron_archive_checksum')
    files = {}
    total = 0
    with zipfile.ZipFile(archive) as bundle:
        for entry in bundle.infolist():
            path = PurePosixPath(entry.filename)
            mode = entry.external_attr >> 16
            total += entry.file_size
            if (path.is_absolute() or '..' in path.parts or '\\' in entry.filename
                    or str(path) != entry.filename.rstrip('/')
                    or stat.S_ISLNK(mode) or total > 1024 * 1024 * 1024
                    or len(files) > 1024):
                raise ValueError('electron_archive_path_or_limit')
            if entry.is_dir():
                continue
            if str(path) in files or stat.S_IFMT(mode) not in (0, stat.S_IFREG):
                raise ValueError('electron_archive_duplicate_or_type')
            data = bundle.read(entry)
            if encrypt_cookies and str(path) == 'electron':
                data = encrypted_cookie_binary(data)
            files[str(path)] = (hashlib.sha256(data).hexdigest(),
                                0o755 if mode & 0o111 else 0o644)
        required = {'electron', 'version', 'LICENSE', 'LICENSES.chromium.html',
                    'icudtl.dat', 'resources.pak', 'chrome_crashpad_handler'}
        if not required <= files.keys() or bundle.read('version').decode().strip() != lock['version']:
            raise ValueError('electron_archive_contract')
    return files


def stage(archive, appdir, *, encrypt_cookies=False):
    lock = json.loads((HERE / 'electron-runtime.json').read_text())
    files = archive_files(archive, lock, encrypt_cookies=encrypt_cookies)
    target = appdir / RELATIVE
    if target.exists() or target.is_symlink():
        raise ValueError('electron_new_output_required')
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.electron-', dir=target.parent) as name:
        temporary = Path(name)
        with zipfile.ZipFile(archive) as bundle:
            for relative, (_, mode) in files.items():
                path = temporary / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                with bundle.open(relative) as source, path.open('wb') as output:
                    shutil.copyfileobj(source, output)
                path.chmod(mode)  # 不携带setuid／setgid位。
        if encrypt_cookies:
            binary = temporary / 'electron'
            binary.write_bytes(encrypted_cookie_binary(binary.read_bytes()))
            if sha(binary) != files['electron'][0]:
                raise ValueError('electron_fuse_write_verification')
        shutil.copyfile(HERE / 'electron-launch', temporary / 'launch')
        (temporary / 'launch').chmod(0o755)
        temporary.rename(target)
    return {'version': lock['version'], 'archive_sha256': lock['sha256'], 'files': len(files)}


def verified_files(archive, appdir, *, encrypt_cookies=False):
    """审计时重新绑定档案和包内字节，不信任包内自报的manifest。"""
    lock = json.loads((HERE / 'electron-runtime.json').read_text())
    files = archive_files(archive, lock, encrypt_cookies=encrypt_cookies)
    files['launch'] = (sha(HERE / 'electron-launch'), 0o755)
    root = appdir / RELATIVE
    if any(path.is_symlink() for path in [root, *root.parents] if path != appdir and path.is_relative_to(appdir)):
        raise ValueError('electron_runtime_symlink')
    actual = {str(path.relative_to(root)) for path in root.rglob('*') if not path.is_dir()}
    if actual != set(files):
        raise ValueError('electron_runtime_file_set')
    for relative, (digest, mode) in files.items():
        path = root / relative
        if (path.is_symlink() or not path.is_file() or sha(path) != digest
                or stat.S_IMODE(path.stat().st_mode) != mode):
            raise ValueError('electron_runtime_content_or_mode: ' + relative)
    return {str(RELATIVE / name) for name in files}, lock


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--appdir', type=Path, required=True)
    parser.add_argument('--encrypt-cookies', action='store_true',
                        help='在新副本启用CookieEncryption，不修改原档案或既有运行时')
    parser.add_argument('--check', action='store_true', help='只读核验完整运行时')
    args = parser.parse_args()
    if args.check:
        files, lock = verified_files(args.archive, args.appdir, encrypt_cookies=args.encrypt_cookies)
        print(json.dumps({'version': lock['version'], 'files': len(files),
                          'cookie_encryption': args.encrypt_cookies, 'verified': True}))
    else:
        print(json.dumps(stage(args.archive, args.appdir, encrypt_cookies=args.encrypt_cookies)))
