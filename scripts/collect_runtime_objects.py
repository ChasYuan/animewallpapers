"""限定普通程序离线启动的可执行ELF映射来源；只读自身进程树，不采集参数或内存正文。"""
import argparse
from contextlib import closing
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import stat
import subprocess
import time

from check_desktop import require_unlocked_desktop
from collect_system_runtime import package_info, sha
from measure_instance import native_window_ready, stop
from package_trial import require_release, running_build_information

PROJECT = Path(__file__).resolve().parents[1]
RUNTIME = PROJECT / '.tools/runtime'
MAX_MAP_BYTES = 8 * 1024 * 1024
SYSTEM_ROOTS = ('/usr/lib', '/usr/lib64', '/lib', '/lib64', '/usr/bin', '/bin')


def namespace_preflight(proc=Path('/proc')):
    """映射与可见文件必须来自相同设备视图；不以inode相同猜测跨挂载等价。"""
    executable = (proc / 'self/exe').resolve(strict=True)
    with (proc / 'self/maps').open('rb') as stream:
        rows, _ = executable_maps(stream.read(MAX_MAP_BYTES + 1))
    matches = [row for row in rows if Path(row['path']) == executable]
    if not matches:
        raise ValueError('runtime_namespace_executable_not_observed')
    info = executable.stat()
    if any(row['device'] != [os.major(info.st_dev), os.minor(info.st_dev)] or row['inode'] != info.st_ino for row in matches):
        raise ValueError('runtime_mapping_namespace_mismatch')


def process_stat(path):
    with path.open('rb') as stream:
        body = stream.read(16385)
    if len(body) > 16384 or b'(' not in body or b')' not in body:
        raise ValueError('process_stat_invalid')
    fields = body[body.rfind(b')') + 2:].split()
    if len(fields) < 20:
        raise ValueError('process_stat_incomplete')
    parent, start = int(fields[1]), int(fields[19])
    if parent < 0 or start <= 0:
        raise ValueError('process_identity_invalid')
    return parent, start


def descendants(pid, start, proc=Path('/proc')):
    identities = {}
    for path in proc.glob('[0-9]*/stat'):
        try:
            identities[int(path.parent.name)] = process_stat(path)
        except (OSError, ValueError):
            continue
    if pid not in identities or identities[pid][1] != start:
        raise ValueError('root_identity_changed')
    selected = {pid}
    while True:
        children = {child for child, (parent, _) in identities.items() if parent in selected}
        if children <= selected:
            break
        selected |= children
        if len(selected) > 128:
            raise ValueError('runtime_process_budget')
    return {child: identities[child][1] for child in selected}


def executable_maps(body):
    """只输出可执行文件映射的设备／inode与路径；匿名、已删和非执行映射只计数。"""
    if len(body) > MAX_MAP_BYTES:
        raise ValueError('runtime_map_byte_budget')
    rows = []
    excluded = {'non_executable': 0, 'anonymous': 0, 'deleted': 0, 'unsupported_path': 0}
    previous = 0
    for line in body.splitlines():
        match = re.fullmatch(rb'([0-9a-f]+)-([0-9a-f]+) ([r-][w-][x-][ps]) [0-9a-f]+ ([0-9a-f]+):([0-9a-f]+) ([0-9]+)(?: +(.*))?', line)
        if not match:
            raise ValueError('runtime_map_invalid')
        begin, end = int(match[1], 16), int(match[2], 16)
        if begin < previous or end <= begin:
            raise ValueError('runtime_map_order')
        previous = end
        if b'x' not in match[3]:
            excluded['non_executable'] += 1
            continue
        name = match[7] or b''
        if not name.startswith(b'/') or int(match[6]) == 0:
            excluded['anonymous'] += 1
            continue
        if name.endswith(b' (deleted)'):
            excluded['deleted'] += 1
            continue
        try:
            name = name.decode('utf-8', errors='strict')
        except UnicodeError:
            excluded['unsupported_path'] += 1
            continue
        if '\\' in name or any(ord(char) < 32 for char in name) or '..' in Path(name).parts:
            excluded['unsupported_path'] += 1
            continue
        rows.append({'path': name, 'device': [int(match[4], 16), int(match[5], 16)], 'inode': int(match[6])})
        if len(rows) > 1024:
            raise ValueError('runtime_map_count_budget')
    if not body.strip():
        raise ValueError('runtime_map_empty')
    return rows, excluded


