#!/usr/bin/env python3
"""裁剪非产品运行范围的自动捆绑插件；先验证反向依赖，拒绝删除仍被使用的库。"""
import argparse
from pathlib import Path
import re
import shutil
import subprocess

REMOVED = {'libpixbufloader-tiff.so', 'libtiff.so.5', 'libjbig.so.0', 'libdeflate.so.0'}


def without_tiff_cache(text):
    return '\n\n'.join(block for block in text.split('\n\n')
                        if not re.search(r'^"(?:[^"\n]*/)?libpixbufloader-tiff\.so"$', block, re.M))


def prepare(root):
    files = list(root.rglob('*'))
    for path in files:
        if path.is_symlink() or not path.is_file() or path.name in REMOVED:
            continue
        with path.open('rb') as stream:
            elf = stream.read(4) == b'\x7fELF'
        if elf:
            dynamic = subprocess.check_output(['readelf', '-d', str(path)], text=True)
            needed = set(re.findall(r'\(NEEDED\).*?\[(.*?)\]', dynamic))
            if needed & REMOVED:
                raise ValueError(f'refusing to remove dependency used by {path}: {needed & REMOVED}')
    for path in files:
        if path.name in REMOVED and (path.is_file() or path.is_symlink()):
            path.unlink()
    cache = root / 'usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache'
    cache.write_text(without_tiff_cache(cache.read_text()))
    for name in ('libjbig0', 'libjbig-dev', 'libtiff5', 'libdeflate0'):
        shutil.rmtree(root / 'usr/share/doc' / name, ignore_errors=True)
    shutil.rmtree(root / 'usr/lib/girepository-1.0', ignore_errors=True)
    (root / 'AppRun.wrapped').unlink(missing_ok=True)
    shutil.copyfile(Path(__file__).with_name('AppRun'), root / 'AppRun')
    (root / 'AppRun').chmod(0o755)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('appdir', type=Path)
    prepare(parser.parse_args().appdir)
