"""新XDG中：一项已完成＋一项真实回环传输时原生关闭，重启暂停与文件保留。"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess

from check_desktop import require_unlocked_desktop
from measure_backup_scale import artifact, sha
from measure_instance import stop

ROOT = Path(__file__).resolve().parents[1]
APP = 'io.github.ChasYuan.animewallpaper'


def parse_close(text, phase):
    if len(text) > 1024 * 1024 or text.splitlines().count('ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1') != 1 \
            or text.splitlines().count('ANIMEWALLPAPER_NATIVE_CLOSE_MAPPED_V1') != 1 \
            or any(line.startswith('M0_SMOKE ') for line in text.splitlines()):
        raise ValueError('native_close_event_or_exit_invalid')
    proofs = [json.loads(line.removeprefix('NATIVE_CLOSE_PROOF ')) for line in text.splitlines() if line.startswith('NATIVE_CLOSE_PROOF ')]
    if len(proofs) != 1 or not isinstance(proofs[0], dict) or set(proofs[0]) != {'phase','completed','transferring','paused','activity'}:
        raise ValueError('native_close_proof_invalid')
    proof = proofs[0]
    if proof['phase'] != phase or any(not isinstance(proof[key], list) for key in ['completed','transferring','paused','activity']) \
            or len(proof['completed']) != 1 or any(type(id) is not int or not 1 <= id <= 9007199254740991 for key in ['completed','transferring','paused'] for id in proof[key]):
        raise ValueError('native_close_proof_invalid')
    if phase == 'active':
        if len(proof['transferring']) != 1 or proof['paused'] or len(proof['activity']) != 1:
            raise ValueError('native_close_activity_invalid')
        activity = proof['activity'][0]
        if not isinstance(activity, dict) or activity.get('phase') != 'reading' \
                or activity.get('taskId') != proof['transferring'][0] \
                or type(activity.get('receivedBytes')) is not int or type(activity.get('totalBytes')) is not int \
                or not 8192 <= activity['receivedBytes'] < activity['totalBytes'] <= 512000:
            raise ValueError('native_close_activity_invalid')
    elif phase != 'recover' or proof['transferring'] or len(proof['paused']) != 1 or proof['activity']:
        raise ValueError('native_close_recovery_invalid')
    return proof


def audit(output, fixture, completed, pending, recovered):
    root = output / 'data' / APP
    with closing(sqlite3.connect((root / 'wallpaper.sqlite3').as_uri() + '?mode=ro', uri=True)) as db:
        db.row_factory = sqlite3.Row
        if db.execute('PRAGMA quick_check').fetchall()[0][0] != 'ok' or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('native_close_database_invalid')
        rows = [dict(row) for row in db.execute('SELECT * FROM downloads ORDER BY task_id')]
        if len(rows) != 2 or {row['task_id'] for row in rows} != set(fixture['taskIds']) \
                or {row['post_id'] for row in rows} != {8000001,8000002}:
            raise ValueError('native_close_task_identity_changed')
        if db.execute('SELECT rating FROM settings').fetchone()[0] != 'safe' or db.execute('SELECT variant FROM download_preferences').fetchone()[0] != 'jpeg':
            raise ValueError('native_close_preferences_changed')
        if any(db.execute('SELECT count(*) FROM ' + table).fetchone()[0] for table in ('local_favorites','account_mirror','sync_operations','view_history','download_directory_permission')):
            raise ValueError('native_close_unrelated_write')
    directory = root / 'saved-previews'
    allowed = set()
    for row in rows:
        expected = directory / f"yandere-{row['post_id']}-sample.jpg"
        if row['destination'] != str(expected) or row['site'] != 'yandere' or row['variant'] != 'sample' or row['format'] != 'jpeg':
            raise ValueError('native_close_download_scope_changed')
        if row['task_id'] == completed:
            if row['state'] != 'completed' or row['sha256'] != fixture['sha256'] \
                    or row['expected_bytes'] != fixture['bytes'] or row['committed_bytes'] != fixture['bytes'] \
                    or row['needs_verification'] != 0 or expected.is_symlink() or not expected.is_file() \
                    or expected.stat().st_size != fixture['bytes'] or sha(expected) != fixture['sha256']:
                raise ValueError('native_close_completed_image_changed')
            allowed.add(expected.name)
        elif row['task_id'] != pending or row['state'] not in (('paused',) if recovered else ('transferring','paused')) \
                or row['sha256'] is not None or row['committed_bytes'] != 0 or expected.exists():
            raise ValueError('native_close_pending_task_changed')
        partial = directory / f".download-task-{row['task_id']}.part"
        if partial.exists(): allowed.add(partial.name)
    files = {}
    for path in directory.iterdir():
        if path.name not in allowed or path.is_symlink() or not path.is_file() or path.stat().st_size > 512000:
            raise ValueError('native_close_file_set_changed')
        files[path.name] = {'bytes':path.stat().st_size,'sha256':sha(path)}
    return {'rows':rows, 'files':files, 'integrity':'ok','foreign_key_errors':0,'unrelated_business_rows':0}


def run(binary, output):
    output = output.resolve()
    if output.parent != (ROOT / '.tools/runtime').resolve() or not output.name.startswith('window-close-') or output.exists():
        raise ValueError('new_dedicated_window_close_output_required')
    binary = binary.resolve(strict=True)
    artifact(binary, ('M0_SMOKE_START','ANIMEWALLPAPER_NATIVE_WINDOW_CLOSE_V1','request_native_window_close','ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1'))
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700)
    fixed = output / 'anime-wallpaper-smoke'
    shutil.copy2(binary, fixed)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1', ANIMEWALLPAPER_COMPETITION_CONTROL='0')
    for key, name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output / name).mkdir(mode=0o700); environment[key] = str(output / name)
    report = {'passed':False,'desktop':desktop,'binary_sha256':sha(fixed),'phases':[], 'scope':__doc__}
    def phase(name):
        with (output / (name + '.log')).open('w+') as log:
            process = subprocess.Popen([str(fixed)], env={**environment,'ANIMEWALLPAPER_SMOKE':'window-close-'+name},
                                       stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                try: process.wait(timeout=45)
                except subprocess.TimeoutExpired: raise ValueError('native_close_process_timeout') from None
            finally: stop(process)
            log.seek(0); text = log.read()
        if process.returncode != 0: raise ValueError('native_close_process_exit_failed')
        proof = parse_close(text, name)
        report['phases'].append({'name':name,'exit_code':0,'proof':proof,'native_close_requested':True})
        return text, proof
    try:
        text, first = phase('active')
        fixtures = [json.loads(line.removeprefix('NATIVE_CLOSE_FIXTURE ')) for line in text.splitlines() if line.startswith('NATIVE_CLOSE_FIXTURE ')]
        if len(fixtures) != 1: raise ValueError('native_close_fixture_missing')
        fixture = fixtures[0]
        if set(fixture) != {'taskIds','bytes','sha256'} or len(fixture['taskIds']) != 2 or len(set(fixture['taskIds'])) != 2 \
                or type(fixture['bytes']) is not int or not 160000 <= fixture['bytes'] <= 512000 \
                or not re.fullmatch('[a-f0-9]{64}',fixture['sha256']): raise ValueError('native_close_fixture_invalid')
        completed, pending = first['completed'][0], first['transferring'][0]
        if completed == pending or {completed,pending} != set(fixture['taskIds']): raise ValueError('native_close_task_ids_invalid')
        initial = audit(output, fixture, completed, pending, False)
        _, second = phase('recover')
        if second['completed'] != [completed] or second['paused'] != [pending]: raise ValueError('native_close_recovery_identity_changed')
        restored = audit(output, fixture, completed, pending, True)
        if initial['files'] != restored['files']: raise ValueError('native_close_files_not_preserved')
        report.update(passed=True,fixture=fixture,initial_audit=initial,recovered_audit=restored,
                      limits=['GTK请求关闭＋真实Tauri CloseRequested，非实体标题栏点击或普通非测试构建。',
                              '一份生成JPEG已完成、一项回环HTTP正文在途；非源站、账号、磁盘写入途中或掉电验收。'])
    except (ValueError,RuntimeError,OSError,sqlite3.Error,KeyError,TypeError) as error:
        report['error'] = str(error) if isinstance(error,(ValueError,RuntimeError)) else type(error).__name__
    finally:
        (output / 'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=ROOT/'.tools/target/release/anime-wallpaper')
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output))
