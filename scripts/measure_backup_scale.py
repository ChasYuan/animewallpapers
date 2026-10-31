"""生成JPEG注释填充夹具，验证32/128MiB图片备份、演练与持久副本；非复杂像素或掉电验收。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import math
import os
from pathlib import Path
import re
import shutil
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop
from measure_performance import sample_tree, summarize_frames

APP = 'io.github.ChasYuan.animewallpaper'
PROTOCOL = 'ANIMEWALLPAPER_BACKUP_SCALE_V1'
FILE_BYTES = 16 * 1024 * 1024
RUNTIME = Path(__file__).resolve().parents[1] / '.tools/runtime'
SOURCES = ('scripts/measure_backup_scale.py', 'scripts/webview-backup-scale.js',
           'src-tauri/examples/backup_scale_probe.rs', 'src-tauri/src/lib.rs',
           'src-tauri/src/storage/snapshots/files.rs', 'src-tauri/src/storage/snapshots/profiles.rs',
           'src-tauri/src/storage/snapshots.rs', 'src-tauri/src/storage/download_tasks.rs',
           'src-tauri/src/downloads.rs', 'src-tauri/src/providers/sample.rs',
           'src/lib/DatabaseSnapshots.svelte', 'src/lib/snapshots.ts', 'src-tauri/Cargo.lock',
           'scripts/measure_performance.py', 'scripts/check_desktop.py')


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def artifact(path, markers):
    if not path.stat().st_size:
        raise ValueError('backup_scale_artifact_required')
    with path.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker.encode()) < 0 for marker in markers):
            raise ValueError('backup_scale_artifact_required')


def dedicated_output(output, runtime=RUNTIME):
    output = output.resolve()
    if output.parent != runtime.resolve() or not output.name.startswith('backup-scale-') or output.exists():
        raise ValueError('new_dedicated_backup_scale_output_required')
    return output


def valid_seed(seed, count):
    return (type(count) is int and count in (2, 8) and isinstance(seed, dict)
            and set(seed) == {'protocol', 'count', 'bytesPerFile', 'totalBytes', 'sha256', 'width', 'height'}
            and seed['protocol'] == PROTOCOL
            and all(type(seed[k]) is int for k in ('count', 'bytesPerFile', 'totalBytes', 'width', 'height'))
            and seed['count'] == count and seed['bytesPerFile'] == FILE_BYTES
            and seed['totalBytes'] == count * FILE_BYTES and (seed['width'], seed['height']) == (32, 24)
            and isinstance(seed['sha256'], str) and re.fullmatch('[0-9a-f]{64}', seed['sha256']) is not None)


def valid_receipt(receipt, count):
    if not isinstance(receipt, dict) or receipt.get('passed') is not True or receipt.get('stage') != 'backup-scale-complete' \
            or type(receipt.get('posts')) is not int or receipt['posts'] != count:
        return False
    metrics = receipt.get('snapshots')
    if not isinstance(metrics, dict):
        return False
    frames, operations = metrics.get('framesMs'), metrics.get('operations')
    if not isinstance(frames, list) or not 2 <= len(frames) <= 8192 or not isinstance(operations, list) or len(operations) != 5:
        return False
    number = lambda value: type(value) in (int, float) and math.isfinite(value) and value >= 0
    if any(not number(x) for x in frames) or any(a >= b for a, b in zip(frames, frames[1:])):
        return False
    for operation, name in zip(operations, ['backup','verify-backup','restore','restore','verify-backup']):
        if not isinstance(operation, dict) or set(operation) != {'name','startedMs','finishedMs'} or operation['name'] != name \
                or not number(operation['startedMs']) or not number(operation['finishedMs']) \
                or not frames[0] <= operation['startedMs'] <= operation['finishedMs'] <= frames[-1] \
                or operation['finishedMs'] - operation['startedMs'] > 60000:
            return False
    return all(a['finishedMs'] <= b['startedMs'] for a, b in zip(operations, operations[1:]))


def rows(path):
    with closing(sqlite3.connect(path.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        if db.execute('PRAGMA quick_check').fetchone()[0] != 'ok' or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('backup_scale_database_invalid')
        return [dict(r) for r in db.execute('SELECT task_id,site,post_id,variant,format,state,expected_bytes,committed_bytes,sha256,width,height,destination,needs_verification FROM downloads ORDER BY task_id')]


def audit(output, seed):
    data = output / 'data' / APP
    source = rows(data / 'wallpaper.sqlite3')
    snapshots = list((data / 'database-snapshots').glob('snapshot-*'))
    profiles = list((data / 'recovery-profiles').glob('recovered-*'))
    if len(source) != seed['count'] or len(snapshots) != 1 or len(profiles) != 1:
        raise ValueError('backup_scale_count_mismatch')
    snapshot, profile = snapshots[0], profiles[0]
    snapshot_receipt = json.loads((snapshot / 'receipt.json').read_text())
    receipt = json.loads((profile / 'receipt.json').read_text())
    copied_db = profile / 'data' / APP / 'wallpaper.sqlite3'
    snapshot_sha = sha(snapshot / 'database.sqlite3')
    if snapshot_receipt['sha256'] != snapshot_sha or receipt['sourceSha256'] != snapshot_sha \
            or receipt['databaseSha256'] != sha(copied_db) or receipt['sourceId'] != snapshot.name \
            or receipt['restoredCount'] != seed['count'] or receipt['omittedCount'] != 0 \
            or receipt['imageBytes'] != seed['totalBytes'] or receipt.get('includeImages', True) is not True \
            or receipt['sessionsRevoked'] is not True or receipt['workPaused'] is not True:
        raise ValueError('backup_scale_receipt_mismatch')
    restored = rows(copied_db)
    if len(restored) != len(source) or list((data / 'database-snapshots').glob('.rehearsal-files-*')):
        raise ValueError('backup_scale_restore_count_or_cleanup')
    physical = set()
    for index, (a, b) in enumerate(zip(source, restored), 1):
        for key in a.keys() - {'destination', 'needs_verification'}:
            if a[key] != b[key]:
                raise ValueError('backup_scale_business_changed')
        if a['task_id'] != index or a['post_id'] != index or a['state'] != 'completed' \
                or a['variant'] != 'original' or a['format'] != 'jpeg' or a['expected_bytes'] != FILE_BYTES \
                or a['committed_bytes'] != FILE_BYTES or a['sha256'] != seed['sha256'] \
                or a['needs_verification'] != 0 or b['needs_verification'] != 1:
            raise ValueError('backup_scale_task_mismatch')
        for path, boundary in [(Path(a['destination']), data / 'saved-previews'),
                               (snapshot / 'preview-backup' / f'task-{index}.jpg', snapshot / 'preview-backup'),
                               (Path(b['destination']), profile)]:
            stat = path.lstat()
            if path.is_symlink() or not path.is_file() or not path.resolve().is_relative_to(boundary.resolve()) \
                    or stat.st_size != FILE_BYTES or stat.st_nlink != 1 or sha(path) != seed['sha256']:
                raise ValueError('backup_scale_file_changed')
            physical.add((stat.st_dev, stat.st_ino))
    if len(physical) != len(source) * 3:
        raise ValueError('backup_scale_files_not_independent')
    return {'passed': True, 'source_count': len(source), 'backup_count': len(source),
            'persistent_copy_count': len(restored), 'total_bytes_each': seed['totalBytes'],
            'independent_inodes': len(physical), 'integrity': 'ok', 'foreign_keys': 'ok'}


def run(binary, probe, output, count, refresh_hz):
    if type(count) is not int or count not in (2, 8):
        raise ValueError('backup_scale_count_required')
    if type(refresh_hz) not in (int, float) or not math.isfinite(refresh_hz) or not 1 <= refresh_hz <= 1000:
        raise ValueError('backup_scale_refresh_required')
    output = dedicated_output(output)
    binary, probe = binary.resolve(strict=True), probe.resolve(strict=True)
    app_markers = ('M0_SMOKE_START', 'ANIMEWALLPAPER_BACKUP_SCALE_UI_V1')
    artifact(binary, app_markers); artifact(probe, (PROTOCOL,))
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700)
    fixed, generator = output / 'anime-wallpaper-smoke', output / 'fixture-probe'
    shutil.copy2(binary, fixed); shutil.copy2(probe, generator)
    artifact(fixed, app_markers); artifact(generator, (PROTOCOL,))
    sources = {}
    for name in SOURCES:
        target = output / 'sources' / name; target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(name, target); sources[name] = sha(target)
    prepared = subprocess.run([str(generator), str(output), str(count)], capture_output=True, timeout=30, check=True)
    seed = json.loads(prepared.stdout)
    if not valid_seed(seed, count):
        raise ValueError('backup_scale_seed_invalid')
    env = os.environ.copy()
    env.update(GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1', ANIMEWALLPAPER_SMOKE='backup-scale', ANIMEWALLPAPER_BACKUP_SCALE_COUNT=str(count))
    for key, name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output / name).mkdir(exist_ok=name == 'data'); env[key] = str(output / name)
    samples, known = [], set()
    with (output / 'webview.log').open('w') as log:
        process = subprocess.Popen([str(fixed)], env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        began = time.monotonic()
        try:
            while process.poll() is None and time.monotonic() - began < 150:
                stats, pss = sample_tree(process.pid, known)
                samples.append({'atMs':(time.monotonic()-began)*1000, 'pssBytes':pss, 'processes':len(stats)})
                time.sleep(.2)
            timeout = process.poll() is None
        finally:
            try: os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError: pass
            try: process.wait(timeout=3)
            except subprocess.TimeoutExpired: os.killpg(process.pid, signal.SIGKILL); process.wait()
    receipts = [json.loads(line.removeprefix('M0_SMOKE ')) for line in (output / 'webview.log').read_text().splitlines() if line.startswith('M0_SMOKE ')]
    receipt = receipts[0] if len(receipts) == 1 else None
    report = {'passed':False, 'scope':__doc__, 'desktop':desktop, 'seed':seed, 'source_sha256':sources,
              'binary_sha256':sha(fixed), 'probe_sha256':sha(generator), 'exit_code':process.returncode, 'timed_out':timeout,
              'declared_refresh_hz':refresh_hz, 'receipt':receipt}
    try: report['audit'] = audit(output, seed)
    except (ValueError, OSError, KeyError, sqlite3.Error) as error: report['audit'] = {'passed':False, 'error_type':type(error).__name__}
    if receipt and receipt.get('snapshots', {}).get('framesMs'):
        report['frames'] = summarize_frames(receipt['snapshots']['framesMs'], refresh_hz)
    values = [x['pssBytes'] for x in samples if x['pssBytes'] is not None]
    report['resources'] = {'samples':len(samples), 'missing_pss':len(samples)-len(values), 'peak_pss_bytes':max(values, default=None)}
    report['sources_unchanged'] = all(sha(Path(name)) == value for name, value in sources.items())
    report['passed'] = (not timeout and process.returncode == 0 and valid_receipt(receipt, count)
                        and report['audit']['passed'] and report['sources_unchanged'])
    (output / 'resources.json').write_text(json.dumps(samples, indent=2)+'\n')
    (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2)+'\n')
    print(json.dumps({k:report[k] for k in ('passed','seed','exit_code','timed_out','audit','resources')}, ensure_ascii=False))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--probe', type=Path, default=Path('.tools/target/release/examples/backup_scale_probe'))
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--count', type=int, choices=(2,8), required=True)
    parser.add_argument('--refresh-hz', type=float, required=True)
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.probe, args.output, args.count, args.refresh_hz))
