"""KDE启动下载核验规模：100条方法短验→1000条；保留生产250ms节奏，不联网。"""
import argparse
from contextlib import closing
import hashlib
import io
import json
import math
import mmap
import os
from pathlib import Path
import random
import shutil
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop
from measure_performance import percentile, sample_tree

APP = 'io.github.ChasYuan.animewallpaper'
PROTOCOL = b'ANIMEWALLPAPER_DOWNLOAD_RECOVERY_SCALE_V1'
SOURCES = ('scripts/measure_download_recovery_scale.py', 'scripts/webview-download-recovery-scale.js',
           'scripts/measure_performance.py', 'scripts/check_desktop.py', 'src-tauri/src/lib.rs',
           'src-tauri/src/recovery_scale_validation.rs', 'src-tauri/src/downloads/manager/recovery.rs',
           'src-tauri/src/downloads/manager.rs', 'src-tauri/src/downloads/manager/history.rs',
           'src-tauri/src/storage/download_tasks.rs', 'src-tauri/src/storage/download_tasks/history.rs',
           'src-tauri/src/storage.rs', 'src/lib/Downloads.svelte', 'src-tauri/Cargo.lock')


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require_binary(binary):
    with binary.open('rb') as source:
        if not os.fstat(source.fileno()).st_size:
            raise ValueError('recovery_scale_binary_required')
        with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as body:
            if any(body.find(marker) < 0 for marker in (PROTOCOL, b'M0_SMOKE_START', b'download-recovery-scale-init')):
                raise ValueError('recovery_scale_binary_required')


def finite(value, high=360000):
    return type(value) in (int, float) and math.isfinite(value) and 0 <= value <= high


def validate_metrics(value, count):
    if not isinstance(value, dict) or set(value) != {'count','samples','operations','framesMs','visible'} \
            or type(value['count']) is not int or value['count'] != count or value['visible'] is not True:
        return False
    samples, operations, frames = value['samples'], value['operations'], value['framesMs']
    if not isinstance(samples, list) or not 2 <= len(samples) <= 360:
        return False
    counters = ('checked','verified','missing','failed','skipped')
    previous_time, previous_checked = -1, -1
    for row in samples:
        if not isinstance(row, dict) or set(row) != {'atMs','running','incomplete',*counters} \
                or not finite(row['atMs']) or row['atMs'] <= previous_time \
                or type(row['running']) is not bool or type(row['incomplete']) is not bool \
                or any(type(row[key]) is not int or not 0 <= row[key] <= count for key in counters) \
                or row['checked'] < previous_checked \
                or row['verified'] + row['missing'] + row['failed'] != row['checked']:
            return False
        previous_time, previous_checked = row['atMs'], row['checked']
    first, final = samples[0], samples[-1]
    if not first['running'] or first['checked'] >= count/2 or final['running'] or final['incomplete'] \
            or final['checked'] != count-1 or final['verified'] != count-1 \
            or any(final[key] for key in ('missing','failed','skipped')):
        return False
    # 原250ms逐条等待：拒绝零delay替代或未完整覆盖扫描的回执。
    if final['atMs']-first['atMs'] < (count-1-first['checked'])*240:
        return False
    names = {'page','verify','review','cancel-review','ui-review','ui-cancel'}
    if not isinstance(operations, list) or not 6 <= len(operations) <= 256:
        return False
    seen = set()
    for operation in operations:
        if not isinstance(operation, dict) or set(operation) != {'name','elapsedMs','duringRecovery'} \
                or operation['name'] not in names or not finite(operation['elapsedMs']) \
                or type(operation['duringRecovery']) is not bool:
            return False
        if operation['duringRecovery']:
            seen.add(operation['name'])
    if seen != names or not isinstance(frames, list) or not 30 <= len(frames) <= 4000 \
            or any(not finite(frame) for frame in frames) \
            or any(b <= a for a,b in zip(frames,frames[1:])):
        return False
    return frames[-1] >= final['atMs']-2000


