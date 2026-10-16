"""仅诊断子进程启用上游libpas状态日志，复用原滚动场景和采样，不干预分配或回收。"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import stat
import time
import measure_performance as performance
from pas_probe import Parser,summarize,MAX_LOG


def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()


def run(binary,output,duration=60,refresh_hz=160):
    if duration not in (60,600):raise ValueError('unsupported_pas_duration')
    controls=['WebKitPasStatusReporter','WebKitMallocForceEnabled','WebKitSystemHeapOverrideEnablement','LD_PRELOAD']
    if any(name in os.environ for name in controls) or any(name.startswith('Malloc') for name in os.environ):raise ValueError('existing_allocator_controls_preserved')
    output=output.resolve();binary=binary.resolve(strict=True)
    if output.exists():raise ValueError('existing_pas_measurement_preserved')
    sources={name:(Path(__file__).parent/name).read_bytes() for name in ['pas_probe.py','measure_pas.py']}
    if any(len(body)>65536 for body in sources.values()):raise ValueError('pas_source_budget')
    parser=Parser();offset=0;maximum=0
    old_sampler=performance.sample_tree
    def tracked(pid,known):
        nonlocal offset,maximum
        tree,pss=old_sampler(pid,known)
        log=output/'webview.log'
        try:metadata=log.lstat()
        except FileNotFoundError:return tree,pss
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_size>MAX_LOG or metadata.st_size<offset:raise ValueError('pas_log_budget_or_replaced')
        maximum=max(maximum,metadata.st_size)
        descriptor=os.open(log,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
        with os.fdopen(descriptor,'rb') as source:
            opened=os.fstat(source.fileno())
            if (opened.st_dev,opened.st_ino)!=(metadata.st_dev,metadata.st_ino):raise ValueError('pas_log_identity_changed')
            source.seek(offset);body=source.read(MAX_LOG-offset+1)
        offset+=len(body)
        if offset>MAX_LOG:raise ValueError('pas_log_budget')
        parser.feed(body,time.time()*1000,tree)
        return tree,pss
    failure=None;result=None
    os.environ['WebKitPasStatusReporter']='2';performance.sample_tree=tracked
    try:result=performance.run(binary,output,refresh_hz,scenario='stability',duration_seconds=duration,instrumentation='light',dom_cohort=True)
    except (OSError,ValueError,KeyError,TypeError):failure='pas_measurement_incomplete'
    finally:
        performance.sample_tree=old_sampler;os.environ.pop('WebKitPasStatusReporter',None)
    try:summary=summarize(parser.records,duration)
    except (ValueError,KeyError,TypeError):
        summary={'coverage':False,'groups':[]};failure='pas_coverage_data_invalid'
    audit={'passed':False}
    if result==0:
        try:
            audit=performance.inspect_workflow_database(output/'runtime',False,False)
            database=output/'runtime/data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3'
            with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
                counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ['account_mirror','downloads','sync_operations']}
                counts['active_sessions']=db.execute('SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL').fetchone()[0]
            audit.update(counts);audit['passed']=audit['passed'] and all(count==0 for count in counts.values())
        except (OSError,ValueError,sqlite3.Error):audit={'passed':False,'reason':'pas_business_audit_unavailable'}
    if not output.is_dir():raise ValueError('pas_no_output')
    for name,body in sources.items():
        with (output/name).open('xb') as source:source.write(body)
    summary.update(schema_version=1,requested_reporter_level=2,requested_duration_seconds=duration,invalid_blocks=parser.invalid_blocks,
                   unbound_blocks=parser.unbound_blocks,incomplete_last_block=parser.current is not None,
                   observed_log_bytes=maximum,native_log_limit_bytes=MAX_LOG,pas_log='webview.log',performance_passed=result==0,
                   failure=failure,database_audit=audit,
                   sampler_sources={name:sha(output/name) for name in ['pas_probe.py','measure_pas.py']})
    summary['passed']=result==0 and summary['coverage'] and audit['passed'] and failure is None
    (output/'pas-report.json').write_text(json.dumps(summary,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'passed':summary['passed'],'coverage':summary['coverage'],'invalid_blocks':parser.invalid_blocks,
                      'groups':[{key:group[key] for key in ['role','samples','coverage','early','late']} for group in summary['groups']]},ensure_ascii=False))
    return 0 if summary['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--duration-seconds',type=int,choices=[60,600],default=60)
    parser.add_argument('--refresh-hz',type=float,default=160)
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output,args.duration_seconds,args.refresh_hz))