def bound_object(row, app, roots=SYSTEM_ROOTS):
    path = Path(row['path'])
    # 根外名称不输出，也不跟随到用户文件；只允许固定普通副本和系统安装目录。
    if path != app and not any(path.is_relative_to(root) for root in roots):
        return None
    resolved = path.resolve(strict=True)
    if resolved != app and not any(resolved.is_relative_to(Path(root).resolve()) for root in roots):
        return None
    descriptor = os.open(resolved, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
    with os.fdopen(descriptor, 'rb') as stream:
        before = os.fstat(stream.fileno())
        if not stat.S_ISREG(before.st_mode) or not 0 < before.st_size <= 512 * 1024 * 1024:
            raise ValueError('runtime_object_type_or_size')
        if [os.major(before.st_dev), os.minor(before.st_dev)] != row['device'] or before.st_ino != row['inode']:
            raise ValueError('runtime_object_mapping_changed')
        header = stream.read(64)
        if not header.startswith(b'\x7fELF'):
            return None
        if len(header) != 64 or header[4:7] != b'\x02\x01\x01' or int.from_bytes(header[16:18], 'little') not in (2, 3) or int.from_bytes(header[18:20], 'little') != 62:
            raise ValueError('runtime_elf_header_invalid')
        stream.seek(0)
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        after = os.fstat(stream.fileno())
    identity = lambda info: (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns)
    if identity(before) != identity(after) or identity(path.stat()) != identity(before):
        raise ValueError('runtime_object_changed_during_read')
    return {'path': str(path), 'resolved': str(resolved), 'bytes': before.st_size, 'sha256': digest,
            'kind': 'application' if resolved == app else 'system', 'device': row['device'], 'inode': row['inode']}


def snapshot(pid, start, app, proc=Path('/proc')):
    directory = proc / str(pid)
    if process_stat(directory / 'stat')[1] != start:
        raise ValueError('process_identity_changed')
    executable = (directory / 'exe').resolve(strict=True)
    if executable != app and not any(executable.is_relative_to(root) for root in SYSTEM_ROOTS):
        raise ValueError('unexpected_child_executable')
    with (directory / 'maps').open('rb') as stream:
        rows, excluded = executable_maps(stream.read(MAX_MAP_BYTES + 1))
    if process_stat(directory / 'stat')[1] != start or (directory / 'exe').resolve(strict=True) != executable:
        raise ValueError('process_changed_during_snapshot')
    # 不保留地址、完整maps、命令行、环境或根外文件名。
    return executable, rows, excluded


def audit_database(output):
    databases = list((output / 'data').glob('*/wallpaper.sqlite3'))
    if len(databases) != 1:
        raise ValueError('runtime_database_count')
    with closing(sqlite3.connect(databases[0].as_uri() + '?mode=ro', uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('runtime_database_invalid')
        counts = {name: db.execute('SELECT count(*) FROM ' + name).fetchone()[0] for name in
                  ('local_favorites', 'view_history', 'downloads', 'account_mirror', 'sync_operations')}
        if any(counts.values()):
            raise ValueError('runtime_unexpected_business_write')
    return {'integrity': 'ok', 'foreign_key_errors': 0, 'business_counts': counts}


def collect(binary, output):
    binary = binary.resolve(strict=True)
    output = output.absolute()
    if output.parent != RUNTIME or output.parent.resolve() != RUNTIME or not output.name.startswith('runtime-objects-') or output.exists():
        raise ValueError('new_dedicated_runtime_objects_output_required')
    if not binary.is_relative_to(PROJECT / '.tools'):
        raise ValueError('project_ordinary_binary_required')
    require_release(binary)
    if any(os.environ.get(key) for key in ('LD_PRELOAD', 'LD_LIBRARY_PATH', 'ANIMEWALLPAPER_SMOKE')):
        raise ValueError('runtime_override_present')
    namespace_preflight()
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700)
    app = output / 'animewallpapers'
    shutil.copy2(binary, app)
    version = json.loads((PROJECT / 'package.json').read_text())['version']
    identity = running_build_information(app, version)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key, name in (('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')):
        path = output / name
        path.mkdir()
        environment[key] = str(path)
    report = {'schema_version': 1, 'captured_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
              'passed': False, 'desktop': desktop, 'binary_sha256': identity['sha256'],
              'collector_sha256': sha(Path(__file__)), 'scenario': 'ordinary-offline-startup-10-seconds',
              'objects': [], 'processes': [], 'gaps': []}
    objects = {}
    processes = {}
    process = None
    try:
        with (output / 'application.log').open('w') as log:
            process = subprocess.Popen([str(app)], cwd=PROJECT, env=environment, stdout=log,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            start = process_stat(Path('/proc') / str(process.pid) / 'stat')[1]
            until = time.monotonic() + 25
            while not native_window_ready(process.pid):
                if process.poll() is not None or time.monotonic() > until:
                    raise ValueError('runtime_native_window_not_ready')
                time.sleep(.1)
            for index in range(10):
                if process.poll() is not None:
                    raise ValueError('runtime_root_exited')
                if (Path('/proc') / str(process.pid) / 'exe').resolve(strict=True) != app:
                    raise ValueError('runtime_root_executable_changed')
                for pid, ticks in descendants(process.pid, start).items():
                    try:
                        executable, rows, excluded = snapshot(pid, ticks, app)
                        executable_name = 'application' if executable == app else str(executable)
                        record = processes.setdefault((pid, ticks, executable_name), {'pid': pid, 'start_ticks': ticks,
                            'executable': executable_name, 'samples': 0, 'first_sample_excluded': excluded})
                        record['samples'] += 1
                        if excluded['deleted'] or excluded['unsupported_path']:
                            raise ValueError('runtime_executable_map_not_attributable')
                        for row in rows:
                            key = (row['path'], *row['device'], row['inode'])
                            if key not in objects:
                                value = bound_object(row, app)
                                if value is None:
                                    raise ValueError('runtime_executable_file_outside_scope')
                                value['path'] = 'application' if value['kind'] == 'application' else value['path']
                                value['resolved'] = 'application' if value['kind'] == 'application' else value['resolved']
                                objects[key] = {**value, 'processes': []}
                            observer = {'pid': pid, 'start_ticks': ticks, 'executable': executable_name}
                            if observer not in objects[key]['processes']:
                                objects[key]['processes'].append(observer)
                    except (OSError, ValueError) as error:
                        report['gaps'].append({'sample': index, 'pid': pid, 'reason': str(error) if isinstance(error, ValueError) else type(error).__name__})
                if len(objects) > 512 or sum(row['bytes'] for row in objects.values()) > 4 * 1024 ** 3:
                    raise ValueError('runtime_object_total_budget')
                time.sleep(1)
        stop(process)
        report['audit'] = audit_database(output)
        report['objects'] = sorted(objects.values(), key=lambda row: row['path'])
        report['processes'] = list(processes.values())
        # 包来源只从系统路径查询，不执行映射中的程序或脚本。
        packages = {}
        for row in report['objects']:
            if row['kind'] == 'application':
                row['owners'] = []
                continue
            result = subprocess.run(['/usr/bin/pacman', '-Qqo', '--', row['resolved']],
                env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, capture_output=True, text=True, timeout=10)
            names = result.stdout.splitlines() if result.returncode == 0 else []
            if len(names) > 16 or any(not re.fullmatch(r'[A-Za-z0-9@._+\-]+', name) for name in names):
                raise ValueError('runtime_package_owners_invalid')
            row['owners'] = sorted(set(names))
            if not names:
                report['gaps'].append({'reason': 'system_object_owner_unavailable', 'path': row['resolved']})
            for name in names:
                if name in packages:
                    continue
                result = subprocess.run(['/usr/bin/pacman', '-Qi', '--', name],
                    env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, capture_output=True, text=True, timeout=10, check=True)
                if len(result.stdout.encode()) > 1024 * 1024:
                    raise ValueError('runtime_package_metadata_budget')
                packages[name] = {**package_info(result.stdout, name), 'metadata_sha256': hashlib.sha256(result.stdout.encode()).hexdigest()}
        report['packages'] = sorted(packages.values(), key=lambda row: row['name'])
        for row in report['objects']:
            path = str(app) if row['kind'] == 'application' else row['path']
            current = bound_object({**row, 'path': path}, app)
            if current is None or current['sha256'] != row['sha256']:
                raise ValueError('runtime_object_changed_after_observation')
        for name, record in packages.items():
            result = subprocess.run(['/usr/bin/pacman', '-Qi', '--', name],
                env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, capture_output=True, text=True, timeout=10, check=True)
            if hashlib.sha256(result.stdout.encode()).hexdigest() != record['metadata_sha256']:
                raise ValueError('runtime_package_metadata_changed')
        webview = any(Path(row['executable']).name == 'WebKitWebProcess' for row in processes.values())
        report['passed'] = not report['gaps'] and bool(objects) and webview and sha(app) == identity['sha256']
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report['failure'] = str(error) if isinstance(error, ValueError) else type(error).__name__
    finally:
        if process is not None:
            stop(process)
        report['limitations'] = [
            'Only executable ELF mappings observed at ten one-second samples during one ordinary offline startup; not exhaustive dlopen, codec, font or GPU coverage.',
            'Mapped device/inode and bounded on-disk bytes are matched, not memory content; updates or inaccessible processes remain gaps.',
            'No physical input, source network/authentication or production write; no performance or daily-use acceptance claim.',
            'System package declarations and file hashes do not establish license completeness or redistribution permission; nothing installed or changed on host.',
        ]
        (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    return report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = collect(args.binary, args.output)
    print(json.dumps({key: result.get(key) for key in ('passed', 'failure', 'gaps')}, ensure_ascii=False))
    raise SystemExit(0 if result['passed'] else 1)
