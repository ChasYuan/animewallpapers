"""默认保存偏好／重启／不可用提示的本机功能冒烟；保存路由采用合成替身，不联网。"""
import argparse
from contextlib import closing
import json
import os
import re
from pathlib import Path
import shutil
import sqlite3
from check_desktop import require_unlocked_desktop
from measure_backup_scale import artifact, sha, APP, RUNTIME
from measure_recovery_selection import launch

SOURCES=('scripts/measure_download_preference.py','scripts/webview-download-preference.js',
         'src/lib/download-preference.ts','src/lib/Downloads.svelte','src/lib/ImageViewer.svelte',
         'src/lib/contracts.ts','src/lib/text.ts','src-tauri/src/lib.rs','src-tauri/src/storage.rs',
         'src-tauri/src/storage/download_preferences.rs','src-tauri/migrations/019-download-preference.sql')


def run(binary,output):
    binary=binary.resolve(strict=True);output=output.resolve()
    artifact(binary,('M0_SMOKE_START','ANIMEWALLPAPER_DOWNLOAD_PREFERENCE_UI_V1','get_download_preference'))
    if output.parent!=RUNTIME.resolve() or not output.name.startswith('download-preference-'):
        raise ValueError('dedicated_preference_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    sources={name:sha(Path(name)) for name in SOURCES}
    for name in SOURCES:
        target=output/'source'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    report={'passed':False,'desktop':desktop,'binary_sha256':sha(fixed),'source_sha256':sources,'phases':[],'scope':__doc__}
    for mode,count in [('download-preference',4),('download-preference-restart',1)]:
        phase=launch(fixed,output,env,mode)
        routes=re.findall(r'^SMOKE_DOWNLOAD_ROUTE_(preview|sample|jpeg|original)$',(output/(mode+'.log')).read_text(),re.M)
        expected=['jpeg'] if mode.endswith('restart') else ['sample','sample','preview','jpeg']
        phase['routes']=routes
        phase['passed']=phase['passed'] and phase['receipt'].get('posts')==count \
            and phase['receipt'].get('connection')=='synthetic-save-routing-real-preference-storage' and routes==expected
        report['phases'].append(phase)
        if not phase['passed']:break
    database=output/'data'/APP/'wallpaper.sqlite3'
    try:
        with closing(sqlite3.connect(database.resolve().as_uri()+'?mode=ro',uri=True)) as db:
            if db.execute('PRAGMA integrity_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('preference_database_invalid')
            if db.execute('SELECT singleton,variant FROM download_preferences').fetchall()!=[(1,'jpeg')]:raise ValueError('preference_not_retained')
            if db.execute('PRAGMA user_version').fetchone()!=(20,):raise ValueError('preference_schema_missing')
            for table in ('downloads','local_favorites','account_mirror','sync_operations'):
                if db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,):raise ValueError('preference_unrelated_write')
        report['audit']={'passed':True,'schema':20,'preference':'jpeg','integrity':'ok','foreign_key_errors':0,'real_downloads':0}
    except (OSError,ValueError,sqlite3.Error) as error:report['audit']={'passed':False,'error_type':type(error).__name__,'reason':str(error)}
    report['sources_unchanged']=all(sha(Path(name))==value for name,value in sources.items())
    report['passed']=len(report['phases'])==2 and all(x['passed'] for x in report['phases']) and report['audit']['passed'] and report['sources_unchanged']
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return 0 if report['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output))
