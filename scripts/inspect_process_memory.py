"""只读检查本项目测量进程树的内存分类；不输出映射路径、命令参数或正文。"""
import argparse
import json
import os
import re
import signal
import time
from contextlib import contextmanager, nullcontext
from pathlib import Path

from measure_performance import read_stat, sample_tree


MEMORY_FIELDS = {
    'Rss':'rss_bytes', 'Pss':'pss_bytes', 'Pss_Anon':'pss_anon_bytes',
    'Pss_File':'pss_file_bytes', 'Pss_Shmem':'pss_shmem_bytes',
    'Private_Clean':'private_clean_bytes', 'Private_Dirty':'private_dirty_bytes',
    'Anonymous':'anonymous_bytes', 'LazyFree':'lazy_free_bytes', 'SwapPss':'swap_pss_bytes',
}
MAX_SMAPS = 8 * 1024 * 1024
SMAPS_HEADER = re.compile(r'([0-9a-f]+)-([0-9a-f]+) ([r-][w-][x-][ps]) [0-9a-f]+ [0-9a-f]+:[0-9a-f]+ \d+(?:\s+.*)?')
SMAPS_VALUE = re.compile(r'[A-Za-z]+:\s+(\d{1,16})\s+kB\s*')


def parse_smaps(raw):
    """只汇总权限分类，缺项／重复／截断保持未知；地址和名称不进入结果。"""
    if len(raw) > MAX_SMAPS:
        return None
    groups = {name:{'mappings':0,'pss_bytes':0,'rss_bytes':0,'anonymous_bytes':0}
              for name in ('executable','non_executable')}
    fields = {'Size','Rss','Pss','Anonymous'}
    current = None
    last_end = 0
    def finish():
        if current is None:
            return True
        if set(current['values']) != fields or current['flags'] is None \
                or ('ex' in current['flags']) != current['executable']:
            return False
        values=current['values']
        if values['Size'] != current['size'] or not values['Pss'] <= values['Rss'] <= values['Size'] \
                or values['Anonymous'] > values['Rss']:
            return False
        group=groups['executable' if current['executable'] else 'non_executable']
        group['mappings']+=1
        for key,value in [('Pss','pss_bytes'),('Rss','rss_bytes'),('Anonymous','anonymous_bytes')]:group[value]+=values[key]
        return sum(g['mappings'] for g in groups.values()) <= 16384
    for line in raw.splitlines():
        # 内核计数字段以大写开头，只对地址行尝试头部正则。
        header=SMAPS_HEADER.fullmatch(line) if line and line[0] in '0123456789abcdef' else None
        if header:
            if not finish():return None
            start,end=int(header[1],16),int(header[2],16)
            if start < last_end or end <= start:return None
            last_end=end
            current={'size':end-start,'executable':'x' in header[3],'values':{},'flags':None}
        elif current is None:
            if line.strip():return None
        else:
            key=line.split(':',1)[0]
            if key in fields:
                match=SMAPS_VALUE.fullmatch(line)
                if key in current['values'] or match is None or int(match[1])*1024 > 2**63-1:return None
                current['values'][key]=int(match[1])*1024
            elif key == 'VmFlags':
                if current['flags'] is not None:return None
                current['flags']=line.split(':',1)[1].split()
    if current is None or not finish():return None
    return {'groups':groups,'total_pss_bytes':sum(g['pss_bytes'] for g in groups.values())}


def mapping_layout(raw):
    # 不逐行对所有计数字段做正则；完整第二次扫描仍由parse_smaps严格校验。
    return [line.split(None,5)[:5] for line in raw.splitlines()
            if line and line[0] in b'0123456789abcdef']


