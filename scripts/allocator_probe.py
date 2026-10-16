"""有界解析glibc malloc_info；只报告arena数字，不把它当作所有原生内存或PSS。"""
import math
import os
import re
import stat
import statistics
import xml.etree.ElementTree as ET

MAX_XML = 65536
MAX_SAMPLES = 1024


def integer(value, minimum=0, maximum=2**63-1):
    if not isinstance(value, str) or not re.fullmatch(r'\d{1,19}', value):
        raise ValueError('invalid_allocator_integer')
    value = int(value)
    if not minimum <= value <= maximum:
        raise ValueError('out_of_bounds_allocator_integer')
    return value


def parse_snapshot(raw):
    if len(raw) > MAX_XML or b'<!' in raw or b'&' in raw:
        raise ValueError('invalid_allocator_xml')
    try:
        root = ET.fromstring(raw)
    except ET.ParseError as error:
        raise ValueError('invalid_allocator_xml') from error
    keys = {'format', 'marker', 'pid', 'start_ticks', 'realtime_ns', 'monotonic_ns', 'trim_enabled', 'trim_result', 'trim_ns'}
    if root.tag != 'observer' or set(root.attrib) != keys or root.attrib['format'] != '1' or root.attrib['marker'] != 'ANIMEWALLPAPER_ALLOCATOR_OBSERVER_V1':
        raise ValueError('unsupported_allocator_format')
    if root.attrib['trim_enabled'] not in ('0', '1') or root.attrib['trim_result'] not in ('-1', '0', '1'):
        raise ValueError('invalid_allocator_mode')
    enabled, result = root.attrib['trim_enabled'] == '1', int(root.attrib['trim_result'])
    if not enabled and result != -1:
        raise ValueError('unexpected_allocator_trim')
    children = list(root)
    if len(children) != 1 or children[0].tag != 'malloc' or children[0].attrib != {'version': '1'}:
        raise ValueError('unsupported_malloc_info')
    malloc = children[0]
    heaps = malloc.findall('heap')
    if not 1 <= len(heaps) <= 2048:
        raise ValueError('invalid_allocator_heaps')
    def number(tag, kind):
        entries = [item for item in malloc.findall(tag) if item.get('type') == kind]
        if len(entries) != 1:
            raise ValueError('missing_allocator_total')
        return integer(entries[0].get('size'))
    system = number('system', 'current')
    rest = number('total', 'rest')
    fast_nodes = [item for item in malloc.findall('total') if item.get('type') == 'fast']
    if len(fast_nodes) > 1:
        raise ValueError('duplicate_allocator_fast_total')
    fast = integer(fast_nodes[0].get('size')) if fast_nodes else None
    free = rest + fast if fast is not None else None
    if rest > system or free is not None and free > system:
        raise ValueError('inconsistent_allocator_totals')
    return {'pid': integer(root.get('pid'), 1), 'start_ticks': integer(root.get('start_ticks'), 1), 'utc_epoch_ms': integer(root.get('realtime_ns'), 1) / 1_000_000, 'monotonic_ns': integer(root.get('monotonic_ns'), 1), 'trim_enabled': enabled, 'trim_result': result, 'trim_ns': integer(root.get('trim_ns')), 'arena_count': len(heaps), 'arena_system_bytes': system, 'arena_rest_bytes': rest, 'arena_fast_bytes': fast, 'arena_free_bytes': free, 'arena_nonfree_estimate_bytes': system-free if free is not None else None, 'mmap_bytes': number('total', 'mmap')}


def read_snapshots(directory):
    records, total, indexes = [], 0, set()
    paths = []
    for path in directory.iterdir():
        if len(paths) >= MAX_SAMPLES+32:
            raise ValueError('allocator_directory_budget')
        paths.append(path)
    for path in sorted(paths):
        if not path.name.endswith('.xml'):
            continue
        match = re.fullmatch(r'sample-(\d{1,4})-(\d{1,10})\.xml', path.name)
        metadata = path.lstat()
        if not match or not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1 or metadata.st_size > MAX_XML:
            raise ValueError('unsafe_allocator_snapshot')
        index = integer(match[1], 1, MAX_SAMPLES)
        if index in indexes or len(records) >= MAX_SAMPLES:
            raise ValueError('duplicate_or_excess_allocator_snapshot')
        indexes.add(index)
        total += metadata.st_size
        if total > MAX_XML * MAX_SAMPLES:
            raise ValueError('allocator_snapshot_budget')
        descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
        with os.fdopen(descriptor, 'rb') as file:
            opened = os.fstat(file.fileno())
            if (opened.st_dev, opened.st_ino, opened.st_size, opened.st_nlink) != (metadata.st_dev, metadata.st_ino, metadata.st_size, 1):
                raise ValueError('changed_allocator_snapshot')
            record = parse_snapshot(file.read(MAX_XML+1))
        if record['pid'] != int(match[2]):
            raise ValueError('allocator_pid_mismatch')
        record['sample_index'] = index
        records.append(record)
    return records


