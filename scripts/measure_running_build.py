"""先在私有目录替换启动路径，再核对实际运行文件SHA／帮助显示；不读日常数据。"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop
from measure_backup_scale import artifact, sha, RUNTIME
from measure_instance import stop
from package_trial import running_build_information, ROOT

SOURCES=('src-tauri/src/build_identity.rs','src-tauri/src/lib.rs','src-tauri/src/main.rs',
         'src/App.svelte','src/lib/build-identity.ts','src/lib/text.ts','src/app.css',
         'scripts/webview-running-build.js','scripts/measure_running_build.py',
         'scripts/package_trial.py','scripts/package_trial_test.py')


def valid_receipt(receipt,digest):
    return (isinstance(receipt,dict) and receipt.get('passed') is True
            and receipt.get('stage')=='running-build-complete' and receipt.get('posts')==7
            and receipt.get('mode')=='offline' and receipt.get('decoded')==0
            and receipt.get('connection')=='sha256:'+digest and receipt.get('alert')=='')


def run(binary,output):
    binary=binary.resolve(strict=True);output=output.resolve()
    artifact(binary,('M0_SMOKE_START','ANIMEWALLPAPER_RUNNING_BUILD_V1','ANIMEWALLPAPER_BUILD_INFO_V1'))
    if output.parent!=RUNTIME.resolve() or not output.name.startswith('running-build-') or output.exists():
        raise ValueError('new_dedicated_running_build_output_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    copied=output/'anime-wallpaper-smoke';original=output/'running-original'
    shutil.copy2(binary,copied);expected=sha(copied)
    version=json.loads((ROOT/'package.json').read_text())['version']
    cli=running_build_information(copied,version)
    if cli['sha256']!=expected:raise ValueError('copied_identity_changed')
    sources={name:sha(ROOT/name) for name in SOURCES}
    for name in SOURCES:
        target=output/'source'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(ROOT/name,target)
    environment=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1',ANIMEWALLPAPER_SMOKE='running-build')
    for key,name in (('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')):
        path=output/name;path.mkdir();environment[key]=str(path)
    log_path=output/'running-build.log';process=None;failure=None;replaced=False
    try:
        with log_path.open('w+') as log:
            process=subprocess.Popen([str(copied)],cwd=ROOT,env=environment,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
            until=time.monotonic()+25
            while 'M0_SMOKE_STAGE running-build-ready' not in log_path.read_text(errors='replace'):
                if process.poll() is not None or time.monotonic()>until:raise ValueError('running_build_not_ready')
                time.sleep(.05)
            copied.rename(original)
            copied.write_bytes(b'not-the-running-program\n')
            (output/'replacement.ready').write_bytes(b'ready\n');replaced=True
            process.wait(timeout=25)
    except (ValueError,OSError,subprocess.TimeoutExpired) as error:
        failure=type(error).__name__+(':'+str(error) if isinstance(error,ValueError) else '')
    finally:
        if process is not None and process.poll() is None:stop(process)
    receipts=[json.loads(line.removeprefix('M0_SMOKE ')) for line in log_path.read_text(errors='replace').splitlines() if line.startswith('M0_SMOKE ')]
    receipt=receipts[0] if len(receipts)==1 else None
    report={'passed':failure is None and process is not None and process.returncode==0 and valid_receipt(receipt,expected),
            'desktop':desktop,'binary_sha256':expected,'cli':cli,'receipt':receipt,'path_replaced_before_help':replaced,
            'exit_code':process.returncode if process is not None else None,'failure':failure,'sources_sha256':sources}
    try:
        if not replaced or sha(original)!=expected or sha(copied)==expected:raise ValueError('running_file_not_preserved')
        databases=list((output/'data').glob('*/wallpaper.sqlite3'))
        if len(databases)!=1:raise ValueError('database_count')
        with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as db:
            if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('database_invalid')
            counts={name:db.execute('SELECT count(*) FROM '+name).fetchone()[0] for name in ('downloads','local_favorites','account_mirror','sync_operations')}
            if any(counts.values()):raise ValueError('unexpected_business_write')
        report['audit']={'passed':True,'original_sha256':sha(original),'replacement_sha256':sha(copied),'business_rows':counts,'quick_check':'ok','foreign_key_errors':0}
    except (ValueError,OSError,sqlite3.Error) as error:
        report['passed']=False;report['audit']={'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(report,ensure_ascii=False,indent=2));return 0 if report['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output))
