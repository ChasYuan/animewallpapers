"""解析固定WebKit libpas三类非utility汇总；不把提交／保留字节当成PSS或可释放页。"""
import math
import re
import statistics

MAX_LOG=16*1024*1024
MAX_LINE=8192
MAX_RECORDS=1024
HEADER=re.compile(r'^(\d{1,10}): Heap Status:$')
SUMMARY=re.compile(r'^    All Heaps Non-Utility (Segregated|Bitfit|Large) Summary: (.*)$')
NUMBERS=re.compile(r'^\d{1,3}% Alloc: (\d{1,20})/(\d{1,20}) \(CO\)/(\d{1,20}) \(CT\)/(\d{1,20}) \(R\); Frag: (\d{1,20}) \(\d{1,3}%\)(?:; Cached: (\d{1,20}))?$')
FIELDS=['allocated_bytes','committed_objects_bytes','committed_bytes','reserved_bytes','fragmentation_bytes','cached_bytes']
RECEIPTS=(b'M1_PERFORMANCE ',b'M1_STABILITY ')


def numbers(text):
    match=NUMBERS.fullmatch(text)
    if not match:raise ValueError('unsupported_pas_summary')
    values=[int(value) if value is not None else 0 for value in match.groups()]
    if any(value>2**63-1 for value in values):raise ValueError('pas_integer_limit')
    allocated,objects,committed,reserved,fragmentation,cached=values
    if not allocated<=objects<=reserved or not allocated<=committed<=reserved or fragmentation>committed or cached>committed:
        raise ValueError('inconsistent_pas_summary')
    return dict(zip(FIELDS,values))


class Parser:
    def __init__(self):
        self.pending=b'';self.current=None;self.records=[];self.invalid_blocks=0;self.unbound_blocks=0

    def feed(self,body,timestamp,tree):
        self.pending+=body
        lines=self.pending.split(b'\n');self.pending=lines.pop()
        if len(self.pending)>MAX_LOG or len(self.pending)>MAX_LINE and not self.pending.startswith(RECEIPTS):raise ValueError('pas_line_budget')
        for raw in lines:
            # PAS_LOG_DEFAULT_FD为stdout，与原测量JSON共存；JSON仍由原采样器完整校验。
            if raw.startswith(RECEIPTS):continue
            if len(raw)>MAX_LINE:raise ValueError('pas_line_budget')
            self.line(raw.decode('utf-8',errors='replace').rstrip('\r'),timestamp,tree)

    def line(self,line,timestamp,tree):
        match=HEADER.fullmatch(line)
        if match:
            tainted=self.current is not None
            if tainted:self.invalid_blocks+=1
            pid=int(match[1]);matches=[(identity,process) for identity,process in tree.items() if identity[0]==pid]
            if len(matches)!=1:
                self.unbound_blocks+=1;self.current={'invalid':True,'summaries':{}};return
            identity,process=matches[0]
            self.current={'pid':pid,'start_ticks':identity[1],'role':process['role'],'utc_epoch_ms':timestamp,
                          'pss_bytes':process['pss_bytes'],'invalid':tainted,'summaries':{}}
            return
        if self.current is None:return
        match=SUMMARY.fullmatch(line)
        if match:
            key=match[1].lower()
            if key in self.current['summaries']:self.current['invalid']=True
            try:self.current['summaries'][key]=numbers(match[2])
            except ValueError:self.current['invalid']=True
        elif line.startswith('    All Heaps Non-Utility '):self.current['invalid']=True
        elif line.startswith('    Compact Expendable Memory: '):
            current=self.current;self.current=None
            if current['invalid'] or set(current['summaries'])!={'segregated','bitfit','large'} or timestamp-current.get('utc_epoch_ms',timestamp)>2000:
                self.invalid_blocks+=1;return
            if len(self.records)>=MAX_RECORDS:raise ValueError('pas_record_budget')
            totals={field:sum(summary[field] for summary in current['summaries'].values()) for field in FIELDS}
            if any(value>2**63-1 for value in totals.values()):raise ValueError('pas_total_budget')
            totals['committed_minus_allocated_bytes']=totals['committed_bytes']-totals['allocated_bytes']
            current.pop('invalid');current['totals']=totals;self.records.append(current)


def summarize(records,duration):
    groups={}
    for record in records:
        if record['role'] not in ('app','webview','network'):raise ValueError('unknown_pas_process_role')
        groups.setdefault((record['pid'],record['start_ticks']),[]).append(record)
    result=[]
    for identity,rows in sorted(groups.items()):
        times=[row['utc_epoch_ms'] for row in rows]
        if any(not math.isfinite(t) for t in times) or any(end<=start for start,end in zip(times,times[1:])):raise ValueError('pas_time_not_increasing')
        if len({row['role'] for row in rows})!=1:raise ValueError('pas_process_role_changed')
        gap=max((end-start for start,end in zip(times,times[1:])),default=math.inf)
        covered=len(rows)>=max(4,math.floor(duration/10*.75)) and times[-1]-times[0]>=duration*650 and gap<=22000
        window=min(duration*250,(times[-1]-times[0])/4)
        early=[row for row in rows if row['utc_epoch_ms']<=times[0]+window]
        late=[row for row in rows if row['utc_epoch_ms']>=times[-1]-window]
        def stats(subset):
            values={field:statistics.median([row['totals'][field] for row in subset]) for field in [*FIELDS,'committed_minus_allocated_bytes']}
            pss=[row['pss_bytes'] for row in subset if row['pss_bytes'] is not None]
            values['pss_bytes']=statistics.median(pss) if len(pss)==len(subset) else None
            return values
        result.append({'pid':identity[0],'start_ticks':identity[1],'role':rows[0]['role'],'samples':len(rows),
                       'coverage':covered,'missing_pss':sum(row['pss_bytes'] is None for row in rows),
                       'duration_ms':times[-1]-times[0],'max_gap_ms':gap if math.isfinite(gap) else None,
                       'early':stats(early),'late':stats(late),'records':rows})
    webviews=[group for group in result if group['role']=='webview']
    covered=len(webviews)==1 and webviews[0]['coverage'] and webviews[0]['missing_pss']==0
    return {'coverage':covered,'groups':result,
            'scope':'仅libpas三类All Heaps Non-Utility汇总；allocated是分配账目而非JS存活对象，committed含非分配部分／元数据，reserved包含非驻留虚拟空间。差值不是可直接归还页，不覆盖utility、glibc、JSC全部或GPU。原生块无时间戳，由200ms采样观察时点绑定PID＋启动时钟及PSS，非事务快照；交错／缺项拒绝。'}
