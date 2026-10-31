"""隔离KDE下载历史清理与重启验收；不联网、不读取或清理日常数据。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
from check_desktop import require_unlocked_desktop

PROTOCOL=b'ANIMEWALLPAPER_DOWNLOAD_HISTORY_SMOKE_V1'
REFRESH_PROTOCOL=b'ANIMEWALLPAPER_DOWNLOAD_HISTORY_CLEAR_REFRESH_V1'
FOCUS_PROTOCOL=b'ANIMEWALLPAPER_DOWNLOAD_HISTORY_REVIEW_FOCUS_V1'
APP='io.github.ChasYuan.animewallpaper'


def require_binary(binary):
    with binary.open('rb') as source:
        if not os.fstat(source.fileno()).st_size:raise ValueError('history_smoke_binary_required')
        with mmap.mmap(source.fileno(),0,access=mmap.ACCESS_READ) as body:
            if any(body.find(marker)<0 for marker in (PROTOCOL,REFRESH_PROTOCOL,FOCUS_PROTOCOL)):raise ValueError('history_smoke_binary_required')


def audit(output,restarted=False):
    root=output/'data'/APP
    database=root/'wallpaper.sqlite3';directory=root/'saved-previews'
    if any(path.is_symlink() for path in (output/'data',root,database,directory)):
        raise ValueError('unsafe_history_fixture')
    expected=range(1,6 if restarted else 5)
    names={f'yandere-{post}-preview.jpg' for post in expected}
    files=list(directory.iterdir())
    if {path.name for path in files}!=names or any(path.is_symlink() or not path.is_file() for path in files):
        raise ValueError('history_image_set_changed')
    hashes={}
    for path in files:
        if not 0<path.stat().st_size<=1024*1024:raise ValueError('history_image_budget')
        body=path.read_bytes()
        if path.name=='yandere-3-preview.jpg':
            if body!=b'preserve-unresolved-file':raise ValueError('history_unresolved_file_changed')
        elif not body.startswith(b'\xff\xd8\xff') or not body.endswith(b'\xff\xd9'):
            raise ValueError('history_image_changed')
        hashes[path.name]=hashlib.sha256(body).hexdigest()
    proof=root/'download-history-fixture.json'
    if proof.is_symlink() or not proof.is_file() or proof.stat().st_size>4096:
        raise ValueError('history_file_proof_missing')
    if json.loads(proof.read_text())!=hashes:raise ValueError('history_original_file_changed')
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchone()!=('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('history_database_invalid')
        rows=connection.execute('SELECT task_id,post_id,state,needs_verification FROM downloads ORDER BY task_id').fetchall()
        if restarted:
            if len(rows)!=2 or rows[0][0:3]!=(3,3,'paused') or rows[1]!=(5,5,'completed',0):
                raise ValueError('history_restart_records_invalid')
        elif rows!=[(3,3,'paused',1)]:raise ValueError('history_unresolved_record_changed')
        sequence=connection.execute("SELECT seq FROM sqlite_sequence WHERE name='downloads'").fetchone()
        if sequence!=(5 if restarted else 4,):raise ValueError('history_id_watermark_changed')
        if connection.execute('SELECT count(*) FROM account_mirror').fetchone()!=(0,) \
                or connection.execute('SELECT count(*) FROM sync_operations').fetchone()!=(0,):
            raise ValueError('history_unrelated_data_changed')
    return {'passed':True,'task_ids':[row[0] for row in rows],'image_count':len(files),
            'file_sha256':hashes,'database_integrity':'ok','task_id_high_watermark':sequence[0],
            'unresolved_record_and_file_preserved':True,'images_preserved':True,'no_partial_files':True}


def run(binary,output):
    binary=binary.resolve(strict=True);require_binary(binary)
    runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
    output=output.resolve()
    if output.parent!=runtime.resolve() or not output.name.startswith('download-history-'):
        raise ValueError('dedicated_history_output_required')
    desktop=require_unlocked_desktop()
    output.mkdir(exist_ok=False,mode=0o700)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed);require_binary(fixed)
    sources={}
    for name in ('scripts/measure_download_history.py','scripts/webview-download-history-smoke.js',
                 'src/lib/Downloads.svelte','src/lib/download-state.ts','src-tauri/src/downloads/manager/history.rs',
                 'src-tauri/src/history_list_validation.rs',
                 'src-tauri/src/downloads/manager/history_smoke.rs','src-tauri/src/downloads/manager/recovery.rs','src-tauri/src/storage/download_tasks/history.rs',
                 'src-tauri/src/storage/download_tasks.rs','src-tauri/src/storage.rs','src-tauri/src/lib.rs'):
        saved=output/'source'/name;saved.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,saved)
        sources[name]=hashlib.sha256(saved.read_bytes()).hexdigest()
    env=os.environ.copy();env.update(GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for variable,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache'),('XDG_STATE_HOME','state')]:
        directory=output/name;directory.mkdir();env[variable]=str(directory)
    phases=[];audits=[]
    for mode in ('download-history','download-history-restart'):
        env['ANIMEWALLPAPER_SMOKE']=mode;timed_out=False
        log_path=output/(mode+'.log')
        with log_path.open('w') as log:
            process=subprocess.Popen([str(fixed)],env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
            try:
                try:process.wait(timeout=55)
                except subprocess.TimeoutExpired:timed_out=True
            finally:
                if process.poll() is None:
                    try:os.killpg(process.pid,signal.SIGTERM)
                    except ProcessLookupError:pass
                try:process.wait(timeout=3)
                except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
        receipts=[json.loads(line.removeprefix('M0_SMOKE ')) for line in log_path.read_text().splitlines() if line.startswith('M0_SMOKE ')]
        receipt=receipts[0] if len(receipts)==1 else None
        passed=not timed_out and process.returncode==0 and isinstance(receipt,dict) and receipt.get('passed') is True and receipt.get('stage')==mode+'-complete'
        phase={'mode':mode,'passed':passed,'exit_code':process.returncode,'timed_out':timed_out,'receipt':receipt}
        phases.append(phase)
        if not passed:break
        try:audits.append(audit(output,mode.endswith('-restart')))
        except (ValueError,OSError,sqlite3.Error):
            phase['passed']=False;phase['audit_failed']=True;break
        if len(audits)==2 and any(audits[1]['file_sha256'].get(name)!=digest for name,digest in audits[0]['file_sha256'].items()):
            phase['passed']=False;phase['audit_failed']=True;break
    report={'schema_version':1,'passed':len(phases)==2 and all(phase['passed'] for phase in phases),
            'desktop':desktop,'binary_sha256':hashlib.sha256(fixed.read_bytes()).hexdigest(),'source_sha256':sources,
            'phases':phases,'audits':audits,'scope':'isolated synthetic download records and actual JPEG/sentinel files; visible KDE WebView programmatic events; no network, daily data, physical input or other platforms'}
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();result=run(args.binary,args.output)
    print(json.dumps({'passed':result['passed'],'phases':[{key:phase[key] for key in ('mode','passed','exit_code','timed_out')} for phase in result['phases']]}))
    raise SystemExit(0 if result['passed'] else 1)