def mapping_categories(path, diagnostics=None):
    # proc分段读取不是原子快照；双扫描只验证布局未变，计数仍为近似时点。
    began=time.monotonic()
    with path.open('rb') as stream:
        first=stream.read(MAX_SMAPS+1)
        stream.seek(0)
        second=stream.read(MAX_SMAPS+1)
    if diagnostics is not None:
        diagnostics.update(first_bytes=len(first), second_bytes=len(second),
                           scan_ms=(time.monotonic()-began)*1000)
    if len(first)>MAX_SMAPS or len(second)>MAX_SMAPS:
        if diagnostics is not None:diagnostics['status']='byte_limit'
        return None
    if mapping_layout(first)!=mapping_layout(second):
        if diagnostics is not None:diagnostics['status']='layout_changed'
        return None
    parse_began=time.monotonic()
    result=parse_smaps(second.decode('ascii',errors='replace'))
    if result is not None:result['stable_layout_between_reads']=True
    if diagnostics is not None:
        diagnostics.update(status='valid' if result is not None else 'invalid_fields',
                           parse_ms=(time.monotonic()-parse_began)*1000)
    return result


def parse_rollup(raw):
    """旧内核缺字段、权限失败、格式异常保持未知，不能推断为零。"""
    result = {name:None for name in MEMORY_FIELDS.values()}
    seen = set()
    if len(raw) > 32768:
        return result
    for line in raw.splitlines():
        key = line.split(':',1)[0]
        if key not in MEMORY_FIELDS: continue
        name = MEMORY_FIELDS[key]
        if key in seen:
            result[name] = None
            continue
        seen.add(key)
        match = re.fullmatch(r'[A-Za-z_]+:\s+(\d+)\s+kB\s*',line)
        if match and len(match[1]) <= 16:
            amount = int(match[1])*1024
            if amount <= 2**63-1: result[name] = amount
    return result


@contextmanager
def paused_webview(pid, start_ticks, diagnostics, proc_root=Path('/proc')):
    """仅调用方已绑定的测试WebView；pidfd避免把恢复信号发送给复用PID。"""
    if proc_root != Path('/proc') or not hasattr(os,'pidfd_open') or not hasattr(signal,'pidfd_send_signal'):
        raise ValueError('pidfd_snapshot_unavailable')
    def state():
        raw=(proc_root/str(pid)/'stat').read_text()
        fields=raw[raw.rfind(')')+2:].split()
        name=raw[raw.find('(')+1:raw.rfind(')')]
        if int(fields[19]) != start_ticks or not name.startswith('WebKitWeb'):
            raise ValueError('mapping_target_changed')
        return fields[0]
    if state() in ('T','t'):
        raise ValueError('mapping_target_already_stopped')
    descriptor=os.pidfd_open(pid)
    resume_needed=False
    began=time.monotonic()
    try:
        if state() in ('T','t'):
            raise ValueError('mapping_target_already_stopped')
        # 在系统调用前设置收尾义务，确保Python信号异常也走恢复路径。
        resume_needed=True
        signal.pidfd_send_signal(descriptor,signal.SIGSTOP)
        until=time.monotonic()+.025
        while state() != 'T':
            if time.monotonic() >= until:raise ValueError('mapping_stop_timeout')
            time.sleep(.001)
        diagnostics['stop_observed']=True
        yield
    finally:
        try:
            if resume_needed:
                try:
                    signal.pidfd_send_signal(descriptor,signal.SIGCONT)
                    diagnostics['resume_requested']=True
                    until=time.monotonic()+.025
                    while state() in ('T','t'):
                        if time.monotonic() >= until:raise ValueError('mapping_resume_timeout')
                        time.sleep(.001)
                    diagnostics['resume_observed']=True
                except ProcessLookupError:
                    diagnostics['target_exited']=True
                finally:
                    diagnostics['pause_ms']=(time.monotonic()-began)*1000
        finally:
            os.close(descriptor)


