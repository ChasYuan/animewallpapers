"""独立XDG的真实文件系统故障：一个备份目录不可读不隐藏另一份列表；不改日常数据。"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
from check_desktop import require_unlocked_desktop
from measure_recovery_selection import launch
from measure_backup_scale import artifact

ROOT=Path(__file__).resolve().parents[1]
APP='io.github.ChasYuan.animewallpaper'
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()

def run(binary,output):
    binary=binary.resolve(strict=True);output=output.resolve()
    artifact(binary,('M0_SMOKE_START','ANIMEWALLPAPER_SNAPSHOT_PARTIAL_V1'))
    if output.parent!=(ROOT/'.tools/runtime').resolve() or not output.name.startswith('snapshot-partial-'):
        raise ValueError('dedicated_snapshot_partial_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    copied=output/'anime-wallpaper-smoke';shutil.copy2(binary,copied)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir();env[key]=str(output/name)
    app=output/'data'/APP;app.mkdir()
    blocker=app/'recovery-profiles';blocker.write_bytes(b'preserved-profile-root-blocker\n')
    report={'passed':False,'desktop':desktop,'binary_sha256':sha(copied),'phases':[]}
    try:
        def phase(mode):
            result=launch(copied,output,env,mode);report['phases'].append(result)
            if not result['passed']:raise ValueError('partial_list_gui_failed')
        phase('snapshot-partial-profiles')
        blocker.rename(app/'preserved-profile-root-blocker');blocker.mkdir()
        phase('snapshot-partial-seed')
        snapshots=app/'database-snapshots';preserved=app/'preserved-database-snapshots'
        snapshots.rename(preserved);snapshots.write_bytes(b'preserved-snapshot-root-blocker\n')
        phase('snapshot-partial-snapshots')
        snapshots.rename(app/'preserved-snapshot-root-blocker');preserved.rename(snapshots)
        phase('snapshot-partial-restored')
        assert (app/'preserved-profile-root-blocker').read_bytes()==b'preserved-profile-root-blocker\n'
        assert (app/'preserved-snapshot-root-blocker').read_bytes()==b'preserved-snapshot-root-blocker\n'
        files=list(snapshots.glob('*/database.sqlite3'));profiles=list(blocker.glob('recovered-*/data/'+APP+'/wallpaper.sqlite3'))
        if len(files)!=1 or len(profiles)!=1:raise ValueError('unexpected_partial_backup_count')
        for database in [app/'wallpaper.sqlite3',*files,*profiles]:
            with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('partial_backup_invalid')
                if any(db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('local_favorites','account_mirror','sync_operations','downloads')):raise ValueError('unexpected_partial_business_write')
        report.update(passed=True,audit={'snapshots':1,'profiles':1,'blockers_preserved':True,'database_integrity':'ok','foreign_key_errors':0,'unrelated_business_writes':0})
    except (ValueError,OSError,sqlite3.Error,AssertionError,RuntimeError) as error:
        report['error']=str(error) if isinstance(error,(ValueError,RuntimeError)) else type(error).__name__
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return 0 if report['passed'] else 1

def run_write_states(binary, output):
    binary=binary.resolve(strict=True);output=output.resolve()
    artifact(binary,('M0_SMOKE_START','ANIMEWALLPAPER_BACKUP_WRITE_STATES_V1','backup_write_smoke_control'))
    if output.parent!=(ROOT/'.tools/runtime').resolve() or not output.name.startswith('snapshot-partial-write-'):
        raise ValueError('dedicated_snapshot_write_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    copied=output/'anime-wallpaper-smoke';shutil.copy2(binary,copied)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    phase=launch(copied,output,env,'backup-write-states')
    report={'passed':False,'desktop':desktop,'binary_sha256':sha(copied),'phase':phase}
    try:
        app=output/'data'/APP
        snapshots=list((app/'database-snapshots').glob('*/database.sqlite3'))
        profiles=list((app/'recovery-profiles').glob('recovered-*/data/'+APP+'/wallpaper.sqlite3'))
        if len(snapshots)!=2 or len(profiles)!=1:raise ValueError('backup_write_count_mismatch')
        for database in [app/'wallpaper.sqlite3',*snapshots,*profiles]:
            if database.is_symlink():raise ValueError('linked_backup_database')
            with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('backup_write_database_invalid')
                if any(db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('local_favorites','account_mirror','sync_operations','downloads')):raise ValueError('backup_write_unrelated_rows')
        # 逐份验证发布回执与原始库字节；不把界面行数当成文件验收。
        for database in snapshots:
            receipt=json.loads((database.parent/'receipt.json').read_text())
            if receipt['bytes']!=database.stat().st_size or receipt['sha256']!=sha(database):raise ValueError('backup_write_snapshot_changed')
        profile=profiles[0]
        receipt=json.loads((profile.parents[2]/'receipt.json').read_text())
        if receipt['databaseBytes']!=profile.stat().st_size or receipt['databaseSha256']!=sha(profile) or receipt['includeImages'] is not False:raise ValueError('backup_write_profile_changed')
        report['audit']={'snapshots':2,'profiles':1,'database_integrity':'ok','foreign_key_errors':0,'unrelated_business_writes':0,'published_bytes_match':True}
        report['passed']=phase['passed']
    except (ValueError,OSError,sqlite3.Error,KeyError) as error:
        report['audit_error']=str(error) if isinstance(error,ValueError) else type(error).__name__
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return 0 if report['passed'] else 1


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=ROOT/'.tools/target/release/anime-wallpaper');p.add_argument('--output',type=Path,required=True)
    p.add_argument('--write-states',action='store_true')
    args=p.parse_args();raise SystemExit((run_write_states if args.write_states else run)(args.binary,args.output))
