"""在专属XDG中验证恢复选择启动路由；只使用已保存的公开图片备份，不访问源站。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
from check_desktop import require_unlocked_desktop

APP = 'io.github.ChasYuan.animewallpaper'
PROTOCOL = b'ANIMEWALLPAPER_RECOVERY_SELECTION_SMOKE_V4'


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require_binary(path):
    with path.open('rb') as source:
        if not os.fstat(source.fileno()).st_size:
            raise ValueError('selection_smoke_binary_required')
        with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as body:
            if body.find(PROTOCOL) < 0 or body.find(b'M0_SMOKE_START') < 0:
                raise ValueError('selection_smoke_binary_required')


def inventory(root):
    result = {}
    for path in root.rglob('*'):
        if path.is_symlink():
            raise ValueError('linked_selection_fixture')
        if path.is_file():
            result[str(path.relative_to(root))] = digest(path)
    return result


def validate_fixture(fixture):
    original = inventory(fixture)
    manifest = json.loads((fixture / 'receipt.json').read_text())
    backup = json.loads((fixture / 'preview-backup/receipt.json').read_text())
    if digest(fixture / 'database.sqlite3') != manifest['sha256'] or backup['databaseSha256'] != manifest['sha256'] \
            or len(backup['entries']) != 1 or backup['omittedCount'] != 0:
        raise ValueError('unverified_selection_fixture')
    item = backup['entries'][0]
    if item['taskId'] != 1 or digest(fixture / 'preview-backup/task-1.jpg') != item['sha256']:
        raise ValueError('unverified_selection_image')
    return original, manifest, item


def check_database(path, rating, needs_verification=0):
    if path.is_symlink() or not path.is_file():
        raise ValueError('selection_database_path')
    with closing(sqlite3.connect(path.as_uri() + '?mode=ro', uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchone() != ('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('selection_database_invalid')
        if connection.execute('SELECT rating FROM settings').fetchone() != (rating,):
            raise ValueError('selection_database_rating')
        if connection.execute('SELECT count(*) FROM download_directory_permission').fetchone() != (0,):
            raise ValueError('selection_directory_permission')
        rows = connection.execute('SELECT task_id,destination,state,sha256,needs_verification FROM downloads').fetchall()
    if len(rows) != 1 or rows[0][0] != 1 or rows[0][2] != 'completed' or rows[0][4] != needs_verification:
        raise ValueError('selection_download_state')
    image = Path(rows[0][1])
    if image.parent != path.parent / 'saved-previews' or image.is_symlink() or digest(image) != rows[0][3]:
        raise ValueError('selection_download_path')
    return {'database_integrity': 'ok', 'rating': rating, 'image_sha256': rows[0][3], 'directory_permission_revoked': True}


def launch(binary, output, environment, mode, reject=False, label=None):
    require_unlocked_desktop()
    environment = {**environment, 'ANIMEWALLPAPER_SMOKE': mode}
    timed_out = False
    log_path = output / ((label or mode) + '.log')
    with log_path.open('w') as log:
        process = subprocess.Popen([str(binary)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            try:
                process.wait(timeout=65)
            except subprocess.TimeoutExpired:
                timed_out = True
        finally:
            if process.poll() is None:
                try:
                    os.killpg(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
    text = log_path.read_text()
    reports = [json.loads(line.removeprefix('M0_SMOKE ')) for line in text.splitlines() if line.startswith('M0_SMOKE ')]
    receipt = reports[0] if len(reports) == 1 else None
    passed = not timed_out and process.returncode == 0 and receipt and receipt.get('passed') is True and receipt.get('stage') == mode + '-complete'
    if reject:
        passed = passed and receipt.get('connection') == 'explicit-selection-review-and-controlled-startup'
    return {'mode': mode, 'case': label or mode, 'passed': bool(passed), 'exit_code': process.returncode, 'timed_out': timed_out, 'receipt': receipt}


def run(binary, fixture, output, confirmation_fault=None):
    if confirmation_fault not in (None, 'lost-receipt', 'lost-readback', 'saved-readback'):
        raise ValueError('unsupported_confirmation_fault')
    binary = binary.resolve(strict=True)
    require_binary(binary)
    fixture = fixture.resolve(strict=True)
    original, manifest, image = validate_fixture(fixture)
    runtime = Path(__file__).resolve().parents[1] / '.tools/runtime'
    output = output.resolve()
    if output.parent != runtime.resolve() or not output.name.startswith('recovery-selection-'):
        raise ValueError('dedicated_selection_output_required')
    desktop = require_unlocked_desktop()
    output.mkdir(exist_ok=False, mode=0o700)
    fixed = output / 'anime-wallpaper-smoke'
    shutil.copy2(binary, fixed)
    require_binary(fixed)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for variable, name in [('XDG_DATA_HOME', 'data'), ('XDG_CACHE_HOME', 'cache'), ('XDG_CONFIG_HOME', 'config')]:
        folder = output / name
        folder.mkdir(mode=0o700)
        environment[variable] = str(folder)
    root = output / 'data' / APP
    root.mkdir(mode=0o700)
    snapshots = root / 'database-snapshots'
    snapshots.mkdir(mode=0o700)
    shutil.copytree(fixture, snapshots / manifest['id'])
    shutil.copyfile(fixture / 'database.sqlite3', root / 'wallpaper.sqlite3')
    saved = root / 'saved-previews'
    saved.mkdir(mode=0o700)
    with closing(sqlite3.connect(root / 'wallpaper.sqlite3')) as connection:
        rows = connection.execute('SELECT task_id,destination FROM downloads').fetchall()
        if len(rows) != 1 or rows[0][0] != 1:
            raise ValueError('unexpected_selection_source')
        name = Path(rows[0][1]).name
        shutil.copyfile(fixture / 'preview-backup/task-1.jpg', saved / name)
        connection.execute('UPDATE downloads SET destination=?,needs_verification=1', (str(saved / name),))
        connection.execute('DELETE FROM download_directory_permission')
        connection.commit()
    source_names = ('scripts/measure_recovery_selection.py', 'scripts/webview-recovery-selection-smoke.js',
                    'src-tauri/src/lib.rs', 'src-tauri/src/storage.rs', 'src-tauri/src/storage/startup.rs', 'src-tauri/src/storage/snapshots.rs', 'src-tauri/src/core.rs', 'src-tauri/src/core/recovery.rs',
                    'src-tauri/src/storage/snapshots/profiles.rs', 'src-tauri/src/storage/snapshots/profiles/selection.rs',
                    'src-tauri/src/storage/snapshots/profiles/selection/controller.rs', 'src/lib/RecoverySelection.svelte',
                    'src/lib/DatabaseSnapshots.svelte', 'src/lib/recovery-selection.ts', 'src/lib/snapshots.ts',
                    'src/lib/contracts.ts', 'src/lib/text.ts', 'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock')
    sources = {name: digest(Path(name)) for name in source_names}
    for name in source_names:
        target = output / 'sources' / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(name, target)
        if digest(target) != sources[name]:
            raise ValueError('selection_source_changed')
    phases, audits = [], []
    preserved_snapshots = inventory(snapshots)
    creation_mode = 'recovery-selection-' + confirmation_fault if confirmation_fault else 'recovery-selection-create'
    for mode in [creation_mode, 'recovery-selection-open', 'recovery-selection-reopen', 'recovery-selection-original']:
        phase = launch(fixed, output, environment, mode)
        phases.append(phase)
        if not phase['passed']:
            break
        try:
            profiles = list((root / 'recovery-profiles').glob('*/receipt.json'))
            if len(profiles) != 1:
                raise ValueError('selection_profile_count')
            receipt = json.loads(profiles[0].read_text())
            data = profiles[0].parent / 'data' / APP
            choice = json.loads((root / 'recovery-selection.json').read_text())
            expected_id = None if mode in ['recovery-selection-reopen', 'recovery-selection-original'] else receipt['id']
            if choice != {'formatVersion': 1, 'profileId': expected_id}:
                raise ValueError('selection_record_invalid')
            if inventory(snapshots) != preserved_snapshots:
                raise ValueError('selection_original_snapshots_changed')
            source_audit = check_database(root / 'wallpaper.sqlite3', 'safe')
            copy_audit = check_database(data / 'wallpaper.sqlite3', 'safe' if mode == creation_mode else 'explicit', 1 if mode == creation_mode else 0)
            if source_audit['image_sha256'] != image['sha256'] or copy_audit['image_sha256'] != image['sha256']:
                raise ValueError('selection_image_changed')
            if mode != creation_mode:
                if len(list((data / 'database-snapshots').glob('*/receipt.json'))) != 1 \
                        or len(list((data / 'collection-exports').glob('*.json'))) != 1 \
                        or not (profiles[0].parent / 'cache' / APP / 'previews-v1').is_dir() \
                        or (root / 'collection-exports').exists():
                    raise ValueError('selection_write_routing')
            audits.append({'mode': mode, 'original': source_audit, 'copy': copy_audit, 'paths_consistent': True})
        except (ValueError, OSError, KeyError, sqlite3.Error) as error:
            phase['passed'] = False
            phase['audit_error'] = str(error)[:96]
            break
    if len(phases) == 4 and all(phase['passed'] for phase in phases):
        selection = root / 'recovery-selection.json'
        previous = selection.read_bytes()
        profile = json.loads(next((root / 'recovery-profiles').glob('*/receipt.json')).read_text())
        outer = root / 'recovery-profiles' / profile['id']
        before = {str(path.relative_to(root)): digest(path) for path in [root / 'wallpaper.sqlite3', outer / 'data' / APP / 'wallpaper.sqlite3']}
        for case in ['corrupt-selection', 'missing-profile', 'replaced-directory']:
            moved = outer / 'cache-preserved'
            try:
                if case == 'corrupt-selection':
                    selection.write_bytes(b'corrupt-preserve')
                else:
                    selection.write_text(json.dumps({'formatVersion': 1, 'profileId': profile['id'] if case == 'replaced-directory' else 'recovered-1-1'}))
                if case == 'replaced-directory':
                    (outer / 'cache').rename(moved)
                    (outer / 'cache').mkdir(mode=0o700)
                expected = selection.read_bytes()
                phase = launch(fixed, output, environment, 'recovery-selection-reject', reject=True, label=case)
                phase['databases_preserved'] = all(digest(root / name) == checksum for name, checksum in before.items())
                phase['selection_preserved'] = selection.read_bytes() == expected
                phase['passed'] = phase['passed'] and phase['databases_preserved'] and phase['selection_preserved']
                phases.append(phase)
            finally:
                selection.write_bytes(previous)
                if moved.exists():
                    (outer / 'cache').rmdir()
                    moved.rename(outer / 'cache')
            if not phase['passed']:
                break
    if len(phases) == 7 and all(phase['passed'] for phase in phases):
        corrupt = b'explicit-repair-preserve'
        selection.write_bytes(corrupt)
        for mode in ['recovery-selection-repair', 'recovery-selection-repaired-open', 'recovery-selection-original', 'recovery-selection-pending']:
            before_selection = selection.read_bytes()
            if mode == 'recovery-selection-pending':
                (root / 'recovery-selection.pending').write_bytes(b'explicit-discard-only')
            phase = launch(fixed, output, environment, mode, label='final-' + mode)
            phases.append(phase)
            if not phase['passed']:
                break
            try:
                if mode == 'recovery-selection-repair':
                    archived = list(root.glob('recovery-selection-rejected-*.json'))
                    if len(archived) != 1 or archived[0].read_bytes() != corrupt:
                        raise ValueError('selection_rejected_record_not_preserved')
                expected_id = profile['id'] if mode == 'recovery-selection-repair' else None
                if json.loads(selection.read_text()) != {'formatVersion': 1, 'profileId': expected_id}:
                    raise ValueError('selection_repair_choice')
                if mode == 'recovery-selection-pending' and ((root / 'recovery-selection.pending').exists() or selection.read_bytes() != before_selection):
                    raise ValueError('pending_cleanup_changed_choice')
                check_database(root / 'wallpaper.sqlite3', 'safe')
                check_database(outer / 'data' / APP / 'wallpaper.sqlite3', 'explicit')
                if inventory(snapshots) != preserved_snapshots:
                    raise ValueError('selection_original_snapshots_changed')
            except (ValueError, OSError, KeyError, sqlite3.Error) as error:
                phase['passed'] = False
                phase['audit_error'] = str(error)[:96]
                break
    if len(phases) == 11 and all(phase['passed'] for phase in phases):
        kept = root / 'empty-original-preserved'
        kept.mkdir(mode=0o700)
        original_database = digest(root / 'wallpaper.sqlite3')
        names = ['wallpaper.sqlite3' + suffix for suffix in ('', '-wal', '-shm', '-journal')]
        for name in names:
            path = root / name
            if path.exists():
                if path.is_symlink(): raise ValueError('linked_empty_fixture')
                path.rename(kept / name)
        selection.write_text(json.dumps({'formatVersion': 1, 'profileId': profile['id']}))
        try:
            for mode in ['recovery-selection-empty', 'recovery-selection-empty-start']:
                phase = launch(fixed, output, environment, mode)
                phases.append(phase)
                if not phase['passed']: break
                if mode == 'recovery-selection-empty':
                    phase['no_database_created_during_review'] = not (root / 'wallpaper.sqlite3').exists()
                    phase['passed'] = phase['passed'] and phase['no_database_created_during_review']
                else:
                    with closing(sqlite3.connect((root / 'wallpaper.sqlite3').as_uri() + '?mode=ro', uri=True)) as connection:
                        phase['empty_start_valid'] = connection.execute('PRAGMA quick_check').fetchone() == ('ok',) and not connection.execute('PRAGMA foreign_key_check').fetchall() and connection.execute('SELECT count(*) FROM downloads').fetchone() == (0,) and connection.execute('SELECT count(*) FROM local_favorites').fetchone() == (0,)
                    phase['passed'] = phase['passed'] and phase['empty_start_valid']
                if not phase['passed']: break
        finally:
            result = root / 'empty-start-result'
            result.mkdir(mode=0o700)
            for name in names:
                path = root / name
                if path.exists(): path.rename(result / name)
            for path in kept.iterdir():
                if (root / path.name).exists(): raise ValueError('empty_restore_would_overwrite')
                path.rename(root / path.name)
            if digest(root / 'wallpaper.sqlite3') != original_database:
                raise ValueError('empty_original_not_preserved')
    report = {'schema_version': 4, 'confirmation_fault': confirmation_fault, 'passed': len(phases) == 13 and all(phase['passed'] for phase in phases), 'desktop': desktop,
              'binary_sha256': digest(fixed), 'source_sha256': sources, 'phases': phases, 'audits': audits,
              'fixture_preserved': inventory(fixture) == original,
              'selector': 'production review/confirm UI and fail-closed startup',
              'scope': 'production selection and startup paths in isolated KDE visible DOM; no daily data, network, physical input, power loss or other platform validation'}
    report['sources_unchanged'] = all(digest(Path(name)) == checksum for name, checksum in sources.items())
    report['passed'] = report['passed'] and report['fixture_preserved'] and report['sources_unchanged']
    (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    return report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--confirmation-fault', choices=['lost-receipt', 'lost-readback', 'saved-readback'])
    args = parser.parse_args()
    report = run(args.binary, args.fixture, args.output, args.confirmation_fault)
    print(json.dumps({'passed': report['passed'], 'phases': report['phases']}, ensure_ascii=False))
    raise SystemExit(0 if report['passed'] else 1)
