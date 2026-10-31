"""核对既有运行库快照与本机包原件，离线归档许可文本；不复制库、不执行程序。"""
import argparse
import datetime
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile

from collect_license_texts import read_regular
from collect_system_runtime import package_info, sha as file_sha, validate_snapshot

ROOT = Path(__file__).resolve().parents[1]
LICENSE_ROOT = Path('/usr/share/licenses')
DOC_ROOT = Path('/usr/share/doc')
LIB_ROOTS = tuple(map(Path, ('/usr/lib', '/usr/lib64', '/lib', '/lib64')))
MAX_TOTAL = 32 * 1024 * 1024
MAX_MEMBERS = 1024


def digest(body):
    return hashlib.sha256(body).hexdigest()


def local_command(arguments):
    result = subprocess.run(arguments, env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
                            stdin=subprocess.DEVNULL, capture_output=True, timeout=15, check=False)
    if result.returncode or len(result.stdout) + len(result.stderr) > 1024 * 1024:
        raise ValueError('system_license_command_failed')
    result.stdout.decode('utf-8')
    return result.stdout


def scoped_input(project, path):
    path = path.absolute()
    if '..' in path.parts or not path.is_relative_to(project / '.tools') \
            or path.resolve(strict=True) != path or not path.is_file():
        raise ValueError('system_license_input_scope')
    return path


def read_license(entry, listed, license_root=LICENSE_ROOT, doc_root=DOC_ROOT):
    path, expected = Path(entry['path']), Path(entry['resolved'])
    if '..' in path.parts or '..' in expected.parts or str(path) not in listed \
            or not path.is_relative_to(license_root):
        raise ValueError('system_license_unlisted_path')
    resolved = path.resolve(strict=True)
    in_license = resolved.is_relative_to(license_root.resolve(strict=True))
    in_doc = resolved.is_relative_to(doc_root.resolve(strict=True)) and str(resolved) in listed
    binding = 'license_root' if in_license else 'same_package_listed_document'
    if resolved != expected or not (in_license or in_doc) or entry['binding'] != binding:
        raise ValueError('system_license_path_changed')
    body = read_regular(resolved, 4 * 1024 * 1024)
    if len(body) != entry['bytes'] or digest(body) != entry['sha256'] \
            or path.resolve(strict=True) != resolved:
        raise ValueError('system_license_text_changed')
    return body


def verify_library(row, package_files):
    path, resolved = Path(row['path']), Path(row['resolved'])
    if not any(resolved.is_relative_to(root.resolve(strict=True)) for root in LIB_ROOTS) \
            or path.resolve(strict=True) != resolved or resolved.is_symlink() \
            or not any(str(resolved) in package_files[name] for name in row['owners']) \
            or resolved.stat().st_size != row['bytes'] or file_sha(resolved) != row['sha256']:
        raise ValueError('system_license_library_changed')
    requested = row.get('requested_path')
    if requested and Path(requested).resolve(strict=True) != resolved:
        raise ValueError('system_license_library_alias_changed')


def archive_bytes(files):
    if not isinstance(files, dict) or not 1 <= len(files) <= MAX_MEMBERS:
        raise ValueError('system_license_archive_budget')
    for name, body in files.items():
        if not isinstance(name, str) or not isinstance(body, bytes) or len(body) > 4 * 1024 * 1024 or len(name) > 240 \
                or '\\' in name or '\0' in name or name.startswith('/') \
                or any(ord(character) < 32 or ord(character) == 127 for character in name) \
                or any(part in ('', '.', '..') for part in name.split('/')):
            raise ValueError('system_license_archive_member')
    if sum(map(len, files.values())) > MAX_TOTAL:
        raise ValueError('system_license_archive_budget')
    result = io.BytesIO()
    with gzip.GzipFile(fileobj=result, mode='wb', filename='', mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode='w', format=tarfile.PAX_FORMAT) as packed:
            for name, body in sorted(files.items()):
                entry = tarfile.TarInfo('system-runtime-license-texts/' + name)
                entry.size = len(body)
                entry.mode = 0o644
                entry.mtime = 0
                packed.addfile(entry, io.BytesIO(body))
    return result.getvalue()


