"""在全新隔离安装目录更换本机阶段包；不移动runtime，不读取日常数据。"""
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
from package_trial import LAUNCHER, LEGACY_LAUNCHER, ROOT, require_release, sha


def bundle_files(root):
    root=root.resolve(strict=True)
    manifest_path=root/'manifest.json'
    if manifest_path.is_symlink() or not manifest_path.is_file() or manifest_path.stat().st_size>1024*1024:
        raise ValueError('invalid_trial_manifest')
    manifest=json.loads(manifest_path.read_text())
    if not isinstance(manifest,dict):raise ValueError('invalid_trial_manifest')
    files=manifest.get('files')
    if not isinstance(files,dict) or not 1<=len(files)<=200 \
            or not {'animewallpapers','run.sh','binary.sha256'}<=files.keys():
        raise ValueError('invalid_trial_files')
    for name,digest in files.items():
        if not isinstance(name,str) or name.startswith('/') or '\\' in name \
                or any(part in ('','..','.') for part in name.split('/')) or name.split('/')[0]=='runtime' \
                or not isinstance(digest,str) or not re.fullmatch(r'[a-f0-9]{64}',digest):
            raise ValueError('unsafe_trial_file')
        path=root/name
        if any(parent.is_symlink() for parent in (path,*path.parents) if parent!=root and parent.is_relative_to(root)) \
                or not path.is_file() or path.stat().st_size>128*1024*1024 or sha(path)!=digest:
            raise ValueError('trial_file_changed')
    if (root/'run.sh').read_text() not in (LAUNCHER, LEGACY_LAUNCHER) \
            or (root/'binary.sha256').read_text()!=sha(root/'animewallpapers')+'  animewallpapers\n':
        raise ValueError('unrecognized_trial_launcher')
    return {**files,'manifest.json':sha(manifest_path)}


def copy_program(source,target,files):
    for name in files:
        destination=target/name;destination.parent.mkdir(parents=True,exist_ok=True)
        shutil.copy2(source/name,destination)


def database_ready(path, versions=(20,)):
    if not path.is_file():return False
    try:
        with closing(sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)) as db:
            return db.execute('PRAGMA user_version').fetchone() in [(version,) for version in versions]
    except sqlite3.Error:return False


