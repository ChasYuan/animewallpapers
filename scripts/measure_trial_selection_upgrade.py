"""隔离安装目录：明确选择恢复副本后升级普通包、重启并返回原库，不改日常数据。"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import time

from check_desktop import require_unlocked_desktop
from measure_instance import stop, wait_ready
from measure_recovery_selection import validate_fixture, require_binary, launch, inventory
from measure_trial_upgrade import bundle_files, copy_program, personal_state
from package_trial import ROOT, require_release, sha

APP = 'io.github.ChasYuan.animewallpaper'
RUNTIME = ROOT / '.tools/runtime'


def dedicated_output(path):
    path = path.resolve()
    if path.parent != RUNTIME.resolve() or not path.name.startswith('trial-selection-upgrade-') or path.exists():
        raise ValueError('new_dedicated_selection_upgrade_output_required')
    return path


def database_state(path):
    with closing(sqlite3.connect(path.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('selection_upgrade_database_invalid')
        return {
            'settings': db.execute('SELECT rating,theme,density,show_info FROM settings').fetchone(),
            'preference': db.execute('SELECT variant FROM download_preferences').fetchone(),
            'favorites': db.execute('SELECT site,post_id FROM local_favorites ORDER BY site,post_id').fetchall(),
            'downloads': db.execute('SELECT task_id,site,post_id,state,sha256,needs_verification,destination FROM downloads ORDER BY task_id').fetchall(),
            'personal': personal_state(db),
            'account_rows': db.execute('SELECT count(*) FROM account_mirror').fetchone()[0],
            'sync_rows': db.execute('SELECT count(*) FROM sync_operations').fetchone()[0],
        }


def history_id(path):
    with closing(sqlite3.connect(path.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        return db.execute('SELECT coalesce(max(history_id),0) FROM search_history').fetchone()[0]


def startup_observed(path, marker):
    with closing(sqlite3.connect(path.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        history = db.execute('SELECT coalesce(max(history_id),0) FROM search_history').fetchone()[0]
        task = db.execute('SELECT state,needs_verification FROM downloads WHERE task_id=1').fetchone()
        return history > marker and task == ('completed', 0)


def audit_images(databases, expected):
    identities = set()
    for database in databases:
        with closing(sqlite3.connect(database.resolve().as_uri() + '?mode=ro', uri=True)) as db:
            rows = db.execute('SELECT destination,sha256 FROM downloads WHERE task_id=1').fetchall()
        if len(rows) != 1 or rows[0][1] != expected:
            raise ValueError('selection_upgrade_image_record_changed')
        image = Path(rows[0][0])
        if image.parent != database.parent / 'saved-previews' or image.is_symlink() or not image.is_file() or sha(image) != expected:
            raise ValueError('selection_upgrade_image_file_changed')
        stat = image.stat()
        identities.add((stat.st_dev, stat.st_ino))
    if len(identities) != len(databases):
        raise ValueError('selection_upgrade_images_not_independent')
    return {'files': len(databases), 'independent_inodes': len(identities), 'sha256': expected}


def prepare_fixture(fixture, root, manifest):
    if not re.fullmatch(r'snapshot-[0-9]+-[0-9]+', manifest['id']):
        raise ValueError('invalid_selection_upgrade_snapshot_id')
    snapshots = root / 'database-snapshots'
    snapshots.mkdir()
    shutil.copytree(fixture, snapshots / manifest['id'])
    shutil.copyfile(fixture / 'database.sqlite3', root / 'wallpaper.sqlite3')
    saved = root / 'saved-previews'
    saved.mkdir()
    with closing(sqlite3.connect(root / 'wallpaper.sqlite3')) as db:
        rows = db.execute('SELECT task_id,destination FROM downloads').fetchall()
        if len(rows) != 1 or rows[0][0] != 1:
            raise ValueError('unexpected_selection_upgrade_fixture')
        name = Path(rows[0][1]).name
        if not re.fullmatch(r'yandere-[0-9]+-(preview|sample|jpeg|original)\.(jpg|png)', name):
            raise ValueError('invalid_selection_upgrade_image_name')
        shutil.copyfile(fixture / 'preview-backup/task-1.jpg', saved / name)
        db.execute('UPDATE downloads SET destination=?,needs_verification=1', (str(saved / name),))
        db.execute('DELETE FROM download_directory_permission')
        db.commit()


def run(previous, candidate, smoke, fixture, output):
    output = dedicated_output(output)
    previous = previous.resolve(strict=True)
    candidate = candidate.resolve(strict=True)
    smoke = smoke.resolve(strict=True)
    fixture = fixture.resolve(strict=True)
    if not fixture.is_relative_to(RUNTIME.resolve()):
        raise ValueError('project_snapshot_fixture_required')
    old_files, new_files = bundle_files(previous), bundle_files(candidate)
    require_release(previous / 'animewallpapers', require_current=False)
    require_release(candidate / 'animewallpapers')
    require_binary(smoke)
    original_fixture, manifest, image = validate_fixture(fixture)
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700)
    install = output / 'install'
    install.mkdir(mode=0o700)
    copy_program(previous, install, old_files)
    fixed = output / 'anime-wallpaper-smoke'
    shutil.copy2(smoke, fixed)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
    environment.pop('ANIMEWALLPAPER_SMOKE', None)
    for key, name in [('XDG_DATA_HOME','data'), ('XDG_CONFIG_HOME','config'), ('XDG_CACHE_HOME','cache')]:
        directory = install / 'runtime' / name
        directory.mkdir(parents=True)
        environment[key] = str(directory)
    root = install / 'runtime/data' / APP
    root.mkdir()
    prepare_fixture(fixture, root, manifest)
    report = {'passed': False, 'desktop': desktop, 'phases': [], 'scope': __doc__,
              'previous_sha256': old_files['animewallpapers'], 'candidate_sha256': new_files['animewallpapers'],
              'smoke_sha256': sha(fixed), 'image_sha256': image['sha256']}

    def smoke_phase(mode):
        result = launch(fixed, output, environment, mode)
        report['phases'].append(result)
        if not result['passed']:
            raise ValueError('selection_upgrade_preparation_or_return_failed')

    def normal_phase(label, database):
        marker = history_id(database)
        with (output / (label + '.log')).open('w+') as log:
            process = subprocess.Popen(['bash', str(install / 'run.sh')], cwd=output, env=environment,
                                       stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                wait_ready(process, log, native=True)
                until = time.monotonic() + 10
                # 窗口／查询就绪早于后台图片核验，必须分别观察两项终态。
                while not startup_observed(database, marker):
                    if process.poll() is not None or time.monotonic() > until:
                        raise ValueError('selection_upgrade_business_route_not_observed')
                    time.sleep(.05)
            finally:
                stop(process)
        report['phases'].append({'name': label, 'passed': True, 'own_pid_window': True,
                                 'target_history_advanced': True, 'startup_download_verified': True})

    try:
        smoke_phase('recovery-selection-create')
        smoke_phase('recovery-selection-open')
        selection = root / 'recovery-selection.json'
        selected = json.loads(selection.read_text())['profileId']
        if not isinstance(selected, str) or not re.fullmatch(r'recovered-[0-9]+-[0-9]+', selected):
            raise ValueError('selection_upgrade_choice_invalid')
        profile = root / 'recovery-profiles' / selected
        active = profile / 'data' / APP / 'wallpaper.sqlite3'
        original = root / 'wallpaper.sqlite3'
        original_hash, original_state = sha(original), database_state(original)
        active_state = database_state(active)
        if active_state['settings'][0] != 'explicit' or active_state['account_rows'] or active_state['sync_rows']:
            raise ValueError('selection_upgrade_active_fixture_invalid')
        control_files = {str(p.relative_to(root)): sha(p) for p in [selection, *sorted((root / 'recovery-bindings').glob('*.json'))]}
        directories = {str(p.relative_to(install)): (p.stat().st_dev, p.stat().st_ino)
                       for p in (install / 'runtime').rglob('*') if p.is_dir()}
        snapshots = inventory(root / 'database-snapshots')
        for label in ('previous-active', 'candidate-active', 'candidate-active-restart'):
            if label == 'candidate-active':
                copy_program(candidate, install, new_files)
                if any(sha(install / name) != value for name, value in new_files.items()):
                    raise ValueError('selection_upgrade_program_copy_changed')
            normal_phase(label, active)
            current_state = database_state(active)
            if current_state != active_state or sha(original) != original_hash:
                report['changed_fields'] = [name for name in active_state if active_state[name] != current_state[name]]
                report['original_unchanged'] = sha(original) == original_hash
                raise ValueError('selection_upgrade_active_or_original_changed')
            if any(sha(root / name) != value for name, value in control_files.items()):
                raise ValueError('selection_upgrade_control_changed')
            if any((install / name).stat().st_dev != value[0] or (install / name).stat().st_ino != value[1]
                   for name, value in directories.items()):
                raise ValueError('selection_upgrade_directory_identity_changed')
        smoke_phase('recovery-selection-reopen')
        if json.loads(selection.read_text()) != {'formatVersion': 1, 'profileId': None}:
            raise ValueError('selection_upgrade_return_not_confirmed')
        kept_active = sha(active)
        normal_phase('candidate-original-return', original)
        if database_state(original) != original_state or sha(active) != kept_active:
            raise ValueError('selection_upgrade_return_changed_data')
        if inventory(root / 'database-snapshots') != snapshots or inventory(fixture) != original_fixture:
            raise ValueError('selection_upgrade_source_snapshot_changed')
        if bundle_files(previous) != old_files or bundle_files(candidate) != new_files:
            raise ValueError('selection_upgrade_source_package_changed')
        report['image_audit'] = audit_images([original, active], image['sha256'])
        report.update(passed=True, active_profile=selected, source_packages_and_fixture_preserved=True,
                      original_untouched_during_active_use=True, active_semantics_preserved=True,
                      selection_and_bindings_preserved_during_upgrade=True, directory_identities_preserved=True,
                      original_return_preserved_active_database=True, integrity='ok', foreign_key_errors=0,
                      limits=['合成DOM明确选择／返回，普通Release原生窗口与目标历史提升；非实体输入或正文呈现。',
                              '仅同路径程序替换与已有公开Sample备份；不覆盖runtime迁移、真实账号、掉电或跨平台。'])
    except (ValueError, RuntimeError, OSError, sqlite3.Error, KeyError, TypeError) as error:
        report['error'] = str(error) if isinstance(error, (ValueError, RuntimeError)) else type(error).__name__
    finally:
        (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('previous', 'candidate', 'smoke', 'fixture', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    raise SystemExit(run(args.previous, args.candidate, args.smoke, args.fixture, args.output))