def prepare(binary, snapshot, project=ROOT, command=local_command):
    project = project.resolve(strict=True)
    if any(os.environ.get(key) for key in ('LD_PRELOAD', 'LD_LIBRARY_PATH')):
        raise ValueError('system_license_loader_override')
    binary, snapshot = (scoped_input(project, path) for path in (binary, snapshot))
    collector = project / 'scripts/collect_system_runtime.py'
    if collector.resolve(strict=True) != collector:
        raise ValueError('system_license_collector_link')
    collector_bytes = read_regular(collector)
    packager_bytes = read_regular(Path(__file__))
    snapshot_bytes = read_regular(snapshot, 4 * 1024 * 1024)
    value = json.loads(snapshot_bytes)
    binary_sha = file_sha(binary)
    validate_snapshot(value, binary_sha, digest(collector_bytes))
    files = {'runtime-snapshot.json': snapshot_bytes}
    packages, package_files, raw = [], {}, {}
    total = len(snapshot_bytes)
    read_bytes = len(snapshot_bytes)

    def observed(body):
        nonlocal read_bytes
        read_bytes += len(body)
        if read_bytes > 2 * MAX_TOTAL:
            raise ValueError('system_license_read_budget')
        return body

    def query(arguments):
        return observed(command(arguments))

    def add(name, body):
        nonlocal total
        if name not in files:
            total += len(body)
            if len(files) >= MAX_MEMBERS - 2 or total > MAX_TOTAL - 4 * 1024 * 1024:
                raise ValueError('system_license_capture_budget')
            files[name] = body
        return {'path': name, 'bytes': len(body), 'sha256': digest(body)}

    for package in sorted(value['packages'], key=lambda row: row['name']):
        name = package['name']
        if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9@._+\-]*', name):
            raise ValueError('system_license_package_name')
        info = query(['/usr/bin/pacman', '-Qi', '--', name])
        listing = query(['/usr/bin/pacman', '-Qlq', '--', name])
        parsed = package_info(info.decode('utf-8'), name)
        if parsed['version'] != package['version'] or parsed['license_declaration'] != package['license_declaration'] \
                or digest(info) != package['metadata_sha256'] or digest(listing) != package['file_list_sha256']:
            raise ValueError('system_license_package_changed:' + name)
        listed = set(listing.decode('utf-8').splitlines())
        raw[name] = (info, listing)
        package_files[name] = listed
        row = {key: package[key] for key in ('name', 'version', 'license_declaration', 'license_path_gaps')}
        # 原始-Qi含安装时间／反向依赖等本机状态，只在本地核对，不带入交付材料。
        public_metadata = (json.dumps({**parsed, 'source_metadata_sha256': digest(info)},
                                      sort_keys=True, ensure_ascii=False, indent=2) + '\n').encode()
        row['metadata'] = add('metadata/' + digest(public_metadata) + '.json', public_metadata)
        row['file_list'] = add('file-lists/' + digest(listing) + '.txt', listing)
        row['documents'] = []
        for entry in package['license_files']:
            body = observed(read_license(entry, listed))
            archived = add('licenses/' + digest(body) + '.txt', body)
            row['documents'].append({**entry, 'archive': archived})
        packages.append(row)
    for library in value['libraries']:
        verify_library(library, package_files)
    # 捕获结束再核对包和原件，变更时不发布半份归档，也不刷新旧证据。
    for package in value['packages']:
        name = package['name']
        if raw[name] != (query(['/usr/bin/pacman', '-Qi', '--', name]), query(['/usr/bin/pacman', '-Qlq', '--', name])):
            raise ValueError('system_license_package_changed_during_capture')
        for entry in package['license_files']:
            if observed(read_license(entry, package_files[name])) != files['licenses/' + entry['sha256'] + '.txt']:
                raise ValueError('system_license_text_changed_during_capture')
    for library in value['libraries']:
        verify_library(library, package_files)
    if file_sha(binary) != binary_sha or read_regular(snapshot, 4 * 1024 * 1024) != snapshot_bytes \
            or read_regular(collector) != collector_bytes or read_regular(Path(__file__)) != packager_bytes:
        raise ValueError('system_license_inputs_changed')
    limitations = [
        '仅绑定所给普通程序及既有Linux加载器快照；不是当前新程序、实际映射或跨平台验收。',
        '只收录该包列出的许可原件；缺项和声明原样保留，不代入共享许可或推断双许可选择。',
        '包元数据只含包名、版本、许可声明及原始元数据摘要，不含安装时间、反向依赖或可选依赖安装状态。',
        '不含系统库二进制、插件、WebKit子进程、完整源码提供或发行许可结论。',
        '不联网、安装、升级、执行目标程序或修改宿主；应用自有版权决定不变。',
    ]
    manifest = {'schema_version': 2, 'binary_sha256': binary_sha,
                'runtime_snapshot_sha256': digest(snapshot_bytes), 'collector_sha256': digest(collector_bytes),
                'snapshot_captured_at': value['captured_at'], 'packages': packages,
                'summary': {**value['summary'], 'unique_license_texts': sum(name.startswith('licenses/') for name in files),
                            'license_bytes_before_deduplication': sum(entry['bytes'] for p in value['packages'] for entry in p['license_files'])},
                'limitations': limitations}
    files['LICENSES.json'] = (json.dumps(manifest, ensure_ascii=False, sort_keys=True, indent=2) + '\n').encode()
    files['README.txt'] = ('本机运行库许可原件离线补充\n\n' + '\n'.join(limitations) + '\n').encode()
    packed = archive_bytes(files)
    return packed, {'schema_version': 2, 'manifest': manifest, 'payload_files': len(files), 'packager_sha256': digest(packager_bytes),
                    'archive': {'file': 'system-license-texts.tar.gz', 'bytes': len(packed), 'sha256': digest(packed)}}


def package(binary, snapshot, output, project=ROOT, command=local_command):
    project = project.resolve(strict=True)
    output = output.absolute()
    parent = project / '.tools/runtime'
    if output.parent != parent or parent.resolve(strict=True) != parent or output.exists() or output.is_symlink() \
            or not re.fullmatch(r'system-license-texts-[A-Za-z0-9._-]+', output.name):
        raise ValueError('new_system_license_output_required')
    packed, report = prepare(binary, snapshot, project, command)
    output.mkdir(mode=0o700)
    with (output / report['archive']['file']).open('xb') as stream:
        stream.write(packed)
    report['checked_at'] = datetime.datetime.now(datetime.timezone.utc).isoformat()
    with (output / 'report.json').open('x') as stream:
        json.dump(report, stream, ensure_ascii=False, indent=2)
        stream.write('\n')
    return report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--snapshot', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = package(args.binary, args.snapshot, args.output)
    print(json.dumps({'archive': result['archive'], 'summary': result['manifest']['summary']}, ensure_ascii=False))
