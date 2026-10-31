"""本次WebView进程树的可执行／非可执行驻留自然观察；不改JIT／缓存或分配器。"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import time
import measure_performance as performance
from inspect_process_memory import inspect


def summarize(records, duration):
    rows=[]
    for record in records:
        candidates=[p for p in record.get('processes',[]) if p['role']=='webview' and p.get('mappings') is not None]
        if len(candidates)==1:rows.append({**candidates[0],'atMs':record['atMs']})
    identities={(r['pid'],r['start_ticks']) for r in rows}
    coverage=(len(identities)==1 and len(rows)>=math.ceil(duration/10*.75)
              and rows[-1]['atMs']-rows[0]['atMs']>=duration*650
              and max((b['atMs']-a['atMs'] for a,b in zip(rows,rows[1:])),default=0)<=21500)
    result={'coverage':coverage,'valid_samples':len(rows),'unknown_samples':len(records)-len(rows),
            'read_calls':len(records),'p95_read_ms':performance.percentile([r['readMs'] for r in records],.95),
            'scope':'bounded non-atomic double scans with stable mapping layout; no addresses/names retained; executable permissions do not identify all JIT allocations'}
    if coverage:
        window=(rows[-1]['atMs']-rows[0]['atMs'])/4
        early=[r for r in rows if r['atMs']<=rows[0]['atMs']+window]
        late=[r for r in rows if r['atMs']>=rows[-1]['atMs']-window]
        result['windows']={}
        for name in ('executable','non_executable'):
            a=performance.percentile([r['mappings']['groups'][name]['pss_bytes'] for r in early],.5)
            b=performance.percentile([r['mappings']['groups'][name]['pss_bytes'] for r in late],.5)
            result['windows'][name]={'early_median_pss_bytes':a,'late_median_pss_bytes':b,'delta_bytes':b-a}
        total=performance.percentile([r['mappings']['total_pss_bytes'] for r in late],.5)-performance.percentile([r['mappings']['total_pss_bytes'] for r in early],.5)
        executable=result['windows']['executable']['delta_bytes']
        result['total_delta_bytes']=total
        result['executable_signal_supported']=total>0 and executable>=10*1024*1024 and executable/total>=.7
    return result


def run(binary, output, duration, refresh_hz, pause_webview=False):
    if duration not in (60,600):raise ValueError('mapping_duration_required')
    if any(name.startswith('JSC_') or name.startswith('Malloc') or name in ('LD_PRELOAD','WebKitPasStatusReporter','WebKitMallocForceEnabled','WebKitSystemHeapOverrideEnablement') for name in os.environ):
        raise ValueError('existing_engine_controls_preserved')
    output=output.resolve()
    sources={name:(Path(__file__).parent/name).read_bytes() for name in ('measure_mapping_residency.py','inspect_process_memory.py')}
    records=[];next_read=0.;target=None;origin=time.monotonic();base=performance.sample_tree
    def tracked(pid,known):
        nonlocal next_read,target
        tree,pss=base(pid,known)
        now=time.monotonic()
        candidates=[identity for identity,stat in tree.items() if stat['role']=='webview']
        if target is None and len(candidates)==1:target=candidates[0]
        if now>=next_read and target is not None:
            next_read=now+10
            began=time.monotonic()
            try:record=inspect(pid,output/'measured-release',include_mappings=True,
                               mapping_identity=target,observed_tree=tree,pause_mappings=pause_webview)
            except (OSError,ValueError,IndexError):record={'processes':[]}
            records.append({**record,'atMs':(now-origin)*1000,'readMs':(time.monotonic()-began)*1000})
        return tree,pss
    performance.sample_tree=tracked
    try:result=performance.run(binary,output,refresh_hz,scenario='stability',duration_seconds=duration,instrumentation='light')
    finally:performance.sample_tree=base
    summary=summarize(records,duration)
    summary['mapping_scope']='single_pinned_webview'
    summary['snapshot_mode']='pidfd_stopped_target' if pause_webview else 'natural'
    pauses=[p['mapping_diagnostics'] for record in records for p in record.get('processes',[])
            if p.get('mapping_diagnostics',{}).get('stop_observed')]
    summary['pause_count']=len(pauses)
    summary['max_pause_ms']=max((p['pause_ms'] for p in pauses),default=None)
    pause_safe=not pause_webview or (len(pauses)==len(records) and all(p.get('resume_observed') is True and p['pause_ms']<=100 for p in pauses))
    summary['pause_gate_passed']=pause_safe
    if pause_webview:
        summary['scope']='target threads briefly stopped via pidfd; layout double scanned; other processes and kernel page accounting remain non-atomic; diagnostic pauses cannot prove presentation or input budgets'
    summary['role_read_ms']={role:{
        'samples':len(rows),
        'p95':performance.percentile([r['read_ms'] for r in rows],.95),
        'mapping_p95':performance.percentile([r['mapping_read_ms'] for r in rows if r['mapping_read_ms'] is not None],.95)
    } for role in ('app','webview','network','gpu','child')
      if (rows:=[p for record in records for p in record.get('processes',[]) if p['role']==role])}
    summary['performance_execution_passed']=result==0
    summary['requested_duration_seconds']=duration
    summary['sources_unchanged']=all((Path(__file__).parent/name).read_bytes()==body for name,body in sources.items())
    summary['source_sha256']={name:hashlib.sha256(body).hexdigest() for name,body in sources.items()}
    summary['passed']=result==0 and summary['coverage'] and summary['p95_read_ms']<=100 and summary['sources_unchanged'] and pause_safe
    for name,body in sources.items():(output/name).write_bytes(body)
    (output/'mappings.json').write_text(json.dumps(records,indent=2)+'\n')
    (output/'mapping-summary.json').write_text(json.dumps(summary,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps(summary,ensure_ascii=False))
    return 0 if summary['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,required=True);parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--duration-seconds',type=int,choices=(60,600),default=60)
    parser.add_argument('--refresh-hz',type=float,required=True)
    parser.add_argument('--pause-webview',action='store_true',help='仅本次固定测试WebView的pidfd短暂停顿快照，不作为流畅度验收')
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output,args.duration_seconds,args.refresh_hz,args.pause_webview))
