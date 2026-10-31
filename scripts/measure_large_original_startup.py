"""仅复制已验证的较大JPEG夹具，验证实际恢复窗口及普通旧版往返。"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import time

from check_desktop import require_unlocked_desktop
from measure_instance import stop, wait_ready
from measure_large_original_backup import APP, audit, sha
from measure_recovery_selection import inventory, launch


def rows(database):
    with closing(sqlite3.connect(database.as_uri() + '?mode=ro', uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchone() != ('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('invalid_startup_database')
        return db.execute('SELECT task_id,site,post_id,variant,format,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification,error_code FROM downloads ORDER BY task_id').fetchall()


def validate_records(database, expected, verified):
    actual = rows(database)
    if len(actual) != 2:
        raise ValueError('changed_record_count')
    for row, before in zip(actual, expected):
        if row[:6] != before[:6] or row[7:12] != before[7:12]:
            raise ValueError('changed_download_identity')
        image = Path(row[5])
        if image.parent != database.parent / 'saved-previews' or image.is_symlink() or sha(image) != row[9] or image.stat().st_size != row[7]:
            raise ValueError('changed_download_image')
        if verified and (row[6] != 'completed' or row[12] != 0 or row[13] is not None):
            raise ValueError('download_not_verified')
    return actual


def business_state(database):
    with closing(sqlite3.connect(database.as_uri() + '?mode=ro', uri=True)) as db:
        tables = ('local_favorites', 'search_history', 'view_history', 'saved_searches', 'account_mirror', 'sync_operations')
        # 正常启动会将当前查询重新置顶，改变历史ID；只对该表按完整查询语义比较。
        # 其他业务行保持精确，下载修订／核验时间允许正常改变，另按身份与正文审计。
        result = {table: sorted(db.execute('SELECT spec FROM search_history' if table == 'search_history' else 'SELECT * FROM ' + table).fetchall(), key=repr) for table in tables}
        if db.execute('SELECT count(*) FROM download_directory_permission').fetchone() != (0,) or db.execute('SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL').fetchone() != (0,):
            raise ValueError('restored_authority_not_revoked')
        return result


def ordinary(binary, output, root, label, expected, verified):
    require_unlocked_desktop()
    env = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
    env.pop('ANIMEWALLPAPER_SMOKE', None)
    for key, name in [('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')]:
        env[key] = str(root / name)
    database = root / 'data' / APP / 'wallpaper.sqlite3'
    with (output / (label + '.log')).open('x+') as log:
        process = subprocess.Popen([str(binary)], env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            wait_ready(process, log, native=True)
            # 两条记录按生产250ms顺序核验；旧版可能保留待核验，记录实际结果。
            until = time.monotonic() + 8
            while time.monotonic() < until:
                actual = validate_records(database, expected, False)
                if all(row[12] == 0 for row in actual):
                    break
                time.sleep(.25)
            validate_records(database, expected, verified)
            if not verified and any(row[6] != 'paused' or row[12] != 1 or row[13] != 'download_integrity' for row in actual):
                raise ValueError('old_8mib_rejection_not_observed')
            return {'passed': True, 'own_pid_window_ready': True, 'records': [dict(task_id=r[0], state=r[6], needs_verification=r[12], error_code=r[13]) for r in actual]}
        finally:
            stop(process)


def run(fixture, smoke, old, current, output):
    runtime = Path('.tools/runtime').resolve(strict=True)
    fixture = fixture.resolve(strict=True)
    output = output.resolve()
    if fixture.parent != runtime or not fixture.name.startswith('original-large-download-ui-') or output.parent != runtime or not output.name.startswith('original-large-startup-'):
        raise ValueError('dedicated_startup_fixture_required')
    audit(fixture)
    original = inventory(fixture / 'data')
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700, exist_ok=False)
    result = {'passed': False, 'desktop': desktop, 'phases': [], 'scope': 'copied public fixture only; synthetic DOM and own-PID native window; no physical input or final-pixel claim'}
    try:
        binaries = {}
        for name, source in [('smoke', smoke), ('old', old), ('current', current)]:
            target = output / ('anime-wallpaper-' + name)
            shutil.copy2(source.resolve(strict=True), target)
            binaries[name] = target
        result['binary_sha256'] = {key: sha(value) for key, value in binaries.items()}
        source_names = ('scripts/measure_large_original_startup.py', 'scripts/webview-recovery-profile-smoke.js', 'src-tauri/src/storage/snapshots/profiles.rs', 'src-tauri/src/lib.rs')
        result['source_sha256'] = {}
        for name in source_names:
            target = output / 'sources' / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(name, target)
            result['source_sha256'][name] = sha(target)
        for name in ('data', 'cache', 'config'):
            (output / name).mkdir(mode=0o700)
        source = fixture / 'data' / APP
        root = output / 'data' / APP
        root.mkdir(mode=0o700)
        shutil.copytree(source / 'saved-previews', root / 'saved-previews')
        shutil.copytree(source / 'database-snapshots', root / 'database-snapshots')
        database = root / 'wallpaper.sqlite3'
        with closing(sqlite3.connect((source / 'wallpaper.sqlite3').as_uri() + '?mode=ro', uri=True)) as incoming, closing(sqlite3.connect(database)) as target:
            incoming.backup(target)
            with target:
                for task_id, destination in target.execute('SELECT task_id,destination FROM downloads').fetchall():
                    target.execute('UPDATE downloads SET destination=?,needs_verification=1 WHERE task_id=?', (str(root / 'saved-previews' / Path(destination).name), task_id))
        database.chmod(0o600)
        env = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
        for key, name in [('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')]:
            env[key] = str(output / name)
        for mode in ('create', 'launch', 'relaunch'):
            phase = launch(binaries['smoke'], output, env, 'recovery-profile-downloads-' + mode)
            result['phases'].append(phase)
            if not phase['passed']:
                raise ValueError('profile_phase_failed')
        profiles = list((root / 'recovery-profiles').iterdir())
        if len(profiles) != 1:
            raise ValueError('unexpected_profiles')
        profile = profiles[0]
        restored = profile / 'data' / APP / 'wallpaper.sqlite3'
        expected = rows(restored)
        original_business = business_state(restored)
        validate_records(restored, expected, True)
        for name in ('launch-smoke.log', 'relaunch-smoke.log'):
            reports = [json.loads(line.removeprefix('M0_SMOKE ')) for line in (profile / name).read_text().splitlines() if line.startswith('M0_SMOKE ')]
            if len(reports) != 1 or reports[0].get('posts') != 2 or reports[0].get('passed') is not True or reports[0].get('connection') != 'recovered-profile-actual-application-startup':
                raise ValueError('unconfirmed_large_profile_startup')
        if not (profile / 'activation.receipt').is_file():
            raise ValueError('profile_not_activated')
        result['ordinary'] = {}
        for name, verified in [('current', True), ('old', False), ('current', True)]:
            label = name + ('-return' if name in result['ordinary'] else '')
            result['ordinary'][label] = ordinary(binaries[name], output, profile, label, expected, verified)
            if business_state(restored) != original_business:
                raise ValueError('business_records_changed')
        result['business_records_preserved'] = True
        result['image_sha256'] = expected[0][9]
        result['image_bytes'] = expected[0][7]
        result['passed'] = True
    except (ValueError, OSError, RuntimeError, sqlite3.Error, subprocess.SubprocessError) as error:
        result['error'] = {'type': type(error).__name__, 'reason': str(error)}
    finally:
        result['source_unchanged'] = inventory(fixture / 'data') == original
        result['code_unchanged'] = all(sha(Path(name)) == digest for name, digest in result.get('source_sha256', {}).items())
        result['passed'] = result['passed'] and result['source_unchanged'] and result['code_unchanged']
        (output / 'report.json').write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n')
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--smoke', type=Path, required=True)
    parser.add_argument('--old', type=Path, required=True)
    parser.add_argument('--current', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    report = run(args.fixture, args.smoke, args.old, args.current, args.output)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    raise SystemExit(0 if report['passed'] else 1)
