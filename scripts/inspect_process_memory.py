"""只读检查本项目测量进程树的内存分类；不输出映射路径、命令参数或正文。"""
import argparse
import json
import re
import time
from pathlib import Path

from measure_performance import read_stat, sample_tree


MEMORY_FIELDS = {
    'Rss':'rss_bytes', 'Pss':'pss_bytes', 'Pss_Anon':'pss_anon_bytes',
    'Pss_File':'pss_file_bytes', 'Pss_Shmem':'pss_shmem_bytes',
    'Private_Clean':'private_clean_bytes', 'Private_Dirty':'private_dirty_bytes',
    'Anonymous':'anonymous_bytes', 'LazyFree':'lazy_free_bytes', 'SwapPss':'swap_pss_bytes',
}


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


def inspect(root_pid, expected_binary, proc_root=Path('/proc')):
    # 先绑定本次固定副本，避免将任意PID或复用PID当作本项目测量对象。
    executable = proc_root/str(root_pid)/'exe'
    if executable.resolve(strict=True) != expected_binary.resolve(strict=True):
        raise ValueError('进程未绑定指定测量副本')
    root_before = read_stat(proc_root/str(root_pid)/'stat')['start']
    tree,_ = sample_tree(root_pid,set(),proc_root)
    if len(tree) > 128: raise ValueError('测量进程树超出采样上限')
    rows = []
    for (pid,start),stat in tree.items():
        fields = {name:None for name in MEMORY_FIELDS.values()}
        available = False
        try:
            fields = parse_rollup((proc_root/str(pid)/'smaps_rollup').read_text())
            available = fields['pss_bytes'] is not None
            if read_stat(proc_root/str(pid)/'stat')['start'] != start:
                fields = {name:None for name in MEMORY_FIELDS.values()}; available = False
        except (OSError,ValueError,IndexError): pass
        rows.append({'pid':pid,'start_ticks':start,'role':stat['role'],
                     'rollup_available':available,**fields})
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
    args=parser.parse_args()
    runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
    binary=args.binary.resolve(strict=True)
    if args.pid <= 0 or binary.name != 'measured-release' or not binary.is_relative_to(runtime):
        parser.error('仅检查本项目.tools/runtime下的固定测量副本及其子进程')
    result=inspect(args.pid,binary)
    with args.output.open('x') as target:
        json.dump(result,target,ensure_ascii=False,indent=2);target.write('\n')
    print(json.dumps({'processes':len(result['processes']),
                      'readable_rollups':sum(row['rollup_available'] for row in result['processes'])}))


if __name__ == '__main__': main()
