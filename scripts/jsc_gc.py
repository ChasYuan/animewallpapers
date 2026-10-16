"""有界汇总本机JSC自然GC日志，不输出地址，不把堆估计当作进程PSS。"""
import itertools
import math
import re


def summarize_jsc_gc(raw):
    if len(raw) > 8*1024*1024: raise ValueError('GC诊断日志超出边界')
    starts=list(itertools.islice(re.finditer(r'\[GC<[^>\n]{1,128}>: START ',raw),100001))
    if len(starts)>100000: raise ValueError('GC诊断记录超出边界')
    header=re.compile(r'\[GC<(0x[0-9a-fA-F]+)>: START [CM] (\d+)kb => (Eden|Full)Collection,')
    ending=re.compile(r'=> (\d+)kb,\s*p=([0-9]+(?:\.[0-9]+)?)ms \(max [^)]*\), cycle ([0-9]+(?:\.[0-9]+)?)ms END\]')
    heap_tags={match[1] for start in starts if (match:=header.match(raw,start.start()))}
    if len(heap_tags)>128: raise ValueError('GC日志标识超出边界')
    # END没有堆标识；多个堆的跨线程日志可能交错，不能把另一堆的END归给当前START。
    if len(heap_tags)>1:
        return {'observed_starts':len(starts),'complete_records':0,'incomplete_records':len(starts),
            'format_observed':None,'complete':False,'groups':[],
            'scope':'多个GC日志堆标识无法可靠绑定无标识END，全部保留归属未知；不输出地址或估算堆量，不证明泄漏根因'}
    groups={}; incomplete=0
    for index,start in enumerate(starts):
        span=raw[start.start():starts[index+1].start() if index+1<len(starts) else len(raw)]
        match=header.match(span); ends=list(ending.finditer(span)) if len(span)<=32768 else []
        if not match or len(ends)!=1:
            incomplete+=1;continue
        end=ends[0]
        if any(len(value)>24 for value in (match[2],end[1],end[2],end[3])):
            incomplete+=1;continue
        capacity,estimate=int(match[2])*1024,int(end[1])*1024
        pause,cycle=float(end[2]),float(end[3])
        if max(capacity,estimate)>2**63-1 or not all(math.isfinite(value) and value>=0 for value in (pause,cycle)):
            incomplete+=1;continue
        if match[1] not in groups and len(groups)>=128: raise ValueError('GC日志标识超出边界')
        groups.setdefault(match[1],[]).append({'collection':match[3],'start_capacity_bytes':capacity,
            'post_collection_estimate_bytes':estimate,'pause_ms':pause,'cycle_ms':cycle})
    result=[]
    for index,rows in enumerate(groups.values(),1):
        full=[row for row in rows if row['collection']=='Full']
        result.append({'log_heap_index':index,'records':len(rows),'full_collections':len(full),'eden_collections':len(rows)-len(full),
            'first_start_capacity_bytes':rows[0]['start_capacity_bytes'],'last_start_capacity_bytes':rows[-1]['start_capacity_bytes'],
            'first_post_collection_estimate_bytes':rows[0]['post_collection_estimate_bytes'],
            'last_post_collection_estimate_bytes':rows[-1]['post_collection_estimate_bytes'],
            'max_post_collection_estimate_bytes':max(row['post_collection_estimate_bytes'] for row in rows),
            'first_full_post_collection_estimate_bytes':full[0]['post_collection_estimate_bytes'] if full else None,
            'last_full_post_collection_estimate_bytes':full[-1]['post_collection_estimate_bytes'] if full else None,
            'max_pause_ms':max(row['pause_ms'] for row in rows),'max_cycle_ms':max(row['cycle_ms'] for row in rows)})
    completed=sum(row['records'] for row in result)
    return {'observed_starts':len(starts),'complete_records':completed,'incomplete_records':incomplete,
        'format_observed':True if completed else None,'complete':bool(completed) and incomplete==0,'groups':result,
        'scope':'本机JSC2.54.1已观察格式，跨行/截断保留缺项；容量与回收后分配估计按KiB取整，不是存活对象总量或PSS；日志标识未绑定PID，地址不输出；无日志不证明没有GC，日志不强制GC或证明泄漏根因'}
