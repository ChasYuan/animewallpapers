#!/usr/bin/env python3
"""仅下载并核对固定发行工具／源码；不安装、不执行下载内容、不修改共享环境。"""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / 'scripts/appimage/toolchain-1.0.7.json'


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def prepare(directory, download=False):
    directory.mkdir(parents=True, exist_ok=True)
    lock = json.loads(LOCK.read_text())
    electron = json.loads((ROOT / 'scripts/appimage/electron-runtime.json').read_text())
    rows = lock['artifacts'] + [dict(file=electron['archive'], url=electron['url'], sha256=electron['sha256'], role='electron')]
    for row in rows:
        target = directory / row['file']
        if target.exists() or target.is_symlink():
            if target.is_symlink() or not target.is_file() or digest(target) != row['sha256']:
                raise ValueError('release_tool_content_changed: ' + row['file'])
            continue
        if not download:
            raise ValueError('release_tool_missing: ' + row['file'])
        request = urllib.request.Request(row['url'], headers={'User-Agent':'animewallpaper-release'})
        with tempfile.NamedTemporaryFile(dir=directory, delete=False) as output:
            temporary = Path(output.name)
            try:
                with urllib.request.urlopen(request, timeout=90) as response:
                    total = 0
                    while chunk := response.read(1024 * 1024):
                        total += len(chunk)
                        if total > 512 * 1024 * 1024:
                            raise ValueError('release_download_limit')
                        output.write(chunk)
                output.flush()
                if digest(temporary) != row['sha256']:
                    raise ValueError('release_tool_checksum: ' + row['file'])
                temporary.replace(target)
            finally:
                temporary.unlink(missing_ok=True)
    for name in ['appimagetool-x86_64.AppImage', 'runtime-x86_64']:
        (directory / name).chmod(0o755)
    return rows


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--directory', type=Path, default=ROOT / '.tools/appimage-1.0.7-tools')
    parser.add_argument('--download', action='store_true')
    args = parser.parse_args()
    rows = prepare(args.directory, args.download)
    print(json.dumps({'verified':len(rows), 'directory':str(args.directory)}))