def summarize_allocator(records, performance, duration, trim_enabled):
    known = {}
    for sample in performance['samples']:
        for process in sample.get('process_samples') or []:
            key = (process['pid'], process['start_ticks'])
            known.setdefault(key, []).append((sample['utc_epoch_ms'], process))
    groups = {}
    for record in sorted(records, key=lambda record: record['sample_index']):
        key = (record['pid'], record['start_ticks'])
        if key not in known or record['trim_enabled'] is not trim_enabled:
            raise ValueError('unbound_allocator_snapshot')
        nearest = min(known[key], key=lambda row: abs(row[0]-record['utc_epoch_ms']))
        if abs(nearest[0]-record['utc_epoch_ms']) > 1000 or nearest[1]['role'] not in ('app', 'webview'):
            raise ValueError('allocator_snapshot_outside_process_lifetime')
        record = {**record, 'role': nearest[1]['role'], 'pss_bytes': nearest[1]['pss_bytes']}
        previous = groups.setdefault(key, [])
        if previous and record['monotonic_ns'] <= previous[-1]['monotonic_ns']:
            raise ValueError('allocator_timestamp_not_increasing')
        previous.append(record)
    summary = []
    for (pid, start), rows in sorted(groups.items()):
        first, last = rows[0]['utc_epoch_ms'], rows[-1]['utc_epoch_ms']
        gaps = [(end['monotonic_ns']-begin['monotonic_ns']) / 1e9 for begin, end in zip(rows, rows[1:])]
        lifetime = known[(pid, start)]
        coverage = len(rows) >= max(8, math.floor(duration/5*.75)) and last-first >= duration*700 and max(gaps, default=0) <= 12 and first-lifetime[0][0] <= 12000 and lifetime[-1][0]-last <= 12000
        window = min(duration*250, (last-first)/4)
        early = [row for row in rows if row['utc_epoch_ms'] <= first+window]
        late = [row for row in rows if row['utc_epoch_ms'] >= last-window]
        def median(subset, key):
            values = [row[key] for row in subset if row[key] is not None]
            return statistics.median(values) if values else None
        fields = ['arena_system_bytes', 'arena_rest_bytes', 'arena_fast_bytes', 'arena_free_bytes', 'arena_nonfree_estimate_bytes', 'mmap_bytes', 'pss_bytes']
        summary.append({'pid': pid, 'start_ticks': start, 'role': rows[0]['role'], 'samples': len(rows), 'coverage': coverage, 'duration_ms': last-first, 'max_gap_seconds': max(gaps, default=None), 'trim_calls': sum(row['trim_result'] != -1 for row in rows), 'trim_returned_one': sum(row['trim_result'] == 1 for row in rows), 'max_trim_ms': max((row['trim_ns']/1e6 for row in rows if row['trim_result'] != -1), default=None), 'missing_pss': sum(row['pss_bytes'] is None for row in rows), 'early': {key: median(early, key) for key in fields}, 'late': {key: median(late, key) for key in fields}, 'records': rows})
    covered = len(summary) == 2 and {group['role'] for group in summary} == {'app', 'webview'} and all(group['coverage'] and group['missing_pss'] == 0 for group in summary)
    if trim_enabled:
        covered = covered and all(group['trim_calls'] >= max(1, duration//30-1) for group in summary if group['coverage'])
    return {'coverage': covered, 'groups': summary, 'scope': '仅glibc malloc_info的arena／mmap账目；缺fast字段保留null，不推定零，rest单独报告，不含所有tcache、bmalloc、JSC或GPU对象；空闲字节不是驻留页，nonfree估计不是存活对象。独立线程及XML统计有仪器开销，PID＋启动时钟和采样时点绑定；缺项不当零。'}
