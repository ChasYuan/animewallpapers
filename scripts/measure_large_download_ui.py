"""仅生成JPEG／合成进度：核对16MiB原JPEG进度与历史清理，文件独立保留。"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
from check_desktop import require_unlocked_desktop
from measure_backup_scale import APP, FILE_BYTES, RUNTIME, artifact, dedicated_output, sha, valid_seed
from measure_recovery_selection import launch

SOURCES = ('scripts/measure_large_download_ui.py','scripts/webview-large-download-history.js',
           'scripts/webview-download-progress-smoke.js','src-tauri/src/lib.rs',
           'src-tauri/src/downloads/manager/progress.rs','src-tauri/examples/backup_scale_probe.rs',
           'src/lib/download-state.ts','src/lib/Downloads.svelte','src-tauri/src/downloads/manager/history.rs',
           'src-tauri/src/storage/download_tasks/history.rs','src-tauri/Cargo.lock','package-lock.json')


def require_artifacts(binary, generator):
    artifact(binary, ('M0_SMOKE_START','ANIMEWALLPAPER_DOWNLOAD_PROGRESS_LARGE_V1','ANIMEWALLPAPER_LARGE_DOWNLOAD_HISTORY_V1'))
    artifact(generator, ('ANIMEWALLPAPER_BACKUP_SCALE_V1',))


def valid_phase(phase, stage, connection):
    receipt = phase.get('receipt')
    return (not phase.get('timed_out') and phase.get('exit_code') == 0
            and isinstance(receipt,dict) and receipt.get('passed') is True
            and receipt.get('stage') == stage and receipt.get('posts') == 2
            and receipt.get('connection') == connection)


def audit(root, seed):
    database = root/'data'/APP/'wallpaper.sqlite3'
    images = root/'data'/APP/'saved-previews'
    expected = {f'yandere-{post}-original.jpg' for post in (1,2)}
    if images.is_symlink() or {p.name for p in images.iterdir()} != expected:
        raise ValueError('large_download_image_set')
    for image in images.iterdir():
        if image.is_symlink() or not image.is_file() or image.stat().st_size != FILE_BYTES or sha(image) != seed['sha256']:
            raise ValueError('large_download_image_changed')
    with closing(sqlite3.connect(database.resolve().as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA integrity_check').fetchone() != ('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('large_download_database_invalid')
        for table in ('downloads','local_favorites','view_history','account_mirror','sync_operations'):
            if db.execute('SELECT count(*) FROM '+table).fetchone() != (0,):
                raise ValueError('large_download_unexpected_rows')
        if db.execute("SELECT seq FROM sqlite_sequence WHERE name='downloads'").fetchone() != (2,):
            raise ValueError('large_download_sequence_changed')
    return {'passed':True,'files_preserved':2,'bytes_preserved':2*FILE_BYTES,'sha256':seed['sha256'],
            'history_rows':0,'integrity':'ok','foreign_key_errors':0,'download_sequence_preserved':True}


def run(binary, generator, output):
    binary=binary.resolve(strict=True);generator=generator.resolve(strict=True)
    require_artifacts(binary,generator)
    output=dedicated_output(output)
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700)
    fixed=output/'anime-wallpaper-smoke';probe=output/'generator'
    shutil.copy2(binary,fixed);shutil.copy2(generator,probe)
    require_artifacts(fixed,probe)
    sources={name:sha(Path(name)) for name in SOURCES}
    for name in SOURCES:
        target=output/'source'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target)
    seed=json.loads(subprocess.run([str(probe),str(output),'2'],capture_output=True,text=True,check=True,timeout=30).stdout)
    if not valid_seed(seed,2):raise ValueError('invalid_large_download_seed')
    report={'passed':False,'desktop':desktop,'seed':seed,'binary_sha256':sha(fixed),'generator_sha256':sha(probe),'source_sha256':sources}
    def environment(root):
        env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
        for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
            (root/name).mkdir(exist_ok=True);env[key]=str(root/name)
        return env
    progress=output/'progress';progress.mkdir(mode=0o700)
    env=environment(progress);env['ANIMEWALLPAPER_DOWNLOAD_PROGRESS_LARGE']='1'
    report['progress']=launch(fixed,progress,env,'download-progress')
    report['progress']['passed']=valid_phase(report['progress'],'download-progress-complete','synthetic-large-progress-orphan-visible-dom')
    env=environment(output);env['ANIMEWALLPAPER_BACKUP_SCALE_HISTORY']='1'
    report['history']=launch(fixed,output,env,'backup-scale')
    report['history']['passed']=valid_phase(report['history'],'large-history-complete','generated-large-jpeg-history-ui')
    try:report['audit']=audit(output,seed)
    except (ValueError,OSError,sqlite3.Error) as error:report['audit']={'passed':False,'error_type':type(error).__name__,'reason':str(error)}
    report['sources_unchanged']=all(sha(Path(name))==value for name,value in sources.items())
    report['passed']=report['progress']['passed'] and report['history']['passed'] and report['audit']['passed'] and report['sources_unchanged']
    report['scope']=__doc__+'；非真实网络传输、实体输入或资源预算验收'
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--probe',type=Path,default=Path('.tools/target/release/examples/backup_scale_probe'))
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();report=run(args.binary,args.probe,args.output)
    print(json.dumps(report,ensure_ascii=False,indent=2));raise SystemExit(0 if report['passed'] else 1)