def state(path):
    with closing(sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('upgrade_database_invalid')
        return {'settings':db.execute('SELECT rating,theme,density,show_info FROM settings').fetchone(),
                'preference':db.execute('SELECT variant FROM download_preferences').fetchone(),
                'favorite':db.execute("SELECT site,post_id FROM local_favorites WHERE post_id=42").fetchall(),
                'download':db.execute('SELECT state,revision,needs_verification,destination FROM downloads WHERE task_id=900').fetchone(),
                'downloads_count':db.execute('SELECT count(*) FROM downloads').fetchone()[0],
                'account_rows':db.execute('SELECT count(*) FROM account_mirror').fetchone()[0],
                'sync_rows':db.execute('SELECT count(*) FROM sync_operations').fetchone()[0],
                'personal':personal_state(db),'accounts':account_state(db)}


def account_state(db):
    return {
        'sessions':db.execute('SELECT site,remote_user_id,generation FROM account_read_sessions ORDER BY site').fetchall(),
        'scans':db.execute('SELECT scan_id,site,remote_user_id,generation,coverage,next_page,state FROM account_scans ORDER BY scan_id').fetchall(),
        'seen':db.execute('SELECT scan_id,post_id FROM account_scan_seen ORDER BY scan_id,post_id').fetchall(),
        'mirrors':db.execute('SELECT site,remote_user_id,post_id,my_vote,favorite,snapshot,snapshot_rating,last_scan_id,needs_verification,observation_revision FROM account_mirror ORDER BY site,remote_user_id,post_id').fetchall(),
        'operations':db.execute('SELECT operation_id,site,remote_user_id,post_id,target_vote,base_vote,state,revision FROM sync_operations ORDER BY operation_id').fetchall(),
    }


def seed_account_data(db):
    # 全新测试库中的虚构账号／业务元数据，不是认证凭据；不请求任何源站。
    db.execute("UPDATE account_read_sessions SET remote_user_id=CASE site WHEN 'yandere' THEN 101 ELSE 303 END,generation=7")
    db.executemany('INSERT INTO account_scans(scan_id,site,remote_user_id,generation,coverage,next_page,state) VALUES (?,?,?,?,?,?,?)',[
        (61,'yandere',101,7,'filtered',3,'scanning'),(62,'yandere',202,6,'unfiltered',4,'complete'),(63,'konachan',303,7,'filtered',2,'scanning')])
    db.executemany('INSERT INTO account_scan_seen VALUES (?,?)',[(61,42),(62,43),(63,43)])
    for site,user,post,scan in [('yandere',101,p,61) for p in range(42,49)]+[('yandere',202,43,62),('konachan',303,43,63)]:
        snapshot=json.dumps({'site':site,'postId':post,'width':1920,'height':1080,'uploader':'offline-upgrade','contentRating':'safe','aggregateScore':2,'tags':['private_fixture']},separators=(',',':'))
        db.execute('INSERT INTO account_mirror(site,remote_user_id,post_id,my_vote,favorite,snapshot,snapshot_rating,last_scan_id,needs_verification,observation_revision) VALUES (?,?,?,3,1,?,\'safe\',?,0,10)',(site,user,post,snapshot,scan))
    for post,status in zip(range(42,49),('pending','submitting','unknown','confirmed','conflict','paused','failed')):
        db.execute("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state,revision) VALUES ('yandere',101,?,0,3,?,20)",(post,status))
    db.executemany("INSERT INTO sync_operations(site,remote_user_id,post_id,target_vote,base_vote,state,revision) VALUES (?,?,?,0,3,'pending',20)",[('yandere',202,49),('konachan',303,50)])


def recovered_account_state(baseline):
    # 只允许这些既定启动恢复变更；元数据、账号归属、目标／基准及其他终态必须逐项保留。
    return {**baseline,
        'sessions':[(site,None,generation) for site,_,generation in baseline['sessions']],
        'scans':[(*row[:-1],'paused' if row[-1]=='scanning' else row[-1]) for row in baseline['scans']],
        'mirrors':[(*row[:-2],1,row[-1]+1) if row[0:3] in [('yandere',101,43),('yandere',101,44)] else row for row in baseline['mirrors']],
        'operations':[(*row[:-2],'unknown' if row[-2]=='submitting' else 'paused',row[-1]+1) if row[-2] in ('pending','submitting') else row for row in baseline['operations']],
    }


def personal_state(db):
    last,home=db.execute('SELECT last_search,home_search_id FROM settings').fetchone()
    return {'last_search':json.loads(last) if last else None,'home_search_id':home,
            'saved_searches':[(id,name,json.loads(spec),position) for id,name,spec,position in db.execute('SELECT search_id,name,spec,position FROM saved_searches ORDER BY position,search_id')],
            # 成功启动会提升最近查询的历史ID；比较顺序与查询语义，不把正常提升误判为数据丢失。
            'search_history':[json.loads(row[0]) for row in db.execute('SELECT spec FROM search_history ORDER BY history_id DESC')],
            'view_history':[(id,site,post_id,json.loads(snapshot)) for id,site,post_id,snapshot in db.execute('SELECT history_id,site,post_id,snapshot FROM view_history ORDER BY history_id DESC')]}


def seed_personal_data(db):
    def spec(tag):
        return json.dumps({'site':'yandere','rating':'safe','page':1,'limit':24,
                           'tags':[tag],'excludedTags':[],'width':None,'height':None,
                           'aspectRatio':None,'aggregateScore':None,'sort':'latest',
                           'direction':'desc','discovery':{'kind':'latest'}},separators=(',',':'))
    first,second=spec('tattoo'),spec('landscape')
    db.execute('INSERT INTO saved_searches(search_id,name,spec,position) VALUES (701,?,?,0)',('升级保留首页',first))
    db.execute('INSERT INTO saved_searches(search_id,name,spec,position) VALUES (702,?,?,1)',('升级保留规则',second))
    db.execute('UPDATE settings SET last_search=?,home_search_id=701',(first,))
    db.execute('DELETE FROM search_history')
    db.executemany('INSERT INTO search_history(spec) VALUES (?)',[(second,),(first,)])
    snapshot=json.dumps({'site':'yandere','postId':42,'width':1920,'height':1080,
                         'uploader':'offline-upgrade','contentRating':'safe','aggregateScore':2,
                         'tags':['upgrade_history']},ensure_ascii=False,separators=(',',':'))
    db.execute("INSERT INTO view_history(history_id,site,post_id,snapshot) VALUES (801,'yandere',42,?)",(snapshot,))


def run(previous,candidate,output,with_account_data=False):
    previous=previous.resolve(strict=True);candidate=candidate.resolve(strict=True);output=output.resolve()
    if output.parent!=(ROOT/'.tools/runtime').resolve() or not output.name.startswith('trial-upgrade-'):
        raise ValueError('dedicated_upgrade_output_required')
    old_files=bundle_files(previous);new_files=bundle_files(candidate)
    require_release(previous/'animewallpapers',require_current=False)
    require_release(candidate/'animewallpapers')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    install=output/'install';install.mkdir(mode=0o700);copy_program(previous,install,old_files)
    database=install/'runtime/data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3'
    report={'passed':False,'scope':__doc__+'; own-PID visible native windows, no physical input; test processes stopped with SIGTERM',
            'desktop':desktop,'previous_sha256':old_files['animewallpapers'],'candidate_sha256':new_files['animewallpapers'],'phases':[]}
    processes=[]
    # 启动器自行设置全部XDG路径；从其他工作目录运行以覆盖相对路径问题。
    environment=dict(os.environ);environment.pop('ANIMEWALLPAPER_SMOKE',None)

    def launch(label):
        log=(output/(label+'.log')).open('w+')
        try:
            process=subprocess.Popen(['bash',str(install/'run.sh')],cwd=output,env=environment,
                                     stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
            processes.append(process);wait_ready(process,log,native=True)
            until=time.monotonic()+5
            while not database_ready(database, (19,20) if label == 'previous' else (20,)):
                if process.poll() is not None or time.monotonic()>until:raise ValueError('upgrade_database_not_ready')
                time.sleep(.05)
            stop(process)
        finally:log.close()

    try:
        launch('previous')
        directory=database.parent/'saved-previews';directory.mkdir(exist_ok=True)
        partial=directory/'.download-task-900.part';partial.write_bytes(b'upgrade-partial-preserved')
        with closing(sqlite3.connect(database)) as db:
            db.execute("UPDATE settings SET rating='safe',theme='dark',density='compact',show_info=0")
            db.execute("UPDATE download_preferences SET variant='jpeg'")
            db.execute("INSERT INTO posts VALUES ('yandere',42,1920,1080,'offline-upgrade','safe',2)")
            db.execute("INSERT INTO local_favorites(site,post_id) VALUES ('yandere',42)")
            seed_personal_data(db)
            db.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,needs_verification) VALUES (900,'yandere',42,?,'transferring',1)",
                       (str(directory/'yandere-42-preview.jpg'),))
            if with_account_data:seed_account_data(db)
            db.commit()
        baseline=state(database);runtime=install/'runtime'
        identities={str(p.relative_to(install)):(p.stat().st_dev,p.stat().st_ino) for p in runtime.rglob('*') if p.is_dir()}
        shutil.copytree(runtime,output/'backup')
        backup=state(output/'backup/data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3')
        if backup!=baseline:raise ValueError('upgrade_backup_changed')
        partial_hash=sha(partial);copy_program(candidate,install,new_files)
        if any(sha(install/name)!=digest for name,digest in new_files.items()):raise ValueError('upgrade_program_copy_changed')
        for label in ('candidate','candidate-restart'):
            launch(label);current=state(database)
            expected={**baseline,'download':('paused',baseline['download'][1]+1,1,baseline['download'][3]),
                      'accounts':recovered_account_state(baseline['accounts'])}
            if current!=expected or sha(partial)!=partial_hash:raise ValueError('upgrade_data_not_preserved')
            if any((install/name).stat().st_dev!=value[0] or (install/name).stat().st_ino!=value[1] for name,value in identities.items()):
                raise ValueError('upgrade_runtime_identity_changed')
            report['phases'].append({'name':label,'settings_favorite_preference_preserved':True,'pending_paused_once':True,
                                     'saved_searches_home_and_histories_preserved':True,
                                     'account_state_preserved_and_permissions_revoked':with_account_data,
                                     'partial_preserved':True,'runtime_identity_preserved':True,'integrity':'ok','foreign_key_errors':0})
        if bundle_files(previous)!=old_files or bundle_files(candidate)!=new_files:raise ValueError('upgrade_source_bundle_changed')
        if state(output/'backup/data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3')!=baseline:raise ValueError('upgrade_backup_changed')
        report.update(passed=True,source_packages_unchanged=True,backup_preserved=True,
                      account_rows=baseline['account_rows'],sync_rows=baseline['sync_rows'],synthetic_account_fixture=with_account_data,
                      not_tested=['GUI close event','full runtime relocation','active recovery-profile selection','real accounts or real downloads','physical input or cross-platform upgrade'])
    finally:
        for process in processes:stop(process)
        (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return 0 if report['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--previous',type=Path,required=True);parser.add_argument('--candidate',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--with-account-data',action='store_true',help='在新隔离测试库加入虚构镜像／未决队列，验证保留与撤权，不认证或联网')
    args=parser.parse_args();raise SystemExit(run(args.previous,args.candidate,args.output,args.with_account_data))
