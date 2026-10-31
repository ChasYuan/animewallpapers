"""相同smoke构建的30秒对照／持续回环下载；不是源站或最终性能预算。"""
import argparse
from contextlib import closing
import hashlib
import json
import math
import mmap
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop
from collect_environment import collect
from measure_performance import sample_tree, percentile, summarize_frames

APP='io.github.ChasYuan.animewallpaper'
PROTOCOL=b'ANIMEWALLPAPER_LOCAL_COMPETITION_V1'
SOURCES=('scripts/measure_competition_local.py','scripts/webview-competition-local.js',
         'scripts/measure_performance.py','scripts/check_desktop.py','scripts/collect_environment.py',
         'src-tauri/src/lib.rs','src-tauri/src/competition.rs','src-tauri/src/resources.rs',
         'src-tauri/src/resources/competition.rs','src-tauri/src/providers/sample.rs',
         'src-tauri/src/downloads/manager.rs','src-tauri/src/downloads.rs',
         'src/lib/Preview.svelte','src/lib/VirtualGrid.svelte','src/lib/preview-queue.ts','src-tauri/Cargo.lock')

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def number(value, high=60000):return type(value) in (float,int) and math.isfinite(value) and 0<=value<=high

def validate(report, control):
    if not isinstance(report,dict) or report.get('passed') is not True or report.get('stage')!='competition-complete':return False
    value=report.get('localCompetition')
    if not isinstance(value,dict) or set(value)!={'control','fixture','samples','server','operations'} or value['control'] is not control:return False
    fixture=value['fixture'];count=0 if control else 2
    if not isinstance(fixture,dict) or set(fixture)!={'taskIds','bytes','sha256'} \
            or type(fixture['bytes']) is not int or not 160000<=fixture['bytes']<=512000 \
            or not isinstance(fixture['taskIds'],list) or len(fixture['taskIds'])!=count \
            or any(type(n) is not int or n<=0 for n in fixture['taskIds']) or len(set(fixture['taskIds']))!=count \
            or not isinstance(fixture['sha256'],str) or len(fixture['sha256'])!=64 or any(c not in '0123456789abcdef' for c in fixture['sha256']):return False
    server=value['server']
    if not isinstance(server,dict) or set(server)!={'requests','failed'} or server['failed'] is not False \
            or not isinstance(server['requests'],list) or len(server['requests'])!=count:return False
    for row in server['requests']:
        if not isinstance(row,dict) or set(row)!={'startedMs','finishedMs','bytes'} \
                or any(type(v) is not int or v<0 for v in row.values()) \
                or not 10000<=row['finishedMs']-row['startedMs']<=20000 or row['bytes']!=fixture['bytes']:return False
    if count==2 and server['requests'][1]['startedMs']<server['requests'][0]['finishedMs']:return False
    samples=value['samples']
    if not isinstance(samples,list) or not 200<=len(samples)<=600:return False
    previous=-1;first=None;sustained=False
    for sample in samples:
        if not isinstance(sample,dict) or set(sample)!={'atMs','active','reading','receivedBytes','completed'} \
                or not number(sample['atMs']) or not previous<sample['atMs']<=previous+1000 \
                or any(type(sample[k]) is not int or not 0<=sample[k]<=count for k in ('active','reading','completed')) \
                or sample['reading']>sample['active'] or type(sample['receivedBytes']) is not int or not 0<=sample['receivedBytes']<=fixture['bytes']*2:return False
        previous=sample['atMs']
        if sample['active']==2:
            if first is None:first=sample
            sustained |= sample['atMs']-first['atMs']>=10000 and sample['receivedBytes']>first['receivedBytes']
        else:first=None
        if control and (sample['active'] or sample['completed'] or sample['receivedBytes']):return False
    if samples[-1]['atMs']<29000 or samples[-1]['active'] or samples[-1]['completed']!=count or not control and not sustained:return False
    operations=value['operations']
    if not isinstance(operations,list) or len(operations)!=4:return False
    if {o.get('name') for o in operations if isinstance(o,dict)}!={'page','settings-open','settings-close','activity'}:return False
    if any(not isinstance(o,dict) or set(o)!={'name','elapsedMs','active'} or not number(o['elapsedMs'],10000) or type(o['active']) is not int or o['active']!=count for o in operations):return False
    phases=report.get('phases')
    if not isinstance(phases,list) or len(phases)!=1 or phases[0].get('name')!='local-competition':return False
    frames=phases[0].get('timestampsMs')
    ready=report.get('readyMs')
    return isinstance(frames,list) and 100<=len(frames)<=10000 and all(number(f,120000) for f in frames) \
        and all(b>a for a,b in zip(frames,frames[1:])) and 30000<=frames[-1]-frames[0]<=40000 \
        and number(ready) and 0<=frames[0]-ready<=1000 and abs(frames[-1]-ready-samples[-1]['atMs'])<=1500