def inspect(root_pid, expected_binary, proc_root=Path('/proc'), include_mappings=False,
            mapping_identity=None, observed_tree=None, pause_mappings=False):
    # 先绑定本次固定副本，避免将任意PID或复用PID当作本项目测量对象。
    executable = proc_root/str(root_pid)/'exe'
    if executable.resolve(strict=True) != expected_binary.resolve(strict=True):
        raise ValueError('进程未绑定指定测量副本')
    root_before = read_stat(proc_root/str(root_pid)/'stat')['start']
    tree = observed_tree
    if tree is None:tree,_ = sample_tree(root_pid,set(),proc_root)
    if (root_pid,root_before) not in tree:
        raise ValueError('根进程观察身份已变化')
    if len(tree) > 128: raise ValueError('测量进程树超出采样上限')
    candidates = [identity for identity, stat in tree.items() if stat['role'] == 'webview']
    # 只采唯一目标；调用方固定身份后不得在进程更换时悄悄转向新WebView。
    target = mapping_identity if mapping_identity is not None else candidates[0] if len(candidates) == 1 else None
    if target not in candidates:
        target = None
    rows = []
    for (pid,start),stat in tree.items():
        fields = {name:None for name in MEMORY_FIELDS.values()}
        available = False
        mappings = None
        mapping_diagnostics = {'status':'not_target'}
        began = time.monotonic()
        mapping_ms = None
        try:
            if read_stat(proc_root/str(pid)/'stat')['start'] != start:
                raise ValueError('采样前进程身份变化')
            fields = parse_rollup((proc_root/str(pid)/'smaps_rollup').read_text())
            available = fields['pss_bytes'] is not None
            if include_mappings and (pid,start) == target:
                mapping_diagnostics['status']='unavailable'
                mapping_began = time.monotonic()
                pause_scope=paused_webview(pid,start,mapping_diagnostics,proc_root) if pause_mappings else nullcontext()
                with pause_scope:
                    mappings = mapping_categories(proc_root/str(pid)/'smaps',mapping_diagnostics)
                    mapping_diagnostics['attempts']=1
                    # 只对自然观察的布局变化重读一次，不拼接部分结果。
                    if not pause_mappings and mapping_diagnostics['status']=='layout_changed' and time.monotonic()-mapping_began <= .035:
                        mapping_diagnostics={'status':'unavailable','attempts':2,'initial_status':'layout_changed'}
                        mappings = mapping_categories(proc_root/str(pid)/'smaps',mapping_diagnostics)
                mapping_ms = (time.monotonic()-mapping_began)*1000
        except (OSError,ValueError,IndexError):
            if pause_mappings:mappings=None
        try:
            same_process = read_stat(proc_root/str(pid)/'stat')['start'] == start
        except (OSError,ValueError,IndexError): same_process = False
        if not same_process:
            fields = {name:None for name in MEMORY_FIELDS.values()}; available = False; mappings = None
            mapping_diagnostics={'status':'identity_changed'}
        rows.append({'pid':pid,'start_ticks':start,'role':stat['role'],
                     'rollup_available':available,**fields})
        if include_mappings:
            rows[-1].update(mappings=mappings, mapping_read_ms=mapping_ms,
                            mapping_diagnostics=mapping_diagnostics,
                            read_ms=(time.monotonic()-began)*1000)
    if read_stat(proc_root/str(root_pid)/'stat')['start'] != root_before \
            or executable.resolve(strict=True) != expected_binary.resolve(strict=True):
        raise ValueError('测量进程已退出或PID复用')
    return {'schema_version':1,'utc_epoch_ms':time.time()*1000,'root_pid':root_pid,
            'processes':rows,'scope':'单次进程树近似快照，固定内存分类；不识别JS堆、原生解码或分配器泄漏，缺项保持null'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pid',type=int,required=True)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--mapping-categories',action='store_true')
    args=parser.parse_args()
    runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
    binary=args.binary.resolve(strict=True)
    if args.pid <= 0 or binary.name != 'measured-release' or not binary.is_relative_to(runtime):
        parser.error('仅检查本项目.tools/runtime下的固定测量副本及其子进程')
    result=inspect(args.pid,binary,include_mappings=args.mapping_categories)
    with args.output.open('x') as target:
        json.dump(result,target,ensure_ascii=False,indent=2);target.write('\n')
    print(json.dumps({'processes':len(result['processes']),
                      'readable_rollups':sum(row['rollup_available'] for row in result['processes'])}))


if __name__ == '__main__': main()
