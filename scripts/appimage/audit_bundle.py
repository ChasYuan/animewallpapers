#!/usr/bin/env python3
"""在构建容器中核对 AppDir 的 ELF 基线与包来源，不把宿主库混入发行材料。"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
from electron_runtime import verified_files


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def text_digest(path):
    body = path.read_bytes()
    if body[:6] != b'\x7fELF\x02\x01':
        return None
    offset = struct.unpack_from('<Q', body, 40)[0]
    size, count, names_index = struct.unpack_from('<HHH', body, 58)
    sections = [struct.unpack_from('<IIQQQQIIQQ', body, offset + i * size) for i in range(count)]
    names = sections[names_index]
    strings = body[names[4]:names[4] + names[5]]
    for section in sections:
        name = strings[section[0]:].split(b'\0', 1)[0]
        if name == b'.text':
            return hashlib.sha256(body[section[4]:section[4] + section[5]]).hexdigest()
    return None


def audit(appdir, output, native, apprun, electron_archive=None):
    electron_files, electron_lock = (verified_files(electron_archive, appdir)
                                     if electron_archive else (set(), None))
    installed = json.loads(Path('/gtk-build/meson-info/intro-installed.json').read_text())
    gtk_paths = {Path(value) for value in installed.values() if isinstance(value, str)}
    gtk_resolved = {path.resolve() for path in gtk_paths}
    index = {}
    for listing in Path('/var/lib/dpkg/info').glob('*.list'):
        package = listing.name[:-5]
        for line in listing.read_text().splitlines():
            path = Path(line)
            index.setdefault(path.name, []).append((path, package))
    for path in gtk_paths:
        index.setdefault(path.name, []).insert(0, (path, 'custom-gtk'))
    package_rows = subprocess.check_output([
        'dpkg-query', '-W', '-f=${binary:Package}\t${Version}\t${source:Package}\t${source:Version}\n'
    ], text=True)
    packages = {}
    for line in package_rows.splitlines():
        name, version, source, source_version = line.split('\t')
        packages[name] = {'binary': name, 'version': version, 'source': source, 'source_version': source_version}
    rows, assets, links, failures, used = [], [], [], [], set()
    known = {text_digest(native): 'application', text_digest(apprun): 'AppRun'}
    cache = {}
    for path in sorted(appdir.rglob('*')):
        if path.is_symlink():
            target = path.readlink()
            links.append({'file': str(path.relative_to(appdir)), 'target': str(target)})
            if target.is_absolute() or not path.resolve().is_relative_to(appdir.resolve()) or not path.exists():
                failures.append(f'non-portable symbolic link: {path.relative_to(appdir)}')
            continue
        if not path.is_file():
            continue
        with path.open('rb') as stream:
            elf = stream.read(4) == b'\x7fELF'
        if not elf:
            relative = str(path.relative_to(appdir))
            checksum = digest(path)
            if relative.startswith('usr/share/doc/animewallpapers/'):
                assets.append({'file': relative, 'sha256': checksum, 'origin': 'distribution-notices'})
                continue
            owner = None
            if relative in electron_files:
                assets.append({'file': relative, 'sha256': checksum, 'origin': 'electron-official-archive'})
                continue
            for candidate, package in index.get(path.name, []):
                if candidate.is_file() and digest(candidate) == checksum:
                    owner = 'custom-gtk' if candidate.resolve() in gtk_resolved else package
                    break
            if owner in packages:
                used.add(owner)
            elif owner is None:
                if relative.startswith('usr/lib/animewallpapers/konachan-electron/'):
                    failures.append(f'unverified electron asset: {relative}')
                elif relative in ('AppRun', 'animewallpapers.png') or relative.startswith((
                    'usr/lib/animewallpapers/', 'usr/share/applications/', 'usr/share/icons/hicolor/')):
                    owner = 'application/resources'
                elif relative == 'apprun-hooks/linuxdeploy-plugin-gtk.sh':
                    owner = 'linuxdeploy-gtk-plugin'
                elif path.name in ('gschemas.compiled', 'giomodule.cache', 'immodules.cache', 'loaders.cache'):
                    owner = 'generated-cache'
                else:
                    failures.append(f'unmapped asset: {relative}')
            assets.append({'file': relative, 'sha256': checksum, 'origin': owner})
            continue
        relative = str(path.relative_to(appdir))
        text = text_digest(path)
        dynamic = subprocess.check_output(['readelf', '-d', str(path)], text=True)
        needed = re.findall(r'\(NEEDED\).*?\[(.*?)\]', dynamic)
        versions = subprocess.check_output(['readelf', '--version-info', str(path)], text=True)
        if 'GLIBC_PRIVATE' in versions:
            failures.append(f'private glibc ABI dependency: {relative}')
        glibc = sorted(set(re.findall(r'\bGLIBC_(\d+\.\d+)', versions)), key=lambda s: tuple(map(int, s.split('.'))))
        glibcxx = sorted(set(re.findall(r'\bGLIBCXX_(\d+\.\d+\.\d+)', versions)), key=lambda s: tuple(map(int, s.split('.'))))
        owner, original = known.get(text), None
        if relative in electron_files:
            owner = 'electron-official-archive'
        if owner is None:
            for candidate, package in index.get(path.name, []):
                if not candidate.is_file():
                    continue
                if candidate not in cache:
                    cache[candidate] = text_digest(candidate)
                if cache[candidate] == text:
                    owner = 'custom-gtk' if candidate.resolve() in gtk_resolved else package
                    original = candidate
                    break
        if owner is None:
            failures.append(f'unmapped ELF: {relative}')
        elif owner in packages:
            used.add(owner)
        if any(re.search(r'(tinysparql|tracker-sparql|libjbig|libpixbufloader-tiff)', name, re.I) for name in [relative, *needed]):
            failures.append(f'excluded dependency: {relative}')
        if glibc and tuple(map(int, glibc[-1].split('.'))) > (2, 35):
            failures.append(f'glibc exceeds 2.35: {relative}: {glibc[-1]}')
        rows.append({'file': relative, 'sha256': digest(path), 'text_sha256': text,
                     'origin': owner, 'original': str(original) if original else None,
                     'original_sha256': digest(original) if original else None,
                     'needed': needed, 'glibc_max': glibc[-1] if glibc else None,
                     'glibcxx_max': glibcxx[-1] if glibcxx else None})
    for path in appdir.rglob('*'):
        if re.search(r'(tinysparql|tracker-sparql|Tracker-3|Tsparql-3|libjbig|libpixbufloader-tiff)', path.name, re.I):
            failures.append(f'forbidden bundled file: {path.relative_to(appdir)}')
    bundled_names = {path.name for path in appdir.rglob('*') if path.is_file()}
    external = sorted({name for row in rows for name in row['needed'] if name not in bundled_names})
    result = {'schema_version': 1, 'glibc_limit': '2.35', 'elf': rows, 'assets': assets, 'links': links,
              'system_libraries': external,
              'ubuntu_packages': [packages[name] for name in sorted(used)],
              'custom_gtk': {'version': '3.24.52', 'tracker3': False,
                             'archive_sha256': '80931fa472a77b9a164f6740e3c0b444fac6770054632d35a7ff9d679e5e7b9f'},
              'failures': failures}
    if electron_lock:
        result['electron_runtime'] = electron_lock
    output.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({'elf': len(rows), 'ubuntu_packages': len(used), 'failures': failures}))
    return not failures


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--appdir', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--native', type=Path, required=True)
    parser.add_argument('--apprun', type=Path, required=True)
    parser.add_argument('--electron-archive', type=Path)
    args = parser.parse_args()
    raise SystemExit(0 if audit(args.appdir, args.output, args.native, args.apprun, args.electron_archive) else 1)
