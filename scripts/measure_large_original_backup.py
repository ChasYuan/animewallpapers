"""复用本批双历史JPEG原文件，验证可见备份／持久恢复副本与重启核验。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import os
from pathlib import Path
import re
import shutil
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop
from recovery_profile_validation import inside

APP='io.github.ChasYuan.animewallpaper'
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()

def audit(output):
    root=output.resolve()/'data';source=inside(root/APP/'wallpaper.sqlite3',root)
    folders=list((source.parent/'recovery-profiles').iterdir())
    if len(folders)!=1 or not re.fullmatch(r'recovered-\d{1,16}-\d{1,20}',folders[0].name):raise ValueError('unexpected_profile')
    outer=inside(folders[0],root);manifest=json.loads(inside(outer/'receipt.json',root).read_text())
    if manifest.get('formatVersion')!=1 or manifest.get('appIdentifier')!=APP or manifest.get('id')!=outer.name or type(manifest.get('restoredCount')) is not int or manifest.get('restoredCount')!=2 or manifest.get('omittedCount')!=0 \
            or manifest.get('sessionsRevoked') is not True or manifest.get('workPaused') is not True or manifest.get('includeImages',True) is not True \
            or not re.fullmatch(r'snapshot-\d{1,16}-\d{1,20}',manifest.get('sourceId','')):raise ValueError('invalid_profile_manifest')
    copied=inside(outer/'data'/APP/'wallpaper.sqlite3',root)
    if sha(copied)!=manifest['databaseSha256'] or copied.stat().st_size!=manifest['databaseBytes']:raise ValueError('changed_profile_database')
    snapshot=inside(source.parent/'database-snapshots'/manifest['sourceId']/'database.sqlite3',root)
    if sha(snapshot)!=manifest['sourceSha256'] or json.loads(inside(snapshot.parent/'receipt.json',root).read_text())['sha256']!=sha(snapshot):raise ValueError('changed_snapshot')
    def rows(path):
        with closing(sqlite3.connect(path.as_uri()+'?mode=ro',uri=True)) as db:
            if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('database_invalid')
            return db.execute('SELECT task_id,site,post_id,variant,format,destination,state,expected_bytes,committed_bytes,sha256,width,height FROM downloads ORDER BY task_id').fetchall()
    original,restored=rows(source),rows(copied)
    if len(original)!=2 or len(restored)!=2 or len({r[2] for r in original})!=1:raise ValueError('unexpected_tasks')
    images=set();hashes=set();physical=set()
    for row,copy in zip(original,restored):
        if row[:5]!=copy[:5] or row[6:]!=copy[6:] or row[1]!='yandere' or row[3:5]!=('original','jpeg') or row[6]!='completed' \
                or not 8*1024*1024<row[7]<=16*1024*1024 or row[8]!=row[7] \
                or not 0<row[10]<=16384 or not 0<row[11]<=16384 or row[10]*row[11]>64*1024*1024:raise ValueError('changed_original_task')
        filename=f'yandere-{row[2]}-original.jpg';a=inside(source.parent/'saved-previews'/filename,root);b=inside(copied.parent/'saved-previews'/filename,root)
        if row[5]!=str(a) or copy[5]!=str(b) or any(p.stat().st_size!=row[7] or sha(p)!=row[9] for p in (a,b)) \
                or (a.stat().st_dev,a.stat().st_ino)==(b.stat().st_dev,b.stat().st_ino) or b.stat().st_nlink!=1:raise ValueError('invalid_independent_image')
        backup=inside(snapshot.parent/'preview-backup'/f'task-{row[0]}.jpg',root)
        if sha(backup)!=row[9] or backup.stat().st_nlink!=1:raise ValueError('changed_backup_image')
        images.add(b);hashes.add(row[9]);physical.add((b.stat().st_dev,b.stat().st_ino))
    if len(hashes)!=1 or len(images)!=1 or len(physical)!=1 or manifest['imageBytes']!=sum(r[7] for r in original):raise ValueError('invalid_logical_image_count')
    if set((copied.parent/'saved-previews').iterdir())!=images or list(copied.parent.glob('wallpaper.sqlite3-*')) or list(outer.glob('*.pending')):raise ValueError('unexpected_restore_residue')
    with closing(sqlite3.connect(copied.as_uri()+'?mode=ro',uri=True)) as db:
        tables={'localFavorites':'local_favorites','searchHistory':'search_history','viewHistory':'view_history','savedSearches':'saved_searches','mirrorRecords':'account_mirror','syncRecords':'sync_operations','downloadRecords':'downloads'}
        counts={name:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for name,table in tables.items()}
        if counts!=manifest['summary'] or db.execute('SELECT count(*) FROM download_directory_permission').fetchone()!=(0,) \
                or db.execute('SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL').fetchone()!=(0,) \
                or db.execute("SELECT count(*) FROM downloads WHERE state IN ('pending','transferring')").fetchone()!=(0,):raise ValueError('active_or_changed_restored_data')
    if os.name=='posix' and (any(p.stat().st_mode&0o777!=0o700 for p in (outer,outer/'data',outer/'cache',outer/'config',copied.parent,copied.parent/'saved-previews')) \
            or any(p.stat().st_mode&0o777!=0o600 for p in (copied,outer/'receipt.json',*images))):raise ValueError('invalid_private_permissions')
    return {'passed':True,'records':2,'physical_images':1,'logical_bytes':manifest['imageBytes'],'image_bytes':original[0][7],
            'image_sha256':original[0][9],'source_snapshot_sha256':sha(snapshot),'creation_database_sha256':sha(copied),
            'source_image_preserved':True,'independent_copy':True,'permissions_and_sessions_revoked':True,'private_permissions':os.name=='posix','summary':counts}

def run(binary,output,resume=False):
    runtime=Path('.tools/runtime').resolve(strict=True);output=output.resolve(strict=True)
    if output.parent!=runtime or not output.name.startswith('original-large-download-ui-'):raise ValueError('dedicated_large_original_fixture_required')
    initial=json.loads((output/'report.json').read_text());proof=initial.get('file_audit',{})
    if initial.get('passed') is not True or proof.get('passed') is not True or proof.get('variant')!='original' or proof.get('format')!='jpeg' or proof.get('task_count')!=2 or not 8*1024*1024<proof.get('bytes',0)<=16*1024*1024:raise ValueError('verified_large_download_required')
    binary=binary.resolve(strict=True)
    with binary.open('rb') as f,mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as body:
        if any(body.find(marker)<0 for marker in (b'M0_SMOKE_START',b'recovery-profile-downloads-create')):raise ValueError('profile_smoke_required')
    suffix='-b' if resume else ''
    if resume and json.loads((output/'backup-report.json').read_text()).get('passed') is not False:raise ValueError('failed_backup_batch_required')
    desktop=require_unlocked_desktop();fixed=output/('backup-smoke'+suffix)
    if fixed.exists():raise ValueError('existing_backup_binary')
    shutil.copy2(binary,fixed);sources={}
    for name in ('scripts/measure_large_original_backup.py','scripts/webview-recovery-profile-smoke.js','src-tauri/src/lib.rs','src-tauri/src/storage/snapshots/files.rs','src-tauri/src/storage/snapshots/profiles.rs'):
        target=output/('backup-source'+suffix)/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);sources[name]=sha(target)
    for name in ('src/lib/snapshots.ts','scripts/snapshots.test.ts'):
        target=output/('backup-source'+suffix)/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);sources[name]=sha(target)
    env=os.environ.copy();env.update(GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:env[key]=str(output/name)
    result={'passed':False,'resumed_existing_snapshot':resume,'desktop':desktop,'binary_sha256':sha(fixed),'source_sha256':sources,'phases':[]}
    for mode in ('recovery-profile-downloads-create','recovery-profile-downloads-restore'):
        env['ANIMEWALLPAPER_SMOKE']=mode;require_unlocked_desktop();timeout=False
        log_path=output/(mode+suffix+'.log')
        with log_path.open('x') as log:
            process=subprocess.Popen([str(fixed)],env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
            try:process.wait(timeout=90)
            except subprocess.TimeoutExpired:timeout=True
            finally:
                if process.poll() is None:
                    os.killpg(process.pid,signal.SIGTERM)
                    try:process.wait(timeout=5)
                    except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
        receipts=[json.loads(line.removeprefix('M0_SMOKE ')) for line in log_path.read_text().splitlines() if line.startswith('M0_SMOKE ')]
        passed=not timeout and process.returncode==0 and len(receipts)==1 and receipts[0].get('passed') is True and receipts[0].get('stage')==mode+'-complete' and receipts[0].get('posts')==2
        result['phases'].append({'mode':mode,'passed':passed,'timeout':timeout,'exit_code':process.returncode,'receipts':receipts})
        if not passed:break
    if len(result['phases'])==2 and all(p['passed'] for p in result['phases']):
        try:
            result['audit']=audit(output)
            if result['audit']['image_sha256']!=proof['sha256']:raise ValueError('changed_initial_image')
        except (ValueError,OSError,sqlite3.Error,KeyError) as error:result['audit']={'passed':False,'error_type':type(error).__name__,'reason':str(error)}
    result['source_unchanged']=all(sha(Path(name))==digest for name,digest in sources.items()) and sha(fixed)==result['binary_sha256']
    result['passed']=result.get('audit',{}).get('passed') is True and result['source_unchanged']
    (output/('backup-report'+suffix+'.json')).write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n');return result

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--resume',action='store_true',help='本批先前备份已发布而界面失败时，只核验既有备份，不覆盖a证据')
    args=parser.parse_args();result=run(args.binary,args.output,args.resume);print(json.dumps(result,ensure_ascii=False,indent=2));raise SystemExit(0 if result['passed'] else 1)