def audit(output, metrics, control):
    root=output/'data'/APP;database=root/'wallpaper.sqlite3';directory=root/'saved-previews'
    if database.is_symlink() or directory.is_symlink():raise ValueError('unsafe_competition_data')
    with closing(sqlite3.connect(database.resolve().as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('invalid_database')
        rows=db.execute('SELECT task_id,post_id,destination,state,needs_verification,sha256,expected_bytes,committed_bytes,width,height,error_code,variant,format FROM downloads ORDER BY task_id').fetchall()
        if control:
            if rows or directory.exists() and list(directory.iterdir()):raise ValueError('control_wrote_downloads')
        else:
            proof=metrics['fixture']; names={f'yandere-{id}-sample.jpg' for id in (8000001,8000002)}
            if len(rows)!=2 or {Path(r[2]).name for r in rows}!=names or {r[0] for r in rows}!=set(proof['taskIds']) or {p.name for p in directory.iterdir()}!=names:raise ValueError('invalid_file_set')
            for row in rows:
                expected=directory/f'yandere-{row[1]}-sample.jpg'
                if row[2:]!=(str(expected),'completed',0,proof['sha256'],proof['bytes'],proof['bytes'],512,384,None,'sample','jpeg') \
                        or expected.is_symlink() or not expected.is_file() or sha(expected)!=proof['sha256'] or expected.stat().st_size!=proof['bytes']:raise ValueError('download_receipt_mismatch')
        for table in ('account_mirror','sync_operations','local_favorites','view_history'):
            if db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,):raise ValueError('unrelated_business_write')
    return {'passed':True,'completed':len(rows),'integrity':'ok','foreign_keys':'ok','file_sha256':None if control else metrics['fixture']['sha256']}

def run(binary,output,control,refresh_hz):
    binary=binary.resolve(strict=True);output=output.resolve()
    runtime=Path('.tools/runtime').resolve(strict=True)
    if output.exists() or output.parent!=runtime or not output.name.startswith('competition-local-'):raise ValueError('dedicated_output_required')
    with binary.open('rb') as f, mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as body:
        if any(body.find(marker)<0 for marker in (PROTOCOL,b'M1_PERFORMANCE',b'start_local_competition')):raise ValueError('competition_smoke_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed);binary_sha=sha(fixed)
    sources={name:sha(Path(name)) for name in SOURCES}
    for name in SOURCES:
        destination=output/'source'/name;destination.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,destination)
    env=os.environ.copy();env.update(ANIMEWALLPAPER_SMOKE='competition-local',ANIMEWALLPAPER_COMPETITION_CONTROL='1' if control else '0',GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache'),('XDG_STATE_HOME','state')]:
        target=output/name;target.mkdir(mode=0o700);env[key]=str(target)
    environment=collect(include_display=True)
    (output/'environment.json').write_text(json.dumps(environment,ensure_ascii=False,indent=2)+'\n')
    samples=[];known=set();previous_ticks={};started=time.monotonic();last=started;tickrate=os.sysconf('SC_CLK_TCK')
    with (output/'webview.log').open('w') as log:
        process=subprocess.Popen([str(fixed)],env=env,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        try:
            while process.poll() is None and time.monotonic()-started<85:
                now=time.monotonic();stats,pss=sample_tree(process.pid,known)
                delta=sum(max(0,v['ticks']-previous_ticks.get(k,0)) for k,v in stats.items())
                samples.append({'atMs':(now-started)*1000,'pssBytes':pss,'cpuPercent':delta/tickrate/(now-last)*100 if now>last else 0,
                                'processes':[dict(pid=pid,start_ticks=start,**s) for (pid,start),s in stats.items()]})
                last=now;previous_ticks={k:v['ticks'] for k,v in stats.items()};time.sleep(.5)
            timeout=process.poll() is None
        finally:
            if process.poll() is None:os.killpg(process.pid,signal.SIGTERM)
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
    lines=(output/'webview.log').read_text().splitlines();receipts=[json.loads(l.removeprefix('M1_PERFORMANCE ')) for l in lines if l.startswith('M1_PERFORMANCE ')]
    report={'passed':False,'control':control,'desktop':desktop,'binary_sha256':binary_sha,'source_sha256':sources,'exit_code':process.returncode,'timeout':timeout,'receipts':receipts,
            'scope':'synthetic SVG grid / generated JPEG over throttled loopback; production task coordinator / shared background slot; not source-CDN, physical input, final presentation or full budget'}
    report['metrics_valid']=len(receipts)==1 and validate(receipts[0],control)
    if report['metrics_valid']:
        try:report['audit']=audit(output,receipts[0]['localCompetition'],control)
        except (ValueError,OSError,sqlite3.Error) as error:report['audit']={'passed':False,'error_type':type(error).__name__,'reason':str(error)}
        report['frames']=summarize_frames(receipts[0]['phases'][0]['timestampsMs'],refresh_hz)
    pss=[s['pssBytes'] for s in samples if s['pssBytes'] is not None]
    report['resources']={'samples':len(samples),'pss_missing':len(samples)-len(pss),'pss_peak_bytes':max(pss,default=None),'cpu_p95_percent':percentile([s['cpuPercent'] for s in samples],.95)}
    report['source_unchanged']=sha(fixed)==binary_sha and all(sha(Path(name))==digest for name,digest in sources.items())
    report['passed']=not timeout and process.returncode==0 and report['metrics_valid'] and report.get('audit',{}).get('passed') is True and report['source_unchanged']
    (output/'resources.json').write_text(json.dumps(samples,indent=2)+'\n');(output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));parser.add_argument('--output',type=Path,required=True);parser.add_argument('--control',action='store_true');parser.add_argument('--refresh-hz',type=float,required=True)
    args=parser.parse_args();result=run(args.binary,args.output,args.control,args.refresh_hz)
    print(json.dumps({k:result[k] for k in ('passed','control','metrics_valid','exit_code','timeout','resources')},ensure_ascii=False));raise SystemExit(0 if result['passed'] else 1)
