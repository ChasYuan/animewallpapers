"""仅全新XDG：正常历史夹具退出后改为大ID，再以真实IPC／界面验证两次重启。"""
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
from measure_downloads import require_download_artifact

ROOT=Path(__file__).resolve().parents[1]
APP='io.github.ChasYuan.animewallpaper'
BASE=9007199254740992
SOURCES=('scripts/measure_history_integer.py','scripts/webview-history-integer.js','src/lib/history-page.ts',
         'src/lib/ViewHistory.svelte','src/lib/SearchHistory.svelte','src/lib/contracts.ts',
         'src-tauri/src/storage/history.rs','src-tauri/src/storage/viewed.rs','src-tauri/src/storage/ipc_integer.rs',
         'src-tauri/src/history_list_validation.rs','src-tauri/src/lib.rs')

def sha(path):
    with path.open('rb') as stream:return hashlib.file_digest(stream,'sha256').hexdigest()

def prepare_fixture(database):
    if database.is_symlink():raise ValueError('linked_history_fixture')
    with closing(sqlite3.connect(database)) as db,db:
        searches=db.execute('SELECT history_id,spec FROM search_history ORDER BY history_id').fetchall()
        views=db.execute('SELECT history_id,site,post_id,snapshot FROM view_history ORDER BY history_id DESC').fetchall()
        if len(searches)!=25 or len(views)!=25 or any(not 0<row[0]<1_000_000 for row in searches+views):
            raise ValueError('unexpected_history_fixture')
        specs=[json.loads(row[1]) for row in searches]
        if {tuple(spec.get('tags',[])) for spec in specs}!={(f'history_fixture_{i}',) for i in range(1,26)} \
                or any(spec.get('site')!='yandere' for spec in specs) \
                or {row[2] for row in views}!=set(range(1,26)) \
                or any(row[1]!='yandere' for row in views):raise ValueError('unexpected_history_fixture')
        db.execute('UPDATE search_history SET history_id=history_id+?',(BASE,))
        db.execute('UPDATE view_history SET history_id=history_id+?',(BASE,))
        for index,row in enumerate(views[:2]):
            post=json.loads(row[3]);post['postId']=BASE+1-index
            if index==0:post['aggregateScore']=-9223372036854775808
            db.execute('UPDATE view_history SET post_id=?,snapshot=? WHERE history_id=?',
                       (post['postId'],json.dumps(post,ensure_ascii=False),row[0]+BASE))
        for table in ('search_history','view_history'):
            maximum=db.execute('SELECT max(history_id) FROM '+table).fetchone()[0]
            db.execute('UPDATE sqlite_sequence SET seq=? WHERE name=?',(maximum,table))
        return {'specs':sorted(json.dumps(spec,sort_keys=True) for spec in specs),
                'views':[list(row) for row in db.execute('SELECT history_id,site,post_id,snapshot FROM view_history ORDER BY history_id')],
                'database_user_version':db.execute('PRAGMA user_version').fetchone()[0]}

def audit(database,expected):
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('history_database_invalid')
        views=[list(row) for row in db.execute('SELECT history_id,site,post_id,snapshot FROM view_history ORDER BY history_id')]
        searches=db.execute('SELECT history_id,spec FROM search_history').fetchall()
        if views!=expected['views'] or len(searches)!=25 or len({row[0] for row in searches})!=25 \
                or any(not BASE<row[0]<=9223372036854775807 for row in searches) \
                or sorted(json.dumps(json.loads(row[1]),sort_keys=True) for row in searches)!=expected['specs']:
            raise ValueError('history_records_changed_or_rounded')
        if db.execute('PRAGMA user_version').fetchone()[0]!=expected['database_user_version']:raise ValueError('history_schema_changed')
        counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('posts','local_favorites','account_mirror','sync_operations','downloads','saved_searches')}
        if any(counts.values()):raise ValueError('history_unrelated_business_write')
    big=[json.loads(row[3]) for row in views if row[2]>9007199254740991]
    if len(big)!=2 or {post['postId'] for post in big}!={BASE,BASE+1} \
            or any(type(post['postId']) is not int or type(post['aggregateScore']) is not int for post in big) \
            or not any(post['aggregateScore']==-9223372036854775808 for post in big):raise ValueError('history_snapshot_numeric_format_changed')
    return {'passed':True,'searches':25,'views':25,'numeric_database_snapshots_preserved':True,
            'large_adjacent_post_ids_preserved':True,'integrity':'ok','unrelated_business_counts':counts}

def run(binary,output):
    binary=binary.resolve(strict=True);digest=require_download_artifact(binary)
    with binary.open('rb') as stream:
        import mmap
        with mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as body:
            if body.find(b'ANIMEWALLPAPER_HISTORY_INTEGER_V1')<0:raise ValueError('history_integer_artifact_required')
    output=output.absolute();runtime=ROOT/'.tools/runtime'
    if output.parent!=runtime or runtime.resolve(strict=True)!=runtime or not output.name.startswith('history-integer-') \
            or output.exists() or output.is_symlink():raise ValueError('new_history_integer_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    if sha(fixed)!=digest or sha(binary)!=digest:raise ValueError('history_integer_binary_changed')
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    sources={name:sha(ROOT/name) for name in SOURCES}
    report={'passed':False,'desktop':desktop,'binary_sha256':digest,'source_sha256':sources,'phases':[]}
    database=output/'data'/APP/'wallpaper.sqlite3'
    try:
        for mode in ('history-integer-seed','history-integer-read','history-integer-restore'):
            result=launch(fixed,output,env,mode);report['phases'].append(result)
            if not result['passed']:raise ValueError('history_integer_native_failed')
            if mode.endswith('-seed'):
                expected=prepare_fixture(database)
                (output/'fixture.json').write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n')
            else:report.setdefault('audits',[]).append(audit(database,expected))
        report['source_unchanged']=all(sha(ROOT/name)==digest for name,digest in sources.items())
        report['passed']=report['source_unchanged']
    except (ValueError,OSError,sqlite3.Error,RuntimeError) as cause:report['error']=str(cause)
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return report

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,required=True);parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(0 if run(args.binary,args.output)['passed'] else 1)
