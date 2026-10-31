#!/usr/bin/env python3
"""按最终 AppDir 审计下载精确 Ubuntu 源包，保留版权原文和哈希。容器内执行。"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess


def source_cached(directory, source, version):
    for descriptor in directory.glob('*.dsc'):
        text = descriptor.read_text()
        if not re.search(r'^Source: ' + re.escape(source) + r'$', text, re.M) or not re.search(
                r'^Version: ' + re.escape(version) + r'$', text, re.M):
            continue
        checksums = re.search(r'^Checksums-Sha256:\n((?: [^\n]+\n)+)', text, re.M)
        if not checksums:
            continue
        for line in checksums[1].splitlines():
            checksum, size, filename = line.split()
            path = directory / filename
            if Path(filename).name != filename or not path.is_file() or path.stat().st_size != int(size) \
                    or hashlib.sha256(path.read_bytes()).hexdigest() != checksum:
                break
        else:
            return True
    return False


def collect(audit_path, output):
    audit = json.loads(audit_path.read_text())
    if audit['failures']:
        raise ValueError('bundle audit must pass before source collection')
    output.mkdir(parents=True, exist_ok=True)
    licenses = output / 'licenses'
    licenses.mkdir(exist_ok=True)
    common = licenses / 'common-licenses'
    shutil.copytree('/usr/share/common-licenses', common, dirs_exist_ok=True)
    sources = {}
    records = []
    for row in audit['ubuntu_packages']:
        package = row['binary'].split(':')[0]
        copyright_file = Path('/usr/share/doc') / package / 'copyright'
        if not copyright_file.is_file():
            raise ValueError(f'missing copyright: {package}')
        target = licenses / f'{package}.copyright'
        shutil.copyfile(copyright_file, target)
        records.append({**row, 'copyright': str(target.relative_to(output))})
        sources[(row['source'], row['source_version'])] = None
    for source, version in sorted(sources):
        directory = output / 'ubuntu-sources' / source
        directory.mkdir(parents=True, exist_ok=True)
        if not source_cached(directory, source, version):
            subprocess.run(['apt-get', 'source', '--download-only', '--only-source',
                            f'{source}={version}'], cwd=directory, check=True)
        if not source_cached(directory, source, version):
            raise ValueError(f'incomplete or mismatched source: {source}={version}')
    files = []
    for path in sorted(output.rglob('*')):
        if path.is_file() and path.name != 'SOURCE-MANIFEST.json':
            files.append({'file': str(path.relative_to(output)), 'bytes': path.stat().st_size,
                          'sha256': hashlib.sha256(path.read_bytes()).hexdigest()})
    (output / 'SOURCE-MANIFEST.json').write_text(json.dumps({
        'ubuntu_packages': records, 'files': files,
        'retrieval': 'apt-get source --download-only --only-source exact-source=version; Ubuntu signed Sources indexes',
    }, indent=2) + '\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--audit', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    collect(args.audit, args.output)
