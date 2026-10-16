"""在本批新进程中加载项目内glibc探针；复用原冻结浏览场景，不修改生产分配器。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import sqlite3
from contextlib import closing
from allocator_probe import read_snapshots, summarize_allocator
from measure_performance import run as measure, inspect_workflow_database


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(binary, library, output, duration=60, mode='observe', refresh_hz=160):
    if mode not in ('observe', 'trim') or duration not in (60, 120, 300, 600):
        raise ValueError('unsupported_allocator_experiment')
    if os.environ.get('LD_PRELOAD'):
        raise ValueError('existing_preload_not_modified')
    binary, library, output = binary.resolve(strict=True), library.resolve(strict=True), output.resolve()
    if library.stat().st_size > 2*1024*1024 or (library.parent/'manifest.json').stat().st_size > 65536 or (library.parent/'observer.c').stat().st_size > 65536:
        raise ValueError('allocator_library_budget')
    manifest = json.loads((library.parent / 'manifest.json').read_text())
    if manifest.get('schema_version') != 1 or sha(library) != manifest.get('library_sha256') or sha(library.parent / 'observer.c') != manifest.get('source_sha256') or b'ANIMEWALLPAPER_ALLOCATOR_OBSERVER_V1' not in library.read_bytes():
        raise ValueError('unconfirmed_allocator_library')
    if output.exists():
        raise ValueError('existing_measurement_preserved')
    directory = output.parent / (output.name + '-allocator')
    directory.mkdir(parents=True, exist_ok=False, mode=0o700)
    fixed = directory / 'observer.so'
    shutil.copy2(library, fixed)
    shutil.copy2(library.parent / 'observer.c', directory / 'observer.c')
    shutil.copy2(library.parent / 'manifest.json', directory / 'manifest.json')
    for name in ['measure_allocator.py', 'allocator_probe.py', 'build_allocator_probe.py']:
        shutil.copy2(Path(__file__).parent / name, directory / name)
    quota = directory / '.quota'
    with quota.open('xb') as file:
        file.write(struct.pack('=Q', 0))
    quota.chmod(0o600)
    keys = {'LD_PRELOAD': str(fixed), 'ANIMEWALLPAPER_ALLOCATOR_MODE': mode, 'ANIMEWALLPAPER_ALLOCATOR_ROOT': str(output / 'measured-release'), 'ANIMEWALLPAPER_ALLOCATOR_DIRECTORY': str(directory)}
    old = {key: os.environ.get(key) for key in keys}
    try:
        os.environ.update(keys)
        result = measure(binary, output, refresh_hz, scenario='stability', duration_seconds=duration, instrumentation='light', dom_cohort=True)
    finally:
        for key, value in old.items():
            if value is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = value
    performance = json.loads((output / 'report.json').read_text())
    failure = None
    try:
        records = read_snapshots(directory)
        summary = summarize_allocator(records, performance, duration, mode == 'trim')
    except (OSError, ValueError, KeyError, TypeError):
        summary = {'coverage': False, 'groups': []}
        failure = 'allocator_data_incomplete_or_invalid'
    summary.update(mode=mode, library_sha256=sha(fixed), source_sha256=sha(directory/'observer.c'), pending_files=len(list(directory.glob('*.pending'))), diagnostic_directory=str(directory), sampler_sources={name: sha(directory/name) for name in ['measure_allocator.py', 'allocator_probe.py', 'build_allocator_probe.py']}, performance_passed=result == 0, failure=failure)
    try:
        audit = inspect_workflow_database(output/'runtime', False, False)
        database = output/'runtime/data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3'
        with closing(sqlite3.connect(database.as_uri()+'?mode=ro', uri=True)) as connection:
            counts = {table: connection.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ['account_mirror', 'downloads']}
            counts['active_sessions'] = connection.execute('SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL').fetchone()[0]
        audit.update(counts)
        audit['passed'] = audit['passed'] and all(value == 0 for value in counts.values())
    except (OSError, sqlite3.Error, ValueError):
        audit = {'passed': False, 'reason': 'allocator_database_audit_unavailable'}
    summary['database_audit'] = audit
    summary['passed'] = result == 0 and summary['coverage'] and audit['passed'] and summary['pending_files'] == 0 and summary['library_sha256'] == manifest['library_sha256']
    (output / 'allocator-report.json').write_text(json.dumps(summary, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps({'allocator_coverage': summary['coverage'], 'passed': summary['passed'], 'groups': [{key: group[key] for key in ['role', 'samples', 'coverage', 'early', 'late', 'trim_calls']} for group in summary['groups']]}, ensure_ascii=False))
    return 0 if summary['passed'] else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--library', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--duration-seconds', type=int, default=60)
    parser.add_argument('--mode', choices=('observe', 'trim'), default='observe')
    parser.add_argument('--refresh-hz', type=float, default=160)
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.library, args.output, args.duration_seconds, args.mode, args.refresh_hz))
