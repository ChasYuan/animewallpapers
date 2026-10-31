"""在全新XDG验证v1大整数导入、分页、精确单条／批量取消及重启导出。"""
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

APP='io.github.ChasYuan.animewallpaper'
A=9007199254740993
B=9007199254740992
MAXIMUM=9223372036854775807
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()

def audit(output):
    root=output/'data'/APP;folder=root/'collection-exports'
    files=list(folder.iterdir())
    if len(files)!=3 or any(path.is_symlink() or not path.is_file() or path.suffix!='.json' for path in files):raise ValueError('integer_export_residue')
    complete=[];remaining=[]
    for path in files:
        value=json.loads(path.read_bytes())
        if set(value)!={'format','version','items'} or value['format']!='anime-wallpaper.local-favorites' or type(value['version']) is not int or value['version']!=1:raise ValueError('integer_archive_format')
        items=value['items']
        if any(type(row['postId']) is not int or type(row['aggregateScore']) is not int or set(row)!={'site','postId','width','height','uploader','contentRating','aggregateScore','tags'} for row in items):raise ValueError('v1_integer_format_changed')
        keys={(row['site'],row['postId']) for row in items}
        if len(items)==27:
            if keys!={('yandere',id) for id in [A,B,MAXIMUM,*range(1,24)]}|{('konachan',A)} or next(row for row in items if row['postId']==MAXIMUM)['aggregateScore']!=-9223372036854775808:raise ValueError('full_i64_range_lost')
            complete.append(sha(path))
        elif len(items)==23:
            if keys!={('yandere',id) for id in range(2,24)}|{('konachan',A)}:raise ValueError('wrong_neighbor_removed')
            remaining.append(sha(path))
        else:raise ValueError('integer_archive_count')
        if os.name=='posix' and path.stat().st_mode&0o777!=0o600:raise ValueError('integer_file_permissions')
    if len(complete)!=1 or len(remaining)!=2 or len(set(remaining))!=1:raise ValueError('integer_restart_export_changed')
    with closing(sqlite3.connect((root/'wallpaper.sqlite3').as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('integer_database_invalid')
        favorite=set(db.execute('SELECT site,post_id FROM local_favorites').fetchall())
        if favorite!={('yandere',id) for id in range(2,24)}|{('konachan',A)}:raise ValueError('wrong_database_identity')
        if db.execute('SELECT count(*) FROM posts').fetchone()!=(27,) or db.execute('SELECT aggregate_score FROM posts WHERE site=? AND post_id=?',('yandere',MAXIMUM)).fetchone()!=(-9223372036854775808,):raise ValueError('metadata_removed_or_rounded')
        if any(db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,) for table in ('account_mirror','sync_operations','downloads','view_history')):raise ValueError('unexpected_business_work')
    return {'passed':True,'v1_full_range_numeric_file_preserved':True,'original_archive_sha256':complete[0],'remaining_archive_sha256':remaining[0],'remaining_favorites':23,'retained_post_metadata':27,'other_site_same_id_preserved':True,'private_files':True,'database_integrity':'ok','account_sync_download_view_unchanged':True}

def run(binary,output):
    runtime=Path('.tools/runtime').resolve(strict=True);output=output.resolve();binary=binary.resolve(strict=True)
    if output.parent!=runtime or not output.name.startswith('local-integer-'):raise ValueError('dedicated_integer_fixture_required')
    body=binary.read_bytes()
    if b'M0_SMOKE_START' not in body or b'local-integer-import' not in body:raise ValueError('integer_smoke_binary_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    sources={}
    for name in ('scripts/measure_local_integer.py','scripts/webview-local-integer.js','src-tauri/src/lib.rs','src-tauri/src/storage.rs','src-tauri/src/storage/favorites.rs','src-tauri/src/storage/import.rs','src-tauri/src/storage/ipc_integer.rs','src-tauri/src/storage/export.rs','src/lib/LocalFavorites.svelte','src/lib/favorite-import.ts','src/lib/SavedPostViewer.svelte','src/lib/local-integer.ts','src/lib/contracts.ts','src/lib/text.ts','scripts/local-integer.test.ts'):
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);sources[name]=sha(target)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    result={'passed':False,'desktop':desktop,'binary_sha256':sha(fixed),'source_sha256':sources,'phases':[]}
    try:
        for mode in ('local-integer-import','local-integer-restore'):
            phase=launch(fixed,output,env,mode);result['phases'].append(phase)
            if not phase['passed']:raise ValueError('integer_gui_failed')
        result['audit']=audit(output);result['passed']=True
    except (ValueError,OSError,sqlite3.Error) as error:result['error']={'type':type(error).__name__,'reason':str(error)}
    result['source_unchanged']=all(sha(Path(name))==digest for name,digest in sources.items());result['passed']=result['passed'] and result['source_unchanged']
    (output/'report.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n');return result

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));p.add_argument('--output',type=Path,required=True)
    args=p.parse_args();r=run(args.binary,args.output);print(json.dumps(r,ensure_ascii=False,indent=2));raise SystemExit(0 if r['passed'] else 1)
