"""只改本批新XDG的固定规则夹具，验证64位身份操作与两次进程重启。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import sqlite3

from check_desktop import require_unlocked_desktop
from measure_downloads import require_download_artifact
from measure_recovery_selection import launch

ROOT=Path(__file__).resolve().parents[1]
APP='io.github.ChasYuan.animewallpaper'
BASE=9007199254740992
SOURCES=('scripts/measure_saved_integer.py','scripts/webview-saved-integer.js','scripts/saved_integer_validation_test.py',
         'src/App.svelte','src/lib/saved-search.ts','src/lib/contracts.ts','src/lib/local-integer.ts',
         'src-tauri/src/storage/searches.rs','src-tauri/src/storage/ipc_integer.rs','src-tauri/src/lib.rs')

def sha(path):
    with path.open('rb') as stream:return hashlib.file_digest(stream,'sha256').hexdigest()

def prepare_fixture(database):
    if database.is_symlink():raise ValueError('linked_saved_fixture')
    with closing(sqlite3.connect(database)) as db,db:
        rows=db.execute('SELECT search_id,name,spec,position FROM saved_searches ORDER BY position').fetchall()
        if [(row[0],row[1],row[3]) for row in rows]!=[(1,'甲',0),(2,'乙',1)] \
                or [json.loads(row[2]).get('tags') for row in rows]!=[['tattoo'],['seifuku']] \
                or db.execute('SELECT home_search_id FROM settings WHERE singleton=1').fetchone()!=(None,):
            raise ValueError('unexpected_saved_fixture')
        for table in ('downloads','local_favorites','account_mirror','sync_operations','view_history'):
            if db.execute('SELECT count(*) FROM '+table).fetchone()[0]:raise ValueError('unexpected_saved_fixture_business')
        version=db.execute('PRAGMA user_version').fetchone()[0]
        db.execute('UPDATE saved_searches SET search_id=search_id+?',(BASE,))
        db.execute("UPDATE sqlite_sequence SET seq=? WHERE name='saved_searches'",(BASE+2,))
        return {'second_spec':rows[1][2],'schema_version':version}

def audit(database,expected):
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('saved_database_invalid')
        rows=db.execute('SELECT search_id,name,spec,position FROM saved_searches ORDER BY position').fetchall()
        if [(row[0],row[1],row[3]) for row in rows]!=[(BASE+2,'乙',0),(BASE+3,'新增',1)] \
                or rows[0][2]!=expected['second_spec'] or json.loads(rows[1][2]).get('tags')!=[] \
                or db.execute('SELECT home_search_id FROM settings WHERE singleton=1').fetchone()!=(BASE+2,) \
                or db.execute("SELECT seq FROM sqlite_sequence WHERE name='saved_searches'").fetchone()!=(BASE+3,) \
                or db.execute('PRAGMA user_version').fetchone()[0]!=expected['schema_version']:
            raise ValueError('saved_rules_changed_or_rounded')
        counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('downloads','local_favorites','account_mirror','sync_operations','view_history')}
        if any(counts.values()):raise ValueError('saved_unrelated_business_write')
    return {'passed':True,'ids':[row[0] for row in rows],'home_id':BASE+2,'second_spec_bytes_preserved':True,'integrity':'ok','business_counts':counts}

def run(binary,output):
    binary=binary.resolve(strict=True);digest=require_download_artifact(binary)
    with binary.open('rb') as stream,mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as body:
        if body.find(b'ANIMEWALLPAPER_SAVED_INTEGER_V1')<0:raise ValueError('saved_integer_artifact_required')
    output=output.absolute();runtime=ROOT/'.tools/runtime'
    if output.parent!=runtime or runtime.resolve(strict=True)!=runtime or not output.name.startswith('saved-integer-') \
            or output.exists() or output.is_symlink():raise ValueError('new_saved_integer_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    if sha(fixed)!=digest or sha(binary)!=digest:raise ValueError('saved_integer_binary_changed')
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    sources={name:sha(ROOT/name) for name in SOURCES}
    for name in SOURCES:
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(ROOT/name,target)
        if sha(target)!=sources[name]:raise ValueError('saved_integer_source_changed')
    report={'passed':False,'desktop':desktop,'binary_sha256':digest,'source_sha256':sources,'phases':[]}
    database=output/'data'/APP/'wallpaper.sqlite3'
    try:
        for mode in ('saved-integer-seed','saved-integer-edit','saved-integer-restore'):
            result=launch(fixed,output,env,mode);report['phases'].append(result)
            if not result['passed']:raise ValueError('saved_integer_native_failed')
            if mode.endswith('-seed'):
                expected=prepare_fixture(database);(output/'fixture.json').write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n')
            else:report.setdefault('audits',[]).append(audit(database,expected))
        report['source_unchanged']=all(sha(ROOT/name)==digest for name,digest in sources.items())
        report['passed']=report['source_unchanged']
    except (ValueError,OSError,sqlite3.Error) as error:report['failure']=str(error) if isinstance(error,ValueError) else type(error).__name__
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return report

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,required=True);parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(0 if run(args.binary,args.output)['passed'] else 1)