def seed(output, count):
    from PIL import Image
    root=output/'data'/APP; database=root/'wallpaper.sqlite3'; directory=root/'saved-previews'
    directory.mkdir(exist_ok=True)
    stream=io.BytesIO()
    Image.frombytes('RGB',(512,384),random.Random(20261016).randbytes(512*384*3)).save(stream,format='JPEG',quality=90)
    body=stream.getvalue(); sha=hashlib.sha256(body).hexdigest()
    with closing(sqlite3.connect(database)) as connection:
        if connection.execute('SELECT count(*) FROM downloads').fetchone() != (0,):
            raise ValueError('nonempty_scale_fixture')
        for post in range(1,count+1):
            path=directory/f'yandere-{post}-preview.jpg'
            with path.open('xb') as image:
                image.write(body)
            connection.execute("INSERT INTO downloads(site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification) VALUES('yandere',?1,?2,'completed',?3,?3,?4,512,384,0)", (post,str(path),len(body),sha))
        connection.commit()
        connection.execute('PRAGMA wal_checkpoint(TRUNCATE)')
    proof={'count':count,'bytes_per_image':len(body),'sha256':sha,'width':512,'height':384}
    (output/'fixture.json').write_text(json.dumps(proof,indent=2)+'\n')
    return proof


def audit(output, proof):
    root=output/'data'/APP; database=root/'wallpaper.sqlite3'; directory=root/'saved-previews'
    if any(path.is_symlink() for path in (root,database,directory)):
        raise ValueError('unsafe_scale_fixture')
    names={f'yandere-{post}-preview.jpg' for post in range(1,proof['count']+1)}
    if {path.name for path in directory.iterdir()} != names:
        raise ValueError('scale_image_set_changed')
    for path in directory.iterdir():
        if path.is_symlink() or not path.is_file() or path.stat().st_size != proof['bytes_per_image'] or digest(path) != proof['sha256']:
            raise ValueError('scale_image_changed')
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchone() != ('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('scale_database_invalid')
        rows=connection.execute('SELECT task_id,post_id,destination,state,needs_verification,sha256,expected_bytes,committed_bytes,width,height,error_code FROM downloads ORDER BY task_id').fetchall()
        for post,row in enumerate(rows,1):
            if row != (post,post,str(directory/f'yandere-{post}-preview.jpg'),'completed',0,proof['sha256'],proof['bytes_per_image'],proof['bytes_per_image'],512,384,None):
                raise ValueError('scale_task_changed')
        if len(rows) != proof['count'] or connection.execute("SELECT seq FROM sqlite_sequence WHERE name='downloads'").fetchone() != (proof['count'],):
            raise ValueError('scale_task_count_changed')
        for table in ('account_mirror','sync_operations','local_favorites','view_history'):
            if connection.execute('SELECT count(*) FROM '+table).fetchone() != (0,):
                raise ValueError('scale_unrelated_data_changed')
    return {'passed':True,'count':len(rows),'all_image_sha256':proof['sha256'],'integrity':'ok','foreign_keys':'ok','no_unrelated_business_writes':True}


def launch(binary, output, env, mode, count):
    env=env.copy();env.update(ANIMEWALLPAPER_SMOKE=mode,ANIMEWALLPAPER_SMOKE_RECOVERY_COUNT=str(count))
    samples=[];known=set();started=time.monotonic(); timed_out=False
    with (output/(mode+'.log')).open('w') as log:
        process=subprocess.Popen([str(binary)],env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        try:
            end=started+(40 if mode.endswith('-init') else count*.32+30)
            while process.poll() is None and time.monotonic()<end:
                stats,pss=sample_tree(process.pid,known)
                samples.append({'at_ms':(time.monotonic()-started)*1000,'pss_bytes':pss,
                                'rss_bytes':sum(item['rss_bytes'] for item in stats.values()),
                                'processes':[dict(pid=pid,start_ticks=start,**item) for (pid,start),item in stats.items()]})
                time.sleep(.5)
            timed_out=process.poll() is None
        finally:
            if process.poll() is None:
                os.killpg(process.pid,signal.SIGTERM)
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
    (output/(mode+'-resources.json')).write_text(json.dumps(samples,indent=2)+'\n')
    lines=(output/(mode+'.log')).read_text().splitlines()
    receipts=[json.loads(line.removeprefix('M0_SMOKE ')) for line in lines if line.startswith('M0_SMOKE ')]
    receipt=receipts[0] if len(receipts)==1 else None
    passed=not timed_out and process.returncode==0 and isinstance(receipt,dict) and receipt.get('passed') is True and receipt.get('stage')==mode+'-complete'
    if passed and not mode.endswith('-init'):
        passed=validate_metrics(receipt.get('recoveryScale'),count)
    pss=[row['pss_bytes'] for row in samples if row['pss_bytes'] is not None]
    return {'passed':passed,'exit_code':process.returncode,'timed_out':timed_out,'receipt':receipt,
            'resources':{'samples':len(samples),'missing_pss':len(samples)-len(pss),'peak_pss_bytes':max(pss,default=None),
                         'first_pss_median_bytes':percentile(pss[:10],.5),'last_pss_median_bytes':percentile(pss[-10:],.5),
                         'peak_rss_bytes':max((row['rss_bytes'] for row in samples),default=None)}}


def run(binary,output,count,method=None):
    if type(count) is not int or count not in (100,1000):
        raise ValueError('invalid_scale_count')
    binary=binary.resolve(strict=True);require_binary(binary)
    runtime=Path(__file__).resolve().parents[1]/'.tools/runtime';output=output.resolve()
    if output.parent != runtime.resolve() or not output.name.startswith('download-recovery-scale-'):
        raise ValueError('dedicated_scale_output_required')
    binary_sha=digest(binary)
    sources={name:digest(Path(name)) for name in SOURCES}
    if count==1000:
        if method is None:raise ValueError('successful_short_method_required')
        short=json.loads(method.read_text())
        short_metrics=short.get('scan',{}).get('receipt',{}).get('recoveryScale')
        if short.get('passed') is not True or short.get('count')!=100 or short.get('binary_sha256')!=binary_sha or short.get('source_sha256')!=sources \
                or short.get('audit',{}).get('passed') is not True or not validate_metrics(short_metrics,100):
            raise ValueError('matching_short_method_required')
    import importlib
    importlib.import_module('PIL.Image')  # 缺少既有依赖时须在启动窗口前拒绝。
    if shutil.disk_usage(runtime).free < count*1024*1024+binary.stat().st_size+128*1024*1024:
        raise ValueError('insufficient_dedicated_fixture_space')
    desktop=require_unlocked_desktop();output.mkdir(exist_ok=False,mode=0o700)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    for name in SOURCES:
        saved=output/'source'/name;saved.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,saved)
    env=os.environ.copy();env.update(GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for variable,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache'),('XDG_STATE_HOME','state')]:
        path=output/name;path.mkdir(mode=0o700);env[variable]=str(path)
    report={'passed':False,'count':count,'desktop':desktop,'binary_sha256':binary_sha,'source_sha256':sources,
            'scope':'same smoke binary / unchanged production startup recovery; synthetic 512x384 JPEG files; isolated XDG; no network, physical input, cold-disk or whole-app performance budget'}
    report['init']=launch(fixed,output,env,'download-recovery-scale-init',count)
    if report['init']['passed']:
        proof=seed(output,count);report['fixture']=proof
        report['scan']=launch(fixed,output,env,'download-recovery-scale',count)
        try:report['audit']=audit(output,proof)
        except (ValueError,OSError,sqlite3.Error) as error:report['audit']={'passed':False,'error_type':type(error).__name__}
        report['passed']=report['scan']['passed'] and report['audit']['passed']
    report['source_unchanged']=all(digest(Path(name))==sha for name,sha in sources.items()) and digest(fixed)==binary_sha
    report['passed'] &= report['source_unchanged']
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--count',type=int,choices=(100,1000),required=True)
    parser.add_argument('--method',type=Path)
    args=parser.parse_args();report=run(args.binary,args.output,args.count,args.method)
    print(json.dumps({'passed':report['passed'],'count':args.count,'init':report['init']['passed'],'scan':report.get('scan',{}).get('passed'),'audit':report.get('audit',{}).get('passed')}))
    raise SystemExit(0 if report['passed'] else 1)
