"""坏库／未来库／无备份／只读目录的独立XDG可见恢复；不打开日常数据库。"""
import argparse
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from check_desktop import require_unlocked_desktop

ROOT = Path(__file__).resolve().parents[1]
STARTUP_MARKERS = (b'M0_SMOKE_START', b'database-only-explicit-recovery',
                   b'ANIMEWALLPAPER_RECOVERY_PROFILE_BASELINE_V1', b'ANIMEWALLPAPER_SNAPSHOT_BASELINE_V1')


def require_startup_binary(binary):
    if not binary.is_file() or not binary.stat().st_size:
        raise ValueError('startup_recovery_smoke_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in STARTUP_MARKERS):
            raise ValueError('startup_recovery_smoke_artifact_required')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inventory(root):
    result = {}
    for path in root.rglob('*'):
        if path.is_symlink():
            raise ValueError('linked_fixture')
        if path.is_file():
            result[str(path.relative_to(root))] = digest(path)
    return result


def run(binary, fixture, output, database_only=False, sidecar_preflight=False, journal_preflight=False, plain_preflight=False):
    if sum([database_only,sidecar_preflight,journal_preflight,plain_preflight])>1:
        raise ValueError("separate_recovery_scenarios_required")
    binary = binary.resolve(strict=True)
    require_startup_binary(binary)
    output = output.absolute()
    runtime = ROOT / '.tools/runtime'
    if output.parent != runtime or runtime.resolve(strict=True) != runtime or '..' in output.parts \
            or not output.name.startswith('startup-') or output.exists() or output.is_symlink():
        raise ValueError('new_dedicated_startup_output_required')
    binary_sha = digest(binary)
    desktop = require_unlocked_desktop()
    fixture = fixture.resolve(strict=True)
    original = inventory(fixture)
    manifest = json.loads((fixture / 'receipt.json').read_text())
    if digest(fixture / 'database.sqlite3') != manifest['sha256'] or not (fixture / 'preview-backup/receipt.json').is_file():
        raise ValueError('unverified_fixture')
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=False, mode=0o700)
    copied = output / 'anime-wallpaper-smoke'
    shutil.copy2(binary, copied)
    require_startup_binary(copied)
    if digest(copied) != binary_sha or digest(binary) != binary_sha:
        raise ValueError('startup_recovery_binary_changed')
    app = json.loads(Path('src-tauri/tauri.conf.json').read_text())['identifier']
    version = manifest['schemaVersion'] + 1
    report = {'desktop': desktop, 'binary_sha256': binary_sha, 'fixture_sha256': manifest['sha256'], 'phases': [], 'passed': False,
              'limits': ['复用上一批公开Sample备份，不访问源站。', '仅KDE可见DOM自动操作，不替代实体输入、掉电、大库、深层损坏或跨平台验收。', '只读目录没有可写发布目标时明确拒绝，不自动改权限或覆盖原库。']}
    names = ['database', 'database-reopen', 'database-corrupt-backup'] if database_only else ['corrupt', 'future', 'empty', 'readonly']
    if sidecar_preflight:
        names = ['truncated', 'btree', 'wal-future', 'wal-valid']
    if journal_preflight:
        names = ['journal-valid','journal-settings','journal-external']
    if plain_preflight:
        names=['plain-valid','plain-settings','plain-btree']
    report['database_only'] = database_only
    report['sidecar_preflight'] = sidecar_preflight
    report['journal_preflight'] = journal_preflight
    report['plain_preflight'] = plain_preflight
    for name in names:
        require_unlocked_desktop()
        phase = 'startup-'+name if name in ['wal-valid','journal-valid','plain-valid'] else 'startup-recovery-' + name
        journal_receipt=None
        reopen = name == 'database-reopen'
        folder = output / ('database' if reopen else name)
        if not reopen:
            folder.mkdir(mode=0o700)
        environment = os.environ.copy()
        environment.update(GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1', ANIMEWALLPAPER_SMOKE=phase)
        for variable, part in [('XDG_DATA_HOME', 'data'), ('XDG_CACHE_HOME', 'cache'), ('XDG_CONFIG_HOME', 'config')]:
            if not reopen:
                (folder / part).mkdir(mode=0o700)
            environment[variable] = str(folder / part)
        data = folder / 'data' / app
        snapshots = data / 'database-snapshots'
        database = data / 'wallpaper.sqlite3'
        if not reopen:
            data.mkdir(mode=0o700)
            if name != 'empty':
                snapshots.mkdir(mode=0o700)
                cloned = snapshots / manifest['id']
                shutil.copytree(fixture, cloned)
                if name == 'database':
                    shutil.rmtree(cloned / 'preview-backup')
                elif name == 'database-corrupt-backup':
                    (cloned / 'preview-backup/receipt.json').write_bytes(b'corrupt-backup-preserve')
            if name.startswith('plain-'):
                shutil.copyfile(fixture/'database.sqlite3',database)
                with sqlite3.connect(database) as connection:
                    connection.execute('PRAGMA journal_mode=DELETE')
                    connection.execute('UPDATE settings SET show_info=1')
                    if name=='plain-settings':
                        connection.execute('PRAGMA ignore_check_constraints=ON')
                        connection.execute("UPDATE settings SET rating='broken'")
                        connection.execute("UPDATE downloads SET state='transferring'")
                    page=connection.execute("SELECT rootpage FROM sqlite_master WHERE name='posts'").fetchone()[0]
                    page_size=connection.execute('PRAGMA page_size').fetchone()[0]
                connection.close()
                if name=='plain-btree':
                    body=bytearray(database.read_bytes());body[(page-1)*page_size]=255;database.write_bytes(body)
                if any(Path(str(database)+suffix).exists() for suffix in ['-wal','-shm','-journal']):raise ValueError('unexpected_plain_sidecar')
            elif name.startswith('journal-'):
                shutil.copyfile(fixture/'database.sqlite3',database)
                # SQLite自己生成热日志并溢出脏页；os._exit不执行连接回滚／析构。
                child='''import hashlib,json,os,sqlite3,sys
from pathlib import Path
p=Path(sys.argv[1]);c=sqlite3.connect(p)
c.executescript("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; CREATE TABLE recovery_marker(id INTEGER PRIMARY KEY,payload TEXT NOT NULL); WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<64) INSERT INTO recovery_marker SELECT i,printf('%01024d',i) FROM n; UPDATE settings SET rating='safe',show_info=1;")
committed={table:c.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ['posts','local_favorites']}
if sys.argv[2]=='journal-settings':c.executescript("PRAGMA ignore_check_constraints=ON; UPDATE settings SET rating='broken';")
c.commit();before=hashlib.sha256(p.read_bytes()).hexdigest()
c.executescript("PRAGMA cache_size=1; PRAGMA cache_spill=ON; BEGIN IMMEDIATE; UPDATE settings SET rating='questionable',show_info=0; UPDATE recovery_marker SET payload=printf('%01024d',-id); INSERT INTO posts VALUES('yandere',99999991,32,24,'uncommitted','safe',3); INSERT INTO local_favorites(site,post_id) VALUES('yandere',99999991);")
j=Path(str(p)+'-journal').read_bytes()
assert len(j)>512 and j[:8]==bytes.fromhex('d9d505f920a163d7')
assert hashlib.sha256(p.read_bytes()).hexdigest()!=before
print(json.dumps({'hot_header':True,'dirty_spill_verified':True,'journal_bytes':len(j),'committed_counts':committed}),flush=True)
os._exit(0)
'''
                child_result=subprocess.run([sys.executable,'-c',child,str(database),name],capture_output=True,text=True,check=True,timeout=10)
                journal_receipt=json.loads(child_result.stdout)
                if name=='journal-external':
                    sentinel=data/'foreign-super-journal';sentinel.write_bytes(b'preserve-foreign-file')
                    encoded=str(sentinel).encode();trailer=bytes(4)+encoded+len(encoded).to_bytes(4,'big')+sum(encoded).to_bytes(4,'big')+bytes.fromhex('d9d505f920a163d7')
                    with Path(str(database)+'-journal').open('ab') as journal:journal.write(trailer)
            elif name in ['wal-future', 'wal-valid']:
                shutil.copyfile(fixture / 'database.sqlite3', database)
                child = "import os,sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('PRAGMA journal_mode=WAL'); c.execute('PRAGMA wal_autocheckpoint=0'); c.execute('PRAGMA wal_checkpoint(TRUNCATE)'); c.execute('PRAGMA user_version='+sys.argv[2]) if sys.argv[2]!='0' else c.execute('UPDATE settings SET show_info=0'); c.commit(); os._exit(0)"
                subprocess.run([sys.executable, '-c', child, str(database), str(version) if name == 'wal-future' else '0'], check=True, timeout=10)
                if not Path(str(database) + '-wal').is_file():
                    raise ValueError('missing_crashed_wal')
            elif name in ['truncated', 'btree']:
                body = bytearray((fixture / 'database.sqlite3').read_bytes())
                if name == 'truncated':
                    body = body[:150]
                else:
                    body[100] = 255
                database.write_bytes(body)
                Path(str(database) + '-journal').write_bytes(b'preserve-original-journal')
            elif name == 'future':
                with sqlite3.connect(database) as connection:
                    connection.execute(f'PRAGMA user_version={version}')
                connection.close()
            else:
                database.write_bytes(b'corrupt-startup-database-preserve')
                for suffix in ['-wal', '-shm', '-journal']:
                    Path(str(database) + suffix).write_bytes(('preserve' + suffix).encode())
        source_files = [database, *[Path(str(database) + suffix) for suffix in ['-wal', '-shm', '-journal'] if Path(str(database) + suffix).exists()]]
        if name=='journal-external':source_files.append(data/'foreign-super-journal')
        before = {str(path.relative_to(data)): digest(path) for path in source_files}
        source_inventory = inventory(snapshots) if snapshots.exists() else {}
        (data / '.instance.lock').touch(mode=0o600)
        if name == 'readonly':
            data.chmod(0o500)
        timed_out = False
        started = time.monotonic()
        try:
            with (folder / ('ui-reopen.log' if reopen else 'ui.log')).open('w+') as log:
                process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
                try:
                    process.wait(timeout=100)
                except subprocess.TimeoutExpired:
                    timed_out = True
                    os.killpg(process.pid, signal.SIGTERM)
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        os.killpg(process.pid, signal.SIGKILL)
                        process.wait()
                log.seek(0)
                receipts = [json.loads(line.removeprefix('M0_SMOKE ')) for line in log if line.startswith('M0_SMOKE ')]
        finally:
            data.chmod(0o700)
        elapsed_ms = (time.monotonic() - started) * 1000
        scratch_removed = not list(Path(tempfile.gettempdir()).glob(f'animewallpaper-startup-check-{process.pid}-*'))
        receipt = receipts[0] if len(receipts) == 1 else None
        present={str(path.relative_to(data)) for path in [database,*[Path(str(database)+suffix) for suffix in ['-wal','-shm','-journal']]] if path.exists()}
        if name=='journal-external' and (data/'foreign-super-journal').exists():present.add('foreign-super-journal')
        preserved = present==set(before) and all(path.is_file() and digest(path) == before[str(path.relative_to(data))] for path in source_files)
        snapshots_preserved = (inventory(snapshots) if snapshots.exists() else {}) == source_inventory
        profiles = list((data / 'recovery-profiles').glob('*/receipt.json')) if (data / 'recovery-profiles').exists() else []
        copies_valid = len(profiles) == (1 if name in ['corrupt', 'future', 'truncated', 'btree', 'wal-future','journal-settings','journal-external','plain-settings','plain-btree'] or database_only else 0)
        replay=name in ['wal-valid','journal-valid','plain-valid']
        if replay:
            with sqlite3.connect(database.as_uri() + '?mode=ro', uri=True) as connection:
                preserved = connection.execute('PRAGMA quick_check').fetchone() == ('ok',) and connection.execute('SELECT rating,show_info FROM settings').fetchone() == ('safe', 0 if name=='wal-valid' else 1)
                if name=='journal-valid':
                    preserved=preserved and connection.execute("SELECT count(*) FROM recovery_marker WHERE payload=printf('%01024d',id)").fetchone()==(64,) and all(connection.execute('SELECT count(*) FROM '+table).fetchone()[0]==count for table,count in journal_receipt['committed_counts'].items())
                    preserved=preserved and not Path(str(database)+'-journal').exists()
            connection.close()
        if copies_valid and profiles:
            # 原库有意损坏，不复用要求原库可读的审计；单独核验恢复库及独立图片。
            profile = json.loads(profiles[0].read_text())
            restored = profiles[0].parent / 'data' / app / 'wallpaper.sqlite3'
            with sqlite3.connect(restored.as_uri() + '?mode=ro', uri=True) as connection:
                copies_valid = connection.execute('PRAGMA quick_check').fetchone() == ('ok',) and not connection.execute('PRAGMA foreign_key_check').fetchall()
                rows = connection.execute('SELECT destination,sha256,state,needs_verification FROM downloads').fetchall()
                if database_only:
                    copies_valid = copies_valid and profile['formatVersion'] == 2 and profile['includeImages'] is False and profile['restoredCount'] == 0 and profile['omittedCount'] == 1 and profile['imageBytes'] == 0
                    copies_valid = copies_valid and len(rows) == 1 and rows[0][2:] == ('paused', 0) and not list((restored.parent / 'saved-previews').iterdir())
                    copies_valid = copies_valid and Path(rows[0][0]).parent == restored.parent / 'saved-previews'
                    copies_valid = copies_valid and connection.execute('SELECT error_code,committed_bytes FROM downloads').fetchone() == ('file_missing', 0)
                else:
                    copies_valid = copies_valid and len(rows) == 1 and rows[0][2:] == ('completed', 0)
                    copies_valid = copies_valid and Path(rows[0][0]).parent == restored.parent / 'saved-previews' and digest(Path(rows[0][0])) == rows[0][1]
                copies_valid = copies_valid and connection.execute('SELECT count(*) FROM download_directory_permission').fetchone() == (0,)
            connection.close()
            copies_valid = copies_valid and profile['sourceSha256'] == manifest['sha256']
        passed = scratch_removed and not timed_out and process.returncode == 0 and receipt is not None and receipt.get('passed') is True and receipt.get('stage') == phase + '-complete' and preserved and snapshots_preserved and copies_valid
        report['phases'].append({'phase': phase, 'passed': passed, 'elapsed_ms': elapsed_ms, 'preflight_temporary_removed': scratch_removed, 'exit_code': process.returncode, 'timed_out': timed_out, 'receipt': receipt, 'source_files_preserved': None if replay else preserved, 'source_replay_valid': preserved if replay else None, 'source_check_kind': 'logical-'+('plain-startup' if name=='plain-valid' else 'journal-rollback' if name=='journal-valid' else 'wal-replay') if replay else 'all-original-file-sha256-and-sidecar-presence', 'snapshots_preserved': snapshots_preserved, 'recovery_copy_valid': copies_valid, 'source_sha256': before,'journal_fixture':journal_receipt})
        if not passed:
            break
    report['fixture_preserved'] = inventory(fixture) == original
    report['passed'] = len(report['phases']) == len(names) and all(phase['passed'] for phase in report['phases']) and report['fixture_preserved']
    (output / 'summary.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps({'passed': report['passed'], 'output': str(output), 'phases': [(phase['phase'], phase['passed']) for phase in report['phases']]}, ensure_ascii=False))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--database-only', action='store_true')
    parser.add_argument('--sidecar-preflight', action='store_true')
    parser.add_argument('--journal-preflight',action='store_true')
    parser.add_argument('--plain-preflight',action='store_true')
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.fixture, args.output, args.database_only, args.sidecar_preflight,args.journal_preflight,args.plain_preflight))
