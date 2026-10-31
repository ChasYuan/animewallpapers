"""Linux Release 离线基线：专属运行目录、rAF 轨迹与 /proc 进程树采样。"""

import argparse
from contextlib import closing
import hashlib
import json
import math
import mmap
import os
from pathlib import Path
import signal
import shutil
import sqlite3
import subprocess
import time

from collect_environment import collect
from check_desktop import require_unlocked_desktop
from jsc_gc import summarize_jsc_gc
from measurement_preflight import inspect_frontend, PROTOCOL as PREFLIGHT_PROTOCOL


def percentile(values, fraction):
    ordered = sorted(values)
    if not ordered:
        return None
    # nearest-rank，保留原始轨迹以便用其他统计方法复核。
    return ordered[max(0, math.ceil(len(ordered) * fraction) - 1)]


def summarize_frames(timestamps, refresh_hz):
    if type(refresh_hz) not in (int, float) or not math.isfinite(refresh_hz) or not 1 <= refresh_hz <= 1000:
        raise ValueError("刷新率须为1..1000的有限数值")
    if any(type(value) not in (int, float) or not math.isfinite(value) or value < 0 for value in timestamps):
        raise ValueError("帧时间戳必须为非负有限数值")
    intervals = [end - start for start, end in zip(timestamps, timestamps[1:])]
    if any(not math.isfinite(value) or value <= 0 for value in intervals):
        raise ValueError("帧时间戳必须有限且严格递增")
    budget = 1000 / refresh_hz
    return {
        "interval_count": len(intervals),
        "p50_ms": percentile(intervals, .5),
        "p95_ms": percentile(intervals, .95),
        "p99_ms": percentile(intervals, .99),
        "max_ms": max(intervals, default=None),
        "over_50_ms": sum(value > 50 for value in intervals),
        "over_1_5_budget": sum(value > budget * 1.5 for value in intervals),
        "estimated_missed_callbacks": sum(max(0, math.floor(value / budget + .5) - 1) for value in intervals),
    }


def read_stat(path):
    raw = path.read_text()
    # comm 可含空格与括号，不用整行 split 解析字段。
    fields = raw[raw.rfind(")") + 2:].split()
    name = raw[raw.find("(")+1:raw.rfind(")")]
    return {
        "role": "webview" if name.startswith("WebKitWeb") else "network" if name.startswith("WebKitNetwork") else "gpu" if name.startswith("WebKitGPU") else "child",
        "ppid": int(fields[1]), "ticks": int(fields[11]) + int(fields[12]),
        "start": int(fields[19]), "rss_bytes": int(fields[21]) * os.sysconf("SC_PAGE_SIZE"),
    }


def sample_tree(root_pid, known, proc_root=Path("/proc")):
    processes = {}
    for path in proc_root.glob("[0-9]*/stat"):
        try:
            processes[int(path.parent.name)] = read_stat(path)
        except (OSError, ValueError, IndexError):
            continue  # 进程可能在读取时退出。
    selected = {pid for pid, stat in processes.items() if (pid, stat["start"]) in known}
    if root_pid in processes:
        selected.add(root_pid)
    while True:
        children = {pid for pid, stat in processes.items() if stat["ppid"] in selected}
        if children <= selected:
            break
        selected |= children
    pss_total = 0
    pss_complete = True
    result = {}
    for pid in selected:
        stat = processes[pid]
        identity = (pid, stat["start"])
        known.add(identity)
        result[identity] = stat
        stat["role"] = "app" if pid == root_pid else stat["role"]
        stat["pss_bytes"] = None
        try:
            lines = (proc_root / str(pid) / "smaps_rollup").read_text().splitlines()
            stat["pss_bytes"] = int(next(line.split()[1] for line in lines if line.startswith("Pss:"))) * 1024
            pss_total += stat["pss_bytes"]
        except (OSError, StopIteration, ValueError):
            pss_complete = False
    return result, pss_total if pss_complete and result else None


def summarize_processes(samples):
    groups = {}
    for sample in samples:
        for process in sample.get("process_samples") or []:
            key = (process["pid"], process["start_ticks"])
            groups.setdefault(key,[]).append((sample["utc_epoch_ms"],process))
    result = []
    for (pid,start), observations in sorted(groups.items()):
        pss = [(timestamp,process["pss_bytes"]) for timestamp,process in observations if process["pss_bytes"] is not None]
        first,last = observations[0][0],observations[-1][0]
        window = min(300000,(last-first)/4)
        first_median = percentile([value for timestamp,value in pss if timestamp <= first+window],.5)
        last_median = percentile([value for timestamp,value in pss if timestamp >= last-window],.5)
        result.append({"pid":pid,"start_ticks":start,"role":observations[0][1]["role"],
                       "samples":len(observations),"observed_duration_ms":last-first,
                       "peak_rss_bytes":max(process["rss_bytes"] for _,process in observations),
                       "peak_pss_bytes":max((value for _,value in pss),default=None),
                       "missing_pss_samples":len(observations)-len(pss),"window_ms":window,
                       "first_pss_median_bytes":first_median,"last_pss_median_bytes":last_median,
                       "pss_delta_bytes":last_median-first_median if first_median is not None and last_median is not None else None,
                       "cpu_p95_one_core":percentile([process["cpu_percent_one_core"] for _,process in observations if process["cpu_percent_one_core"] is not None],.95)})
    return {"processes":result,"missing_detail_samples":sum(sample.get("process_samples") is None for sample in samples),
            "scope":"按PID与启动时钟隔离；各进程自身观察期首尾窗口，包含启动与退出边界，不与滚动整树窗口直接相加"}


def memory_trend(points):
    """按分段中位数估计趋势，至少六段；趋势数值本身不代表泄漏或达标。"""
    if len(points) < 6:
        return {"points":len(points),"slope_bytes_per_minute":None,"r_squared":None}
    xs = [(timestamp-points[0][0])/60000 for timestamp,_ in points]
    ys = [value for _,value in points]
    x_mean,y_mean = sum(xs)/len(xs),sum(ys)/len(ys)
    x_variance = sum((x-x_mean)**2 for x in xs)
    y_variance = sum((y-y_mean)**2 for y in ys)
    if x_variance <= 0:
        raise ValueError("资源趋势时间没有跨度")
    covariance = sum((x-x_mean)*(y-y_mean) for x,y in zip(xs,ys))
    return {"points":len(points),"slope_bytes_per_minute":covariance/x_variance,
            "r_squared":min(1,max(0,covariance**2/x_variance/y_variance)) if y_variance else 0}


def summarize_process_phases(checkpoints, samples):
    """与滚动帧时段对齐的分进程中位数；不将启动边界当作长程增长。"""
    groups = {}
    ends = []
    for checkpoint in checkpoints:
        report = checkpoint["report"]
        timestamps = report["phases"][0]["timestampsMs"]
        low,high = report["timeOriginMs"]+timestamps[0],report["timeOriginMs"]+timestamps[-1]
        ends.append(high)
        observations = {}
        for sample in samples:
            if low <= sample["utc_epoch_ms"] <= high:
                for process in sample.get("process_samples") or []:
                    identity = (process["pid"],process["start_ticks"])
                    observations.setdefault(identity,[]).append(process)
        for identity,rows in observations.items():
            group = groups.setdefault(identity,{"pid":identity[0],"start_ticks":identity[1],
                                               "role":rows[0]["role"],"segments":[]})
            pss = [row["pss_bytes"] for row in rows if row["pss_bytes"] is not None]
            group["segments"].append({"index":checkpoint["index"],"start_epoch_ms":low,
                                      "samples":len(rows),"missing_pss_samples":len(rows)-len(pss),
                                      "pss_median_bytes":percentile(pss,.5),"peak_pss_bytes":max(pss,default=None),
                                      "cpu_p95_one_core":percentile([row["cpu_percent_one_core"] for row in rows
                                                                     if row["cpu_percent_one_core"] is not None],.95)})
    for group in groups.values():
        points = [(row["start_epoch_ms"],row["pss_median_bytes"]) for row in group["segments"]
                  if row["pss_median_bytes"] is not None]
        group["pss_trends"] = {"whole":memory_trend(points),**{
            f"last_{minutes}min":memory_trend([(time,value) for time,value in points if time >= ends[-1]-minutes*60000])
            for minutes in (10,5)}}
        group["absent_segments"] = len(checkpoints)-len(group["segments"])
    return {"processes":list(groups.values()),"missing_detail_samples":sum(row.get("process_samples") is None for row in samples),
            "scope":"仅完整滚动帧时段，按PID/启动时钟隔离；缺项不填零，至少6个中位数才估计趋势，不自动判定泄漏"}


def cache_model_receipt(value, requested="default"):
    """旧默认批次没有原生回执时保持未知；显式对照必须核对实际模型。"""
    if value is None and requested == "default":
        return None
    if not isinstance(value,dict) or set(value) != {"requested","actual"} or value.get("requested") != requested \
            or requested not in ("default","document-browser","document-viewer") \
            or value.get("actual") not in ("web-browser","document-browser","document-viewer") \
            or requested != "default" and value["actual"] != requested:
        raise ValueError("原生缓存模型回执缺失或不匹配")
    return value


def action_frame_observation(item):
    """回调间隔与动作边界的静默上界分开；短动作没有两帧时不伪造帧统计。"""
    keys = {"timestampsMs", "visible", "completed"}
    if not keys.intersection(item):
        return None
    frames = item.get("timestampsMs")
    low, high = item["startedMs"], item["finishedMs"]
    if not keys.issubset(item) or item["visible"] is not True or item["completed"] is not True \
            or not isinstance(frames, list) or len(frames) > 5000 \
            or any(type(value) not in (int,float) or not math.isfinite(value)
                   or not low <= value <= high for value in frames) \
            or any(right <= left for left,right in zip(frames,frames[1:])):
        raise ValueError("动作帧轨迹缺失、隐藏、未完成或越界")
    intervals = [right-left for left,right in zip(frames,frames[1:])]
    boundaries = [low,*frames,high]
    return {"callback_count":len(frames),"intervals_ms":intervals,
            "max_silence_ms":max(right-left for left,right in zip(boundaries,boundaries[1:]))}


QUEUE_BOUNDS = {"tasks":256,"waiting":256,"running":4,"ready":256,"cancelledRunning":4}
READ_BOUNDS = {"readSlotsInUse":32,"sharedReadRegistrations":32,"sharedReadsActive":32,
               "sharedReadMembers":32,"networkWaiting":32,"networkActive":4}
PREVIEW_IPC_COUNTERS = ('ipcAcquireRequests','ipcReleaseRequests','ipcPriorityRequests')


def preview_ipc_summary(checkpoints):
    counters = {key:[] for key in PREVIEW_IPC_COUNTERS}
    for checkpoint in checkpoints:
        stats=checkpoint['report'].get('resourceStats')
        if stats is None: stats={}
        if not isinstance(stats,dict): raise ValueError('预览IPC计数结构无效')
        for key,values in counters.items():
            value=stats.get(key)
            if value is not None and (type(value) is not int or not 0 <= value <= 2**64-1):
                raise ValueError('预览IPC累计计数无效')
            if values and ((value is None) != (values[-1] is None)
                           or value is not None and value < values[-1]):
                raise ValueError('预览IPC累计计数缺项或回退')
            values.append(value)
    return {key:{'first_checkpoint':values[0] if values else None,
                 'last_checkpoint':values[-1] if values else None,
                 'observed_delta':values[-1]-values[0] if values and values[0] is not None else None}
            for key,values in counters.items()}


def offline_format_summary(checkpoints, requested):
    if requested is None: return None
    if requested not in ('svg','jpeg'): raise ValueError('离线预览格式无效')
    previous = None
    measured = 0
    for index,checkpoint in enumerate(checkpoints):
        stats=checkpoint['report'].get('resourceStats')
        if stats is None: stats={}
        if not isinstance(stats,dict): raise ValueError('离线读取计数结构无效')
        values=tuple(stats.get(key) for key in ('offlineSvgReads','offlineJpegReads'))
        if values == (None,None):
            if measured or requested != 'svg': raise ValueError('离线格式缺少实际读取回执')
            continue
        if any(type(v) is not int or not 0 <= v <= 2**64-1 for v in values):
            raise ValueError('离线读取计数无效')
        if measured != index or previous and any(a < b for a,b in zip(values,previous)):
            raise ValueError('离线格式计数缺项或回退')
        expected = 0 if requested == 'svg' else 1
        if values[expected] == 0 or values[1-expected] != 0: raise ValueError('离线格式与读取回执不符')
        measured += 1; previous=values
    return {'requested':requested,'actual':requested if measured else None,
            'measured_checkpoints':measured,'last_reads':list(previous) if previous else None,
            'scope':'自生成格式对照；JPEG图案与SVG不同，不代表真实源站性能'}


def live_grid_summary(checkpoints, required=False):
    metadata = None
    previous = set()
    for checkpoint in checkpoints:
        value = checkpoint['report'].get('liveGrid')
        if not required:
            if value is not None: raise ValueError('非长网格模式出现长网格回执')
            continue
        keys={'posts','pagesRead','connection','preparationMs','postIds','decodedPostIds','decodeObservation'}
        if not isinstance(value,dict) or set(value)!=keys: raise ValueError('长网格回执缺项')
        ids=value['postIds']; decoded=value['decodedPostIds']
        if value['decodeObservation'] != 'decode-ready-and-dom' or value['posts'] != 300 or type(value['posts']) is not int \
                or type(value['pagesRead']) is not int or not 13 <= value['pagesRead'] <= 20 \
                or value['connection']!='api' or type(value['preparationMs']) not in (int,float) \
                or not math.isfinite(value['preparationMs']) or not 0 <= value['preparationMs'] <= 130000 \
                or not isinstance(ids,list) or len(ids)!=300 or not isinstance(decoded,list) or len(decoded)>300 \
                or any(type(v) is not int or not 1 <= v <= 2**53-1 for v in ids+decoded):
            raise ValueError('长网格回执越界')
        prepared=set(ids); observed=set(decoded)
        current={key:value[key] for key in keys-{'decodedPostIds'}}
        if len(prepared)!=300 or len(observed)!=len(decoded) or not observed<=prepared \
                or not previous<=observed or metadata is not None and current!=metadata:
            raise ValueError('长网格身份重复、变化或解码观察回退')
        metadata=current;previous=observed
    if required and (metadata is None or len(previous)!=300): raise ValueError('长网格未观察全部300个条目解码')
    return None if metadata is None else {**metadata,'decodedPostIds':sorted(previous),
        'scope':'匿名API最多20页样本，同一当前网格滚动；不是集合完整性或图片内容哈希去重证明'}


def queue_lifecycle_summary(checkpoints):
    measured, unmeasured, non_idle = 0, 0, 0
    peaks = {key:None for key in QUEUE_BOUNDS}
    read_peaks = {key:None for key in READ_BOUNDS}
    settled = 0
    callback_values, settled_callbacks = [], []
    for checkpoint in checkpoints:
        report = checkpoint["report"]
        rows = report.get("queueSamples")
        if rows is None:
            if report.get("instrumentation") is not None:
                raise ValueError("测量构建缺预览队列快照")
            unmeasured += 1
        else:
            if not isinstance(rows,list) or not 1 <= len(rows) <= 64:
                raise ValueError("队列快照数量超出范围")
            previous = -1
            for row in rows:
                required = {*QUEUE_BOUNDS,"point","timestampMs","frameScheduled"}
                if not isinstance(row,dict) or not required <= set(row) or set(row)-required-{"ipcCallbacks"} \
                        or row["point"] not in ("scroll","action-before","action-after","settled") \
                        or type(row["timestampMs"]) not in (int,float) or not math.isfinite(row["timestampMs"]) \
                        or row["timestampMs"] < 0 or row["timestampMs"] < previous or type(row["frameScheduled"]) is not bool \
                        or any(type(row[key]) is not int or not 0 <= row[key] <= bound for key,bound in QUEUE_BOUNDS.items()) \
                        or row["tasks"] != row["waiting"]+row["running"]+row["ready"] \
                        or row["cancelledRunning"] > row["running"] or row["frameScheduled"] and row["ready"] == 0:
                    raise ValueError("队列快照状态、时钟或字段无效")
                callbacks = row.get('ipcCallbacks')
                if callbacks is not None:
                    if type(callbacks) is not int or not 0 <= callbacks <= 65536:
                        raise ValueError("IPC待回调数量越界")
                    callback_values.append(callbacks)
                previous = row["timestampMs"]
                measured += 1
                non_idle += row["tasks"] > 0
                for key in peaks: peaks[key] = max(peaks[key] or 0,row[key])
            if rows[-1]["point"] != "settled" or rows[-1]["tasks"] != 0 or rows[-1]["frameScheduled"]:
                raise ValueError("段末预览队列未回到空闲")
            settled += 1
            if rows[-1].get('ipcCallbacks') is not None: settled_callbacks.append(rows[-1]['ipcCallbacks'])
        stats = report.get("resourceStats")
        if stats is None: stats = {}
        if not isinstance(stats,dict): raise ValueError("Rust读取快照结构无效")
        for key,bound in READ_BOUNDS.items():
            value = stats.get(key)
            if value is not None:
                if type(value) is not int or not 0 <= value <= bound:
                    raise ValueError("Rust读取生命周期计数越界")
                read_peaks[key] = max(read_peaks[key] or 0,value)
    return {"sample_count":measured,"unmeasured_checkpoints":unmeasured,"non_idle_samples":non_idle,
            "settled_checkpoints":settled,"sampled_queue_peaks":peaks,"checkpoint_read_peaks":read_peaks,
            "ipc_callbacks": {"measured_samples":len(callback_values),
                              "sampled_peak":max(callback_values,default=None),
                              "measured_settled_checkpoints":len(settled_callbacks),
                              "settled_peak":max(settled_callbacks,default=None)},
            "scope":"队列每秒及动作边界采样，Rust仅段末且逐锁近似；不是瞬态全量峰值或原生解码内存证明"}


def instrumentation_receipt(value, requested="full"):
    if value is None and requested == "full":
        return None
    if value != requested or value not in ("full","light"):
        raise ValueError("仪器模式回执缺失或不一致")
    return value


def preview_mode_summary(checkpoints, requested):
    if requested not in ('normal','placeholder','lease-only'): raise ValueError('预览模式无效')
    modes = [item['report'].get('previewMode') for item in checkpoints]
    if requested == 'normal' and all(mode is None for mode in modes): return None
    if not modes or any(mode != requested for mode in modes): raise ValueError('预览模式回执缺失或不一致')
    if requested == 'normal': return {'actual':'normal'}
    keys = ('ipcAcquireRequests','ipcReleaseRequests','ipcPriorityRequests','offlineSvgReads','offlineJpegReads')
    baseline = checkpoints[0]['report'].get('previewDisabledBaseline')
    if not isinstance(baseline,dict) or any(type(baseline.get(key)) is not int or not 0 <= baseline[key] < 2**64 for key in keys):
        raise ValueError('关闭预览的起点计数缺失')
    for item in checkpoints:
        report = item['report']; stats = report.get('resourceStats')
        if report.get('previewDisabledBaseline') != baseline or type(report.get('maxDecoded')) is not int or report['maxDecoded'] != 0 \
                or report.get('live') is not None or report.get('liveGrid') is not None or report.get('interactions'):
            raise ValueError('关闭预览的对照范围无效')
        fixed = keys if requested == 'placeholder' else ('offlineSvgReads','offlineJpegReads')
        if not isinstance(stats,dict) or any(type(stats.get(key)) is not int or stats[key] != baseline[key] for key in fixed) \
                or type(stats.get('readSlotsInUse')) is not int or stats['readSlotsInUse'] != 0 \
                or type(stats.get('activeLeases')) is not int \
                or (stats['activeLeases'] != 0 if requested == 'placeholder' else not 1 <= stats['activeLeases'] <= report.get('maxMounted',0)):
            raise ValueError('关闭预览后仍发生预览申请或读取')
        if requested == 'lease-only' and any(type(stats.get(key)) is not int or stats[key] < baseline[key] for key in keys[:3]):
            raise ValueError('租约对照计数无效')
    if requested == 'lease-only':
        last=checkpoints[-1]['report']['resourceStats']
        if last['ipcAcquireRequests'] <= baseline['ipcAcquireRequests'] or last['ipcReleaseRequests'] <= baseline['ipcReleaseRequests']:
            raise ValueError('租约对照未执行反复申请释放')
        return {'actual':'lease-only','post_disable_image_reads':0,
                'observed_acquire_requests':last['ipcAcquireRequests']-baseline['ipcAcquireRequests'],
                'observed_release_requests':last['ipcReleaseRequests']-baseline['ipcReleaseRequests'],
                'scope':'同网格保留预览队列、租约与优先级IPC，跳过图片协议读取/解码；不能代替普通图片浏览验收'}
    return {'actual':'placeholder','post_disable_preview_requests':0,
            'startup_counts':{key:baseline[key] for key in keys},
            'scope':'同一虚拟网格关闭预览组件；起点前可能加载启动预览，不证明正常图片链路稳定'}


def dom_cohort_summary(checkpoints, requested=False, field="domCohort"):
    rows = [item['report'].get(field) for item in checkpoints]
    if not requested and all(row is None for row in rows): return None
    if not requested or not rows or any(not isinstance(row,dict) or set(row) != {'supported','observed','alive','connected'} for row in rows):
        raise ValueError('DOM弱引用回执缺失或范围无效')
    supported = rows[0]['supported']
    previous = None
    for row in rows:
        if type(row['supported']) is not bool or row['supported'] != supported or type(row['observed']) is not int or not 0 <= row['observed'] <= 256:
            raise ValueError('DOM弱引用回执无效')
        if not supported:
            if row != {'supported':False,'observed':0,'alive':None,'connected':None}: raise ValueError('不支持WeakRef须保持未知')
        elif type(row['alive']) is not int or type(row['connected']) is not int or not 0 <= row['connected'] <= row['alive'] <= row['observed']:
            raise ValueError('DOM弱引用计数越界')
        elif previous and (row['observed'] < previous['observed'] or row['observed'] == previous['observed'] and row['alive'] > previous['alive']):
            raise ValueError('DOM固定样本发生重置或复活')
        previous = row
    return {'supported':supported,'first':rows[0],'last':rows[-1],
            'scope':'首批最多256个已移除对象的弱引用，每段末观察；对象类别由回执字段区分，不强制GC，未回收不证明泄漏，读取本身延长到当前JS任务末'}


def native_frame_summary(checkpoints, requested=False):
    rows = [item['report'].get('nativeFrames') for item in checkpoints]
    if not requested and all(row is None for row in rows): return None
    if not requested or not rows: raise ValueError('原生帧历史回执范围无效')
    collected = []
    for row in rows:
        if not isinstance(row,dict) or set(row) != {'currentCounter','historyStart','frames'} \
                or type(row['currentCounter']) is not int or not -1 <= row['currentCounter'] <= 2**63-1 \
                or type(row['historyStart']) is not int or not 0 <= row['historyStart'] <= 2**63-1 \
                or row['historyStart'] > row['currentCounter']+1 \
                or not isinstance(row['frames'],list) or len(row['frames']) > 256:
            raise ValueError('原生帧历史回执无效')
        previous = -1
        for frame in row['frames']:
            if not isinstance(frame,dict) or set(frame) != {'counter','complete','frameTimeUs','presentationTimeUs','refreshIntervalUs'} \
                    or type(frame['counter']) is not int or not row['historyStart'] <= frame['counter'] <= row['currentCounter'] \
                    or frame['counter'] <= previous or type(frame['complete']) is not bool \
                    or type(frame['frameTimeUs']) is not int or not 0 <= frame['frameTimeUs'] <= 2**63-1 \
                    or any(frame[key] is not None and (type(frame[key]) is not int or not 0 < frame[key] <= 2**63-1)
                           for key in ('presentationTimeUs','refreshIntervalUs')):
                raise ValueError('原生帧时间无效')
            previous = frame['counter']; collected.append(frame)
    complete = [frame for frame in collected if frame['complete']]
    presented = [frame for frame in complete if frame['presentationTimeUs'] is not None]
    return {'snapshot_count':len(rows),'observed_records':len(collected),'complete_records':len(complete),
            'records_with_presentation_time':len(presented),
            'presentation_available':None if not complete else bool(presented),
            'scope':'每段末只读取GDK已有有界帧历史；非全程轨迹、非WebKit正文呈现确认，缺时间不记为0延迟或成功，不能替代实体输入/完整呈现验收'}


def native_frame_trace_summary(checkpoints, requested=False):
    rows = [item['report'].get('nativeFrameTrace') for item in checkpoints]
    if not requested and all(row is None for row in rows): return None
    if not requested or not rows: raise ValueError('原生逐段轨迹范围无效')
    total = missing = incomplete = presented = 0
    delays, intervals = [], []
    segments = []
    previous_end = -1
    for row in rows:
        if not isinstance(row,dict) or set(row) != {'startCounter','endCounter','truncated','frames'} \
                or type(row['startCounter']) is not int or not 0 <= row['startCounter'] <= 2**63-1 \
                or type(row['endCounter']) is not int or not row['startCounter']-1 <= row['endCounter'] <= 2**63-1 \
                or row['startCounter'] <= previous_end or row['truncated'] is not False \
                or not isinstance(row['frames'],list) or len(row['frames']) > 8192:
            raise ValueError('原生逐段轨迹缺失、重复或截断')
        previous_end = row['endCounter']
        # 共用历史快照的严格单帧字段检查；分块不突破原历史的256条上限。
        for start in range(0,len(row['frames']),256):
            native_frame_summary([{'report':{'nativeFrames':{'currentCounter':row['endCounter'],
                'historyStart':row['startCounter'],'frames':row['frames'][start:start+256]}}}],True)
        frames = row['frames']
        if any(left['counter'] >= right['counter'] for left,right in zip(frames,frames[1:])):
            raise ValueError('原生逐段帧顺序无效')
        expected = row['endCounter']-row['startCounter']+1
        missing += expected-len(frames)
        total += len(frames)
        incomplete += sum(not frame['complete'] for frame in frames)
        usable = [frame for frame in frames if frame['complete'] and frame['presentationTimeUs'] is not None]
        presented += len(usable)
        # GDK时钟不是JS时钟；仅同一帧的原生调度时间与实际呈现时间相减。
        valid_delays = [ (frame['presentationTimeUs']-frame['frameTimeUs'])/1000 for frame in usable
                         if frame['presentationTimeUs'] >= frame['frameTimeUs'] ]
        delays.extend(valid_delays)
        pairs = [(left,right) for left,right in zip(frames,frames[1:]) if right['counter']==left['counter']+1
                 and left['complete'] and right['complete'] and left['presentationTimeUs'] is not None
                 and right['presentationTimeUs'] is not None and right['presentationTimeUs']>left['presentationTimeUs']]
        segment_intervals = [(right['presentationTimeUs']-left['presentationTimeUs'])/1000 for left,right in pairs]
        intervals.extend(segment_intervals)
        segments.append({'expected_records':expected,'observed_records':len(frames),'missing_records':expected-len(frames),
                         'presented_records':len(usable),'invalid_time_order_records':len(usable)-len(valid_delays)})
    return {'segment_count':len(rows),'observed_records':total,'missing_records':missing,'incomplete_records':incomplete,
            'presented_records':presented,'presentation_available':None if not total else presented>0,
            'delay_p95_ms':percentile(delays,.95),'delay_p99_ms':percentile(delays,.99),'delay_max_ms':max(delays,default=None),
            'consecutive_interval_count':len(intervals),'interval_p95_ms':percentile(intervals,.95),
            'interval_p99_ms':percentile(intervals,.99),'interval_max_ms':max(intervals,default=None),'segments':segments,
            'scope':'每段滚动及动作期间监听本窗口GDK after-paint并回读最近32帧，不驱动新帧；段间IPC不采集。仅GDK窗口时序，未关联WebKit正文或实体输入；缺帧／未完成／缺呈现时间保持未知，不能据此冻结完整预算'}


def resource_uri_mode_summary(checkpoints, requested='unique'):
    if requested not in ('unique','stable-offline') or not checkpoints: raise ValueError('资源地址模式无效')
    legacy = 0
    for item in checkpoints:
        report = item['report']
        mode, verified = report.get('resourceUriMode'), report.get('stableUriImagesVerified')
        if mode is None and verified is None and requested == 'unique':
            legacy += 1
        elif mode != requested or verified is not (requested == 'stable-offline'):
            raise ValueError('资源地址模式或显示回执缺失／不匹配')
    if legacy and legacy != len(checkpoints): raise ValueError('资源地址模式回执代次混用')
    return {'actual':requested,'verified':not legacy,
            'scope':'仅离线同一代次／图像正文及租约队列对照；稳定别名必须有本图片活动租约，远端资源禁止。旧唯一地址报告保持未测，不能替代生产隔离或真实浏览验收'}


def transport_summary(checkpoints, requested='custom'):
    if requested not in ('custom','loopback') or not checkpoints:
        raise ValueError('无效传输观察')
    previous = None
    for item in checkpoints:
        value = item['report'].get('transportProbe')
        if requested == 'custom':
            if value is not None: raise ValueError('对照误用回环传输')
            continue
        fields = ('requests','completed','denied','disconnected','bytes','active')
        if not isinstance(value,dict) or set(value) != {'protocol', *fields} or value.get('protocol') != 'ANIMEWALLPAPER_TRANSPORT_PROBE_V1' or any(type(value.get(key)) is not int or value[key] < 0 for key in fields) \
                or value['active'] != 0 or value['completed'] == 0 or value['bytes'] < value['completed'] or value['requests'] < value['completed'] + value['denied']:
            raise ValueError('传输证据不完整')
        if previous is not None and any(value[key] < previous[key] for key in fields): raise ValueError('传输计数倒退')
        previous = value
    return {'mode':requested,'last':previous,'scope':'loopback uses original active offline lease and SVG body; transport path includes network process and thread scheduling, no CDN or production change'}


def image_ready_summary(checkpoints, requested='default'):
    """就绪生命周期定位；load计数不构成显式解码或呈现证据。"""
    if requested not in ('default', 'decode', 'load') or not checkpoints:
        raise ValueError('图片就绪测量模式无效')
    reports = [item['report'] for item in checkpoints]
    if requested == 'default':
        if any(item.get('imageReady') is not None for item in reports):
            raise ValueError('未请求图片就绪诊断')
        return None
    fields = ('decodeCalls', 'loadCalls', 'completed', 'failed', 'cancelled', 'active')
    def valid_stats(stats):
        return isinstance(stats, dict) and set(stats) == {'mode', *fields} and stats['mode'] == requested \
            and all(type(stats.get(key)) is int and 0 <= stats[key] <= 1_000_000 for key in fields) \
            and stats['active'] <= 4 and stats['decodeCalls'] + stats['loadCalls'] == sum(stats[key] for key in fields[2:])
    baseline = None
    prior = None
    for report in reports:
        ready = report.get('imageReady')
        if not isinstance(ready, dict) or set(ready) != {'baseline', 'current'} or not all(valid_stats(ready.get(key)) for key in ('baseline', 'current')):
            raise ValueError('图片就绪计数缺失或无效')
        base, current = ready['baseline'], ready['current']
        if baseline is None: baseline = base
        if base != baseline or base['active'] != 0 or current['active'] != 0 \
                or current['completed'] <= base['completed'] or current['failed'] != base['failed'] \
                or any(current[key] < (prior or base)[key] for key in fields[:-1]):
            raise ValueError('图片就绪计数非同一起点／非单调／未结束')
        other = 'loadCalls' if requested == 'decode' else 'decodeCalls'
        if current[other] != base[other] or report.get('previewMode') != 'normal' \
                or report.get('resourceUriMode') != 'unique' or report.get('live') is not None \
                or report.get('liveGrid') is not None or report.get('coverage') is not None \
                or report.get('webCacheProbe') is not None or report.get('interactions'):
            raise ValueError('图片就绪诊断方法或范围不一致')
        prior = current
    return {'mode': requested, 'delta': {key: prior[key] - baseline[key] for key in fields[:-1]},
            'scope': '仅离线图片就绪生命周期对照；load事件及旧decoded标记不证明完整解码／实际呈现，不改变生产策略。'}


def summarize_stability(checkpoints, samples, duration_seconds, refresh_hz, workflow=False, preview_goal=0, cache_model="default", instrumentation="full", offline_preview_format="svg", live_grid=False, preview_mode="normal", dom_cohort=False, native_frames=False):
    """缺段、短轨迹或隐藏窗口不得成为完整持续运行的证据。"""
    if offline_preview_format not in (None,'svg','jpeg'): raise ValueError('离线预览格式无效')
    preview_mode_result = preview_mode_summary(checkpoints, preview_mode)
    if preview_mode != 'normal' and (workflow or preview_goal or live_grid): raise ValueError('关闭预览仅用于离线滚动定位')
    if preview_goal not in (0,48,300) or preview_goal and not workflow:
        raise ValueError("预览覆盖目标或场景无效")
    if type(duration_seconds) is not int or not 60 <= duration_seconds <= 1800 or duration_seconds % 30:
        raise ValueError("稳定性时长须为60..1800秒且是30的倍数")
    if len(checkpoints) != duration_seconds // 30:
        raise ValueError("稳定性分段缺失或重复")
    phases = []
    previous_end = None
    origin = None
    interactions = {}
    action_frames = {}
    task_support = None
    task_counts, task_maxima = [], []
    segment_gaps = []
    previous_frame_end = None
    previous_action_duration = 0
    previous_coverage = {"decodedPosts":0,"pageChanges":0}
    configuration = None
    actual_instrumentation = None
    for index, checkpoint in enumerate(checkpoints, 1):
        report = checkpoint.get("report", {})
        mode = instrumentation_receipt(report.get("instrumentation"),instrumentation)
        if index == 1: actual_instrumentation = mode
        elif mode != actual_instrumentation: raise ValueError("分段仪器模式发生变化")
        actual_configuration = cache_model_receipt(report.get("cacheModel"),cache_model)
        if index == 1:
            configuration = actual_configuration
        elif actual_configuration != configuration:
            raise ValueError("缓存模型在分段之间发生变化")
        frames = report.get("phases", [])
        if type(checkpoint.get("index")) is not int or checkpoint["index"] != index or report.get("passed") is not True \
                or report.get("stage") != "checkpoint" or len(frames) != 1 \
                or report.get("viewportHeight", 0) < 100 or report.get("viewportWidth", 0) < 100:
            raise ValueError("稳定性分段顺序或可见状态无效")
        phase = frames[0]
        time_origin = report.get("timeOriginMs")
        if type(time_origin) not in (int, float) or not math.isfinite(time_origin) or time_origin <= 0 \
                or origin is not None and time_origin != origin:
            raise ValueError("稳定性时间原点无效或发生切换")
        origin = time_origin
        timestamps = phase.get("timestampsMs", [])
        if phase.get("name") != f"segment-{index}" or not 2 <= len(timestamps) <= 10000 \
                or any(type(value) not in (int, float) or not math.isfinite(value) or value < 0 for value in timestamps):
            raise ValueError("稳定性帧轨迹无效")
        summary = summarize_frames(timestamps, refresh_hz)
        elapsed = timestamps[-1] - timestamps[0]
        if not 30000 <= elapsed <= 35000 or previous_end is not None and timestamps[0] <= previous_end:
            raise ValueError("稳定性分段时长或跨段时间无效")
        if previous_frame_end is not None:
            gap = timestamps[0] - previous_frame_end
            segment_gaps.append({"before_index":index,"total_ms":gap,
                                 "recorded_action_ms":previous_action_duration,
                                 "outside_recorded_actions_ms":gap-previous_action_duration})
        previous_frame_end = timestamps[-1]
        previous_action_duration = 0
        previous_end = timestamps[-1]
        if workflow:
            tasks = report.get("longTasks", {})
            supported = tasks.get("supported")
            if type(supported) is not bool or task_support is not None and supported != task_support:
                raise ValueError("长任务支持状态缺失或发生变化")
            task_support = supported
            count, maximum = tasks.get("count"), tasks.get("maxDurationMs")
            if supported:
                if type(count) is not int or not 0 <= count <= 1000000 or type(maximum) not in (int,float) \
                        or not math.isfinite(maximum) or not 0 <= maximum <= 180000:
                    raise ValueError("长任务摘要无效")
                task_counts.append(count); task_maxima.append(maximum)
            elif count is not None or maximum is not None:
                raise ValueError("不支持的长任务不能填零")
            items = report.get("interactions", [])
            if not isinstance(items,list) or any(not isinstance(item,dict) for item in items):
                raise ValueError("动作回执结构无效")
            expected = ["viewer-open","favorite-add","favorite-remove","viewer-close"]
            if index == 1 or index % 10 == 0:
                expected.append("query-refresh")
            if preview_goal:
                coverage = report.get("coverage", {})
                if not isinstance(coverage, dict) or set(coverage) != {"goal","decodedPosts","pageChanges"} \
                        or coverage.get("goal") != preview_goal or any(type(coverage.get(name)) is not int
                        or not previous_coverage[name] <= coverage[name] <= bound
                        for name,bound in (("decodedPosts",2000),("pageChanges",60))):
                    raise ValueError("预览覆盖计数缺失、回退或超出范围")
                difference = coverage["pageChanges"] - previous_coverage["pageChanges"]
                if difference not in (0,1):
                    raise ValueError("每段只允许一次分页")
                if difference:
                    expected.append("page-next")
                previous_coverage = coverage
            if [item.get("name") for item in items] != expected:
                raise ValueError("稳定性交互缺失或顺序无效")
            for item in items:
                low,high = item.get("startedMs"),item.get("finishedMs")
                if any(type(value) not in (int,float) or not math.isfinite(value) for value in (low,high)) \
                        or low < previous_end or high < low or high - low > 25000:
                    raise ValueError("稳定性交互时间无效")
                previous_end = high
                previous_action_duration += high-low
                interactions.setdefault(item["name"],[]).append(high-low)
                observation = action_frame_observation(item)
                aggregate = action_frames.setdefault(item["name"],{
                    "measured_actions":0,"unmeasured_actions":0,"callbacks":0,
                    "intervals":[],"silences":[]})
                if observation is None:
                    aggregate["unmeasured_actions"] += 1
                else:
                    aggregate["measured_actions"] += 1
                    aggregate["callbacks"] += observation["callback_count"]
                    aggregate["intervals"].extend(observation["intervals_ms"])
                    aggregate["silences"].append(observation["max_silence_ms"])
        parts = {}
        for name, low, high in (("down",0,10000),("up",10000,20000),("idle",20000,elapsed)):
            # 区间边界两侧的帧仍在完整轨迹中，分段统计不把跨边界间隔计入任一小段。
            values = [value for value in timestamps if low <= value - timestamps[0] <= high]
            parts[name] = summarize_frames(values, refresh_hz)
        phase_samples = [sample for sample in samples
                         if origin + timestamps[0] <= sample["utc_epoch_ms"] <= origin + timestamps[-1]]
        cpu = [sample["cpu_percent_one_core"] for sample in phase_samples
               if sample.get("cpu_percent_one_core") is not None]
        pss_values = [sample["pss_sum_bytes"] for sample in phase_samples if sample.get("pss_sum_bytes") is not None]
        phases.append({"index": index, "duration_ms": elapsed, "parts":parts,
                       "resources": {"samples":len(phase_samples), "cpu_p95_one_core":percentile(cpu,.95),
                                     "pss_median_bytes":percentile(pss_values,.5),
                                     "pss_peak_bytes":max(pss_values,default=None)}, **summary})
    # 进程树PSS缺项不填零；记录趋势，候选门槛由实际场景另行冻结。
    pss = [(sample["utc_epoch_ms"], sample["pss_sum_bytes"]) for sample in samples
           if sample.get("pss_sum_bytes") is not None]
    window_ms = min(300000, duration_seconds * 1000 / 4)
    start = checkpoints[0]["report"]["phases"][0]["timestampsMs"][0]
    # 资源采样同时记录墙钟，按WebView timeOrigin关联；单调时钟继续用于CPU和超时。
    beginning = origin + start
    end = origin + previous_end
    first = [value for elapsed, value in pss if beginning <= elapsed <= beginning + window_ms]
    last = [value for elapsed, value in pss if end - window_ms <= elapsed <= end]
    first_median, last_median = percentile(first, .5), percentile(last, .5)
    trend = memory_trend([(checkpoints[phase["index"]-1]["report"]["phases"][0]["timestampsMs"][0],
                           phase["resources"]["pss_median_bytes"])
                          for phase in phases if phase["resources"]["pss_median_bytes"] is not None])
    return {"duration_seconds": duration_seconds, "checkpoint_count": len(checkpoints),
            "frames_duration_ms": sum(phase["duration_ms"] for phase in phases),
            "first_frame_ms": start, "segments": phases,
            "between_segments": {"count":len(segment_gaps),"gaps":segment_gaps,
                                 "p95_total_ms":percentile([gap["total_ms"] for gap in segment_gaps],.95),
                                 "max_total_ms":max((gap["total_ms"] for gap in segment_gaps),default=None),
                                 "max_outside_recorded_actions_ms":max((gap["outside_recorded_actions_ms"] for gap in segment_gaps),default=None)},
            "pss_trend": {"window_ms": window_ms, "first_samples": len(first), "last_samples": len(last),
                          "first_median_bytes": first_median, "last_median_bytes": last_median,
                          "delta_bytes": last_median - first_median if first_median is not None and last_median is not None else None,
                          "linear_fit":trend,
                          "missing_samples": sum(sample.get("pss_sum_bytes") is None for sample in samples)},
            "interactions": {name:{"count":len(values),"p95_ms":percentile(values,.95),
                                    "p99_ms":percentile(values,.99),"max_ms":max(values)}
                             for name,values in interactions.items()},
            "action_frames": {name:{"measured_actions":value["measured_actions"],
                                    "unmeasured_actions":value["unmeasured_actions"],
                                    "callback_count":value["callbacks"],
                                    "interval_count":len(value["intervals"]),
                                    "interval_p95_ms":percentile(value["intervals"],.95),
                                    "interval_p99_ms":percentile(value["intervals"],.99),
                                    "interval_max_ms":max(value["intervals"],default=None),
                                    "max_silence_ms":max(value["silences"],default=None)}
                              for name,value in action_frames.items()},
            "long_tasks": {"supported":task_support,"count":sum(task_counts) if task_support else None,
                           "max_duration_ms":max(task_maxima,default=None)},
            "preview_coverage": previous_coverage if preview_goal else None,
            "cache_model": configuration,
            "instrumentation": actual_instrumentation,
            "preview_mode": preview_mode_result,
            "dom_cohort": dom_cohort_summary(checkpoints,dom_cohort),
            "native_frames": native_frame_summary(checkpoints,native_frames),
            "queue_lifecycle": queue_lifecycle_summary(checkpoints),
            "preview_ipc": preview_ipc_summary(checkpoints),
            "offline_format": offline_format_summary(checkpoints, offline_preview_format) if preview_mode == 'normal' else None,
            "live_grid": live_grid_summary(checkpoints, live_grid),
            "budget_frozen": False}


def inspect_workflow_database(runtime, query_expected, view_expected=True):
    """仅核对本次专属数据库的计数，不读取账号／图片ID／正文。"""
    path = runtime / "data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3"
    with closing(sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro", uri=True)) as connection:
        integrity = connection.execute("PRAGMA quick_check").fetchall() == [("ok",)]
        foreign_keys = not connection.execute("PRAGMA foreign_key_check").fetchall()
        favorites = connection.execute("SELECT count(*) FROM local_favorites").fetchone()[0]
        views = connection.execute("SELECT count(*) FROM view_history").fetchone()[0]
        queries = connection.execute("SELECT count(*) FROM search_history").fetchone()[0]
        queued = connection.execute("SELECT count(*) FROM sync_operations").fetchone()[0]
    return {"passed":integrity and foreign_keys and favorites == 0 and (views >= 1 if view_expected else views == 0)
                     and queries >= (2 if query_expected else 1) and queued == 0,
            "quick_check_ok":integrity,"foreign_keys_ok":foreign_keys,
            "favorites_remaining":favorites,"view_records":views,"query_records":queries,"sync_operations":queued}


def summarize_download_probe(probe, expected_variant):
    if expected_variant not in ('preview','sample','jpeg','original') or not isinstance(probe, dict) or probe.get('variant') != expected_variant:
        raise ValueError('下载观测变体缺失或不匹配')
    ids = probe.get('postIds')
    if not isinstance(ids,list) or len(ids)!=2 or any(type(n) is not int or not 1<=n<=9007199254740991 for n in ids) or len(set(ids))!=2:
        raise ValueError('下载图片身份不完整')
    if type(probe.get('acceptedTasks')) is not int or probe['acceptedTasks']!=2 or type(probe.get('completedTasks')) is not int or probe['completedTasks']!=2:
        raise ValueError('未完成两条独立保存任务')
    grid=probe.get('gridPostIds')
    if not isinstance(grid,list) or not 2<=len(grid)<=100 or any(type(n) is not int or not 1<=n<=9007199254740991 for n in grid) or len(set(grid))!=len(grid) or not set(ids).issubset(grid):
        raise ValueError('缺少有界网格身份覆盖')
    rows=probe.get('samples')
    if not isinstance(rows,list) or not 2<=len(rows)<=512:
        raise ValueError('缺少有界下载活动轨迹')
    previous=None; overlap=0; gaps=[]
    for row in rows:
        if not isinstance(row,dict): raise ValueError('活动轨迹格式错误')
        timestamp=row.get('elapsedMs')
        if type(timestamp) not in (int,float) or not math.isfinite(timestamp) or not 0<=timestamp<=90000:
            raise ValueError('活动轨迹时钟无效')
        for key in ('activeTasks','readingTasks','writingTasks','committingTasks'):
            if type(row.get(key)) is not int or not 0<=row[key]<=2: raise ValueError('活动任务数无效')
        if sum(row[key] for key in ('readingTasks','writingTasks','committingTasks'))>row['activeTasks']:
            raise ValueError('活动阶段数不一致')
        maximum=(32 if expected_variant=='original' else 16)*1024*1024
        if any(type(row.get(key)) is not int or not 0<=row[key]<=maximum for key in ('receivedBytes','writtenBytes')) or row['writtenBytes']>row['receivedBytes']:
            raise ValueError('活动字节无效')
        if row['activeTasks']==0 and row['receivedBytes']!=0: raise ValueError('空闲观测残留字节')
        if previous is not None:
            delta=timestamp-previous['elapsedMs']
            if delta<=0: raise ValueError('活动轨迹乱序或重复')
            gaps.append(delta)
            if delta<=500 and previous['activeTasks']==row['activeTasks']==2: overlap+=delta
        previous=row
    if rows[0]['activeTasks']!=0 or rows[-1]['activeTasks']!=0: raise ValueError('缺少首尾空闲边界')
    return {'valid':True,'variant':expected_variant,'post_ids':ids,'grid_post_ids':grid,'accepted_tasks':2,'completed_tasks':2,
            'sample_count':len(rows),'max_active_tasks':max(row['activeTasks'] for row in rows),
            'two_task_samples':sum(row['activeTasks']==2 for row in rows),
            'two_task_observed_interval_ms':overlap,'max_sample_gap_ms':max(gaps,default=None),
            'sampling_target_ms':100,'sustained_competition_verified':False}


def inspect_download_files(runtime, variant, ids):
    root=runtime/'data/io.github.ChasYuan.animewallpaper'
    path=root/'wallpaper.sqlite3'
    if path.is_symlink() or (root/'saved-previews').is_symlink(): raise ValueError('下载测试目录无效')
    with closing(sqlite3.connect(path.resolve(strict=True).as_uri()+'?mode=ro',uri=True)) as connection:
        integrity=connection.execute('PRAGMA quick_check').fetchone()==('ok',) and not connection.execute('PRAGMA foreign_key_check').fetchall()
        format_column='format' if any(row[1]=='format' for row in connection.execute('PRAGMA table_info(downloads)')) else "'jpeg'"
        tasks=connection.execute(f'SELECT site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification,{format_column} FROM downloads').fetchall()
    if not integrity or len(tasks)!=2 or sorted(row[1] for row in tasks)!=sorted(ids): raise ValueError('下载任务与观测不一致')
    receipts=[]
    for site,post,kind,destination,state,expected,committed,digest,pending,image_format in tasks:
        if image_format not in ('jpeg','png') or image_format=='png' and variant!='original': raise ValueError('下载记录格式未验证')
        extension='png' if image_format=='png' else 'jpg'
        candidate=root/'saved-previews'/f'yandere-{post}-{variant}.{extension}'
        maximum=512*1024 if variant=='preview' else (16 if variant=='original' and image_format=='jpeg' else 8)*1024*1024
        if site!='yandere' or kind!=variant or state!='completed' or pending or expected!=committed or not 0<expected<=maximum or destination!=str(candidate.resolve()) or candidate.is_symlink() or candidate.stat().st_size!=expected:
            raise ValueError('下载文件未按受控目录完成')
        if hashlib.sha256(candidate.read_bytes()).hexdigest()!=digest: raise ValueError('下载文件摘要不一致')
        receipts.append({'post_id':post,'bytes':expected,'sha256':digest,'format':image_format})
    return {'passed':True,'database_integrity':'ok','verified_files':receipts}


def sample_runtime_disk(runtime):
    result = {}
    for name in ("cache", "data", "config"):
        size, count = 0, 0
        directory = runtime / name
        try:
            if not directory.is_dir() or directory.is_symlink():
                raise OSError("测量目录不可用")
            for path in directory.rglob("*"):
                if path.is_symlink():
                    raise OSError("测量目录出现链接")
                if path.is_file():
                    size += path.stat().st_size
                    count += 1
            result[name] = {"bytes":size,"files":count}
        except OSError:
            result[name] = None  # 并发删除／不可读时不能填零，保留不完整样本。
    return result


def web_cache_probe_summary(webview, samples, requested=False, idle_control=False):
    value = (webview or {}).get('webCacheProbe')
    if not requested and value is None: return None
    keys = {'callAccepted','callStartedMs','callReturnedMs','observationEndedMs'}
    optional = {'domCohortAfter','idleControl','clearCompletionConfirmed','clearMethod'}
    if not requested or not isinstance(value,dict) or not keys <= set(value) <= keys|optional or type(value.get('idleControl',False)) is not bool or value.get('idleControl',False) != idle_control or value.get('callAccepted') is not (not idle_control):
        raise ValueError('原生缓存干预回执范围无效')
    completion = value.get('clearCompletionConfirmed')
    method = value.get('clearMethod')
    legacy = 'clearCompletionConfirmed' not in value and 'clearMethod' not in value
    if not legacy and not (idle_control and completion is False and 'clearMethod' not in value) \
            and not (not idle_control and completion is True and method == 'website-data-manager-memory-disk'):
        raise ValueError('原生缓存异步完成回执无效')
    times = [value[key] for key in ('callStartedMs','callReturnedMs','observationEndedMs')]
    origin = webview.get('timeOriginMs')
    if any(type(time) not in (int,float) or not math.isfinite(time) or time < 0 for time in times) \
            or not times[0] <= times[1] <= times[2] or not 59000 <= times[2]-times[1] <= 65000 \
            or type(origin) not in (int,float) or not math.isfinite(origin) or origin <= 0:
        raise ValueError('原生缓存干预时间无效')
    before = [row for row in samples if origin+times[0]-60000 <= row['utc_epoch_ms'] < origin+times[0]]
    after = [row for row in samples if origin+times[2]-30000 <= row['utc_epoch_ms'] <= origin+times[2]]
    identities = lambda rows: {tuple((p['pid'],p['start_ticks']) for p in row.get('process_samples') or []) for row in rows}
    before_identity,after_identity = identities(before),identities(after)
    same_processes = len(before_identity) == 1 and before_identity == after_identity and () not in before_identity
    before_pss = [row['pss_sum_bytes'] for row in before if row.get('pss_sum_bytes') is not None]
    after_pss = [row['pss_sum_bytes'] for row in after if row.get('pss_sum_bytes') is not None]
    complete = bool(before and after) and len(before_pss)==len(before) and len(after_pss)==len(after) and same_processes
    before_median,after_median = (percentile(before_pss,.5),percentile(after_pss,.5)) if complete else (None,None)
    dom_after = value.get('domCohortAfter')
    dom = dom_cohort_summary([{'report':{'domCohort':webview.get('domCohort')}},{'report':{'domCohort':dom_after}}],True) if dom_after is not None else None
    return {'call_accepted':not idle_control,'idle_control':idle_control,'clear_completion_confirmed':completion is True,
            'clear_method':method,'call_duration_ms':times[1]-times[0],'pre_window_ms':60000,'post_window_ms':30000,
            'before_samples':len(before),'after_samples':len(after),'same_process_identities':same_processes,
            'complete_pss_comparison':complete,'before_median_pss_bytes':before_median,'after_median_pss_bytes':after_median,
            'delta_bytes':after_median-before_median if complete else None,'dom_cohort_after':dom,
            'scope':('本测试上下文仅空闲60秒，未调用清缓存；匹配干预组另行运行' if idle_control else
                     ('本测试上下文内存／磁盘缓存异步清除完成后空闲60秒；不保证内存归还' if completion is True else
                      '本测试上下文调用缓存清除后空闲60秒；旧回执未确认异步清除完成'))
                    +'；缺样本或进程变化保持未知；单次下降不证明具体缓存或泄漏根因，不修改生产策略'}


def image_visibility_summary(checkpoints, requested='default'):
    if requested not in ('default', 'visible', 'hidden'):
        raise ValueError('图片CSS可见性模式无效')
    previous = None
    for item in checkpoints:
        report = item['report']
        value = report.get('imageVisibility')
        if requested == 'default':
            if value is not None:
                raise ValueError('未请求图片CSS可见性对照')
            continue
        if not isinstance(value, dict) or set(value) != {'protocol', 'mode', 'checks', 'images', 'mismatches'} \
                or value['protocol'] != 'ANIMEWALLPAPER_IMAGE_VISIBILITY_V1' or value['mode'] != requested \
                or any(type(value[key]) is not int for key in ('checks', 'images', 'mismatches')) \
                or not 1 <= value['checks'] <= 60 or not value['checks'] <= value['images'] <= 256 * value['checks'] \
                or value['mismatches'] != 0 or report.get('previewMode') != 'normal' \
                or report.get('resourceUriMode') != 'unique' \
                or any(report.get(key) is not None for key in ('live', 'liveGrid', 'coverage', 'transportProbe', 'imageReady', 'webCacheProbe', 'interactions')):
            raise ValueError('图片CSS可见性回执不匹配或观察缺失')
        if previous and (value['checks'] <= previous['checks'] or value['images'] <= previous['images']):
            raise ValueError('图片CSS可见性观察未增加')
        previous = value
    if requested != 'default' and previous is None:
        raise ValueError('缺少图片CSS可见性回执')
    return previous


def require_measurement_binary(binary, stability, dom_cohort=False, native_frames=False, web_cache_probe=False, resource_uri_mode='unique', image_ready_mode='default', image_cohort=False, transport='custom', image_visibility='default'):
    """普通Release不会注入脚本；启动前拒绝，避免空等到超时。"""
    markers = [b"M1_PERFORMANCE ", PREFLIGHT_PROTOCOL.encode()]
    if stability:
        markers.append(b"M1_STABILITY ")
    if image_cohort: markers.append(b'ANIMEWALLPAPER_IMAGE_COHORT_V1')
    if native_frames: markers.extend((b'read_native_frame_history',b'measurement_native_frame_trace'))
    if web_cache_probe: markers.append(b'clear_measurement_web_cache')
    if resource_uri_mode == 'stable-offline': markers.append(b'diagnostic-stable-')
    if transport == 'loopback': markers.append(b'ANIMEWALLPAPER_TRANSPORT_PROBE_V1')
    if image_visibility != 'default': markers.append(b'ANIMEWALLPAPER_IMAGE_VISIBILITY_V1')
    with binary.open("rb") as source:
        if not os.fstat(source.fileno()).st_size:
            raise ValueError("测量产物为空，请使用smoke-test构建")
        with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as data:
            if any(data.find(marker) < 0 for marker in markers):
                raise ValueError("产物缺少测量回执入口，请使用smoke-test构建")
        frontend = inspect_frontend(binary, descriptor=source.fileno())
    if not frontend['bridge'] or dom_cohort and not frontend['domCohort'] \
            or image_ready_mode != 'default' and not frontend['imageReady']:
        raise ValueError('产物缺少前端测量桥，请设置VITE_ANIMEWALLPAPER_PERFORMANCE=1重新构建')


def parse_measurement_receipts(lines):
    """截断／畸形回执保留失败计数；仍能保存已取得的资源样本。"""
    reports, checkpoints, invalid = [], [], 0
    for line in lines:
        prefix = next((value for value in ("M1_PERFORMANCE ","M1_STABILITY ") if line.startswith(value)), None)
        if prefix is None:
            continue
        try:
            value = json.loads(line[len(prefix):])
            report = value.get("report") if prefix == "M1_STABILITY " and isinstance(value,dict) else value
            if not isinstance(report,dict) or type(report.get("passed")) is not bool \
                    or not isinstance(report.get("stage"),str) or not isinstance(report.get("phases"),list):
                raise ValueError("无效回执结构")
            for phase in report["phases"]:
                if not isinstance(phase,dict) or not isinstance(phase.get("name"),str) \
                        or not isinstance(phase.get("timestampsMs"),list):
                    raise ValueError("无效帧结构")
                # 即使失败回执也必须保留有效轨迹；刷新率不影响此处合法性检查。
                summarize_frames(phase["timestampsMs"],60)
            if prefix == "M1_STABILITY ":
                if type(value.get("index")) is not int or not 1 <= value["index"] <= 60:
                    raise ValueError("无效分段编号")
                checkpoints.append(value)
            else:
                reports.append(value)
        except (ValueError, TypeError):
            invalid += 1
    return reports, checkpoints, invalid


def run(binary, output, refresh_hz, scenario="offline", duration_seconds=1800, workflow=False, preview_goal=0, cache_model="default", instrumentation="full", offline_preview_format="svg", preview_mode="normal", dom_cohort=False, native_frames=False, web_cache_probe=False, gdk_backend="x11", web_cache_idle_control=False, resource_uri_mode='unique', download_variant='preview', original_file_selection='largest', original_format='all', image_ready_mode='default', image_cohort=False, transport='custom', image_visibility='default'):
    if image_visibility not in ('default','visible','hidden') or image_visibility != 'default' and (scenario != 'stability' or workflow or preview_goal or preview_mode != 'normal' or resource_uri_mode != 'unique' or web_cache_probe or cache_model != 'default' or image_ready_mode != 'default' or offline_preview_format != 'svg' or dom_cohort or image_cohort or native_frames or transport != 'custom'):
        raise ValueError('图片CSS可见性仅用于离线SVG正常预览的单变量对照')
    if transport not in ('custom','loopback') or transport == 'loopback' and (scenario != 'stability' or workflow or preview_goal or preview_mode != 'normal' or resource_uri_mode != 'unique' or web_cache_probe or cache_model != 'default' or image_ready_mode != 'default' or offline_preview_format != 'svg' or dom_cohort or image_cohort or native_frames):
        raise ValueError('回环传输只用于离线SVG正常预览的单变量对照')
    if download_variant not in ('preview','sample','jpeg','original') or download_variant!='preview' and scenario!='live':
        raise ValueError('大图竞争只用于live短程场景')
    if image_ready_mode not in ('default','decode','load') or image_ready_mode != 'default' and (scenario != 'stability' or workflow or preview_goal or preview_mode != 'normal' or resource_uri_mode != 'unique' or web_cache_probe):
        raise ValueError('图片就绪对照仅用于离线正常预览无交互／无其他干预')
    if original_file_selection not in ('largest','smallest') or original_file_selection!='largest' and (download_variant!='original' or scenario!='live'):
        raise ValueError('原文件任务对照只支持live／original的largest或smallest')
    if original_format not in ('all','jpeg','png') or original_format!='all' and (download_variant!='original' or scenario!='live'):
        raise ValueError('原文件格式仅用于live／original有界测量')
    if resource_uri_mode not in ('unique','stable-offline') or resource_uri_mode != 'unique' and (scenario != 'stability' or workflow or preview_goal or preview_mode != 'normal' or web_cache_probe):
        raise ValueError('稳定资源地址仅用于离线正常预览无交互／无缓存干预对照')
    if type(web_cache_idle_control) is not bool or web_cache_idle_control and not web_cache_probe:
        raise ValueError('空闲对照须显式启用缓存诊断观察阶段')
    if gdk_backend not in ('x11', 'wayland'):
        raise ValueError('本机诊断后端仅支持x11或wayland')
    if type(web_cache_probe) is not bool or web_cache_probe and (scenario != 'stability' or workflow or preview_mode != 'normal' or preview_goal):
        raise ValueError('原生缓存诊断仅用于离线正常预览滚动')
    if type(native_frames) is not bool or native_frames and not scenario.startswith('stability'):
        raise ValueError('原生帧历史仅用于稳定性诊断')
    if type(image_cohort) is not bool or image_cohort and (not dom_cohort or scenario != 'stability' or workflow or preview_mode != 'normal' or web_cache_probe):
        raise ValueError('图片弱引用观察需要离线正常预览与卡片观察，不叠加交互或缓存干预')
    if type(dom_cohort) is not bool or dom_cohort and not scenario.startswith('stability'):
        raise ValueError('DOM弱引用观察仅用于稳定性诊断')
    if preview_mode not in ('normal','placeholder','lease-only') or preview_mode != 'normal' and (scenario != 'stability' or workflow or preview_goal):
        raise ValueError('关闭预览仅用于离线滚动定位')
    if scenario == 'stability-live-grid' and (workflow or preview_goal):
        raise ValueError('真实同网格仅滚动验收；交互分页须另用既有场景')
    if offline_preview_format not in ('svg','jpeg') or offline_preview_format != 'svg' and scenario != 'stability':
        raise ValueError('JPEG格式对照仅用于离线稳定性测试')
    if preview_goal not in (0,48,300) or preview_goal and (scenario != "stability-live" or not workflow):
        raise ValueError("不同预览覆盖仅用于真实稳定性交互，目标为48或300")
    if cache_model not in ("default","document-browser","document-viewer") \
            or cache_model != "default" and not scenario.startswith("stability"):
        raise ValueError("缓存模型对照仅用于本机稳定性测试构建")
    if instrumentation not in ("full","light") or instrumentation != "full" and not scenario.startswith("stability"):
        raise ValueError("仪器对照仅用于稳定性测试构建")
    if not Path("/proc/self/stat").exists():
        raise RuntimeError("本采样器仅支持 Linux /proc")
    binary = binary.resolve(strict=True)
    stability = scenario.startswith("stability")
    require_measurement_binary(binary, stability, dom_cohort, native_frames, web_cache_probe, resource_uri_mode, image_ready_mode, image_cohort, transport, image_visibility)
    require_unlocked_desktop()
    output.mkdir(parents=True, exist_ok=False)  # 不覆盖已有测量或用户数据。
    # 长程期间外部构建可能替换target产物；始终执行并摘要本批次固定副本。
    measured_binary = output.resolve() / "measured-release"
    shutil.copy2(binary, measured_binary)
    binary = measured_binary
    # 源路径可能在首轮预检后被并行构建替换；GUI只执行本批已复核副本。
    require_measurement_binary(binary, stability, dom_cohort, native_frames, web_cache_probe, resource_uri_mode, image_ready_mode, image_cohort, transport, image_visibility)
    # 保存本批启动时的工具源码，后续项目编辑不覆盖复验依据。
    sampler_directory = output / 'sampler'
    sampler_directory.mkdir()
    sampler_sources = {}
    for name in ('measure_performance.py','measurement_preflight.py','collect_environment.py','check_desktop.py','jsc_gc.py'):
        target = sampler_directory / name
        shutil.copy2(Path(__file__).resolve().parent / name,target)
        sampler_sources[name] = hashlib.sha256(target.read_bytes()).hexdigest()
    environment = collect(include_display=True)
    environment["probes"] = {name: result for name, result in environment["probes"].items()
                              if name in ("display", "native_libraries", "graphics")}
    child_env = os.environ.copy()
    if stability and (not 60 <= duration_seconds <= 1800 or duration_seconds % 30):
        raise ValueError("稳定性时长须为60..1800秒且是30的倍数")
    mode = {"offline":"performance", "live":"performance-live",
            "stability":"performance-stability", "stability-live":"performance-stability-live", "stability-live-grid":"performance-stability-live-grid"}[scenario]
    child_env.update(ANIMEWALLPAPER_SMOKE=mode, ANIMEWALLPAPER_DOWNLOAD_VARIANT=download_variant, ANIMEWALLPAPER_STABILITY_SECONDS=str(duration_seconds),
                     ANIMEWALLPAPER_ORIGINAL_FILE_SELECTION=original_file_selection,
                     ANIMEWALLPAPER_ORIGINAL_FORMAT=original_format,
                     ANIMEWALLPAPER_STABILITY_INTERACTIONS="1" if workflow else "0",
                     ANIMEWALLPAPER_STABILITY_COVERAGE_GOAL=str(preview_goal),
                     ANIMEWALLPAPER_STABILITY_CACHE_MODEL=cache_model,
                     ANIMEWALLPAPER_STABILITY_INSTRUMENTATION=instrumentation,
                     ANIMEWALLPAPER_STABILITY_PREVIEW_MODE=preview_mode,
                     ANIMEWALLPAPER_STABILITY_IMAGE_VISIBILITY=image_visibility,
                     ANIMEWALLPAPER_STABILITY_RESOURCE_URI_MODE=resource_uri_mode,
                     ANIMEWALLPAPER_STABILITY_TRANSPORT=transport,
                     ANIMEWALLPAPER_STABILITY_IMAGE_READY_MODE=image_ready_mode,
                     ANIMEWALLPAPER_STABILITY_DOM_COHORT='1' if dom_cohort else '0',
                     ANIMEWALLPAPER_STABILITY_IMAGE_COHORT='1' if image_cohort else '0',
                     ANIMEWALLPAPER_STABILITY_NATIVE_FRAMES='1' if native_frames else '0',
                     ANIMEWALLPAPER_STABILITY_WEB_CACHE_PROBE='1' if web_cache_probe else '0',
                     ANIMEWALLPAPER_STABILITY_WEB_CACHE_IDLE_CONTROL='1' if web_cache_idle_control else '0',
                     ANIMEWALLPAPER_OFFLINE_PREVIEW_FORMAT=offline_preview_format,
                     WEBKIT_DISABLE_DMABUF_RENDERER="1", GDK_BACKEND=gdk_backend)
    for variable, directory in (("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config")):
        path = output / "runtime" / directory
        path.mkdir(parents=True)
        child_env[variable] = str(path.resolve())
    samples = []
    disk_samples = []
    next_disk_sample = 0
    known = set()
    previous_ticks = {}
    tick_rate = os.sysconf("SC_CLK_TCK")
    started = time.monotonic()
    timed_out = False
    # 原生诊断可能由其他线程分段写入stderr，避免混入结构化stdout回执。
    with (output / "webview.log").open("w+") as log, (output / 'native.log').open('x') as native_log:
        process = subprocess.Popen([str(binary)], env=child_env, stdout=log, stderr=native_log, start_new_session=True)
        try:
            previous_time = started
            while process.poll() is None:
                now = time.monotonic()
                tree, pss = sample_tree(process.pid, known)
                delta_ticks = sum(max(0, stat["ticks"] - previous_ticks.get(identity, 0))
                                  for identity, stat in tree.items())
                details = [{"pid":identity[0],"start_ticks":identity[1],"role":stat["role"],
                            "rss_bytes":stat["rss_bytes"],"pss_bytes":stat["pss_bytes"],
                            "cpu_percent_one_core":max(0,stat["ticks"]-previous_ticks[identity])/tick_rate/max(now-previous_time,.001)*100
                            if identity in previous_ticks else None}
                           for identity,stat in sorted(tree.items())] if len(tree) <= 128 else None
                for identity, stat in tree.items():
                    previous_ticks[identity] = stat["ticks"]
                samples.append({
                    "elapsed_ms": (now - started) * 1000,
                    "utc_epoch_ms": time.time() * 1000,
                    "processes": len(tree),
                    "process_samples": details,
                    "rss_sum_bytes": sum(stat["rss_bytes"] for stat in tree.values()),
                    "pss_sum_bytes": pss,
                    "cpu_percent_one_core": delta_ticks / tick_rate / max(now - previous_time, .001) * 100 if samples else None,
                })
                previous_time = now
                if stability and now >= next_disk_sample:
                    disk_samples.append({"elapsed_ms":(now-started)*1000,
                                         "directories":sample_runtime_disk(output / "runtime")})
                    next_disk_sample = now + 5
                if now - started > (duration_seconds + (180 if scenario == "stability-live-grid" else 120) if stability else 95 if scenario == "live" else 65):
                    timed_out = True
                    break
                time.sleep(.2)
        finally:
            # 仅收尾本采样器创建的进程组，包括异常／Ctrl-C 路径。
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
        log.seek(0)
        lines = log.readlines()
        reports, checkpoints, invalid_receipts = parse_measurement_receipts(lines)
    webview = reports[0] if len(reports) == 1 else None
    report = {
        "schema_version": 1,
        "environment": environment,
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "scenario": f"{scenario}-{duration_seconds}s-down-up-idle-30s" if stability else f"live-jpeg-24-cold-warm-{download_variant}-burst" if scenario == "live" else "offline-svg-1000-idle-2s-down-6s-up-6s-settle-2s",
        "workflow": workflow,
        "preview_goal": preview_goal,
        "requested_cache_model": cache_model,
        "requested_instrumentation": instrumentation,
        "requested_preview_mode": preview_mode,
        "requested_resource_uri_mode": resource_uri_mode,
        "requested_transport": transport,
        "requested_image_visibility": image_visibility,
        "requested_image_ready_mode": image_ready_mode,
        "requested_download_variant": download_variant,
        "requested_original_file_selection": original_file_selection if download_variant=='original' else None,
        "requested_original_format": original_format if download_variant=='original' else None,
        "requested_dom_cohort": dom_cohort,
        "requested_image_cohort": image_cohort,
        "requested_native_frames": native_frames,
        "requested_web_cache_probe": web_cache_probe,
        "requested_web_cache_idle_control": web_cache_idle_control,
        "sampler_sources": sampler_sources,
        "native_diagnostics_log": 'native.log',
        "requested_jsc_log_gc": child_env.get('JSC_logGC') if child_env.get('JSC_logGC') in ('1','2') else None,
        "requested_offline_preview_format": offline_preview_format if scenario == "stability" else None,
        "declared_display_hz": refresh_hz,
        "compatibility_env": {"WEBKIT_DISABLE_DMABUF_RENDERER": "1", "GDK_BACKEND": gdk_backend},
        "exit_code": process.returncode,
        "timed_out": timed_out,
        "wall_duration_ms": (time.monotonic() - started) * 1000,
        "webview": webview,
        "samples": samples,
        "checkpoints": checkpoints,
        "invalid_receipts": invalid_receipts,
        "disk_samples": disk_samples,
        "limits": ["rAF 回调不等于合成器实际呈现；missed 只是按声明刷新率估算",
                   "RSS 求和重复计算共享页；PSS 缺项时保留 null",
                   "200ms 采样可能遗漏短命子进程／峰值，CPU 不含采样间隔内已退出进程的末段",
                   ("真实300条目同网格，最多20页匿名API样本；无交互写入，不覆盖实体输入、高清、下载／账号竞争" if scenario == "stability-live-grid" else "真实预览每页最多24张；覆盖数量另列，不覆盖高清、长传输或实体输入") if scenario in ("live", "stability-live", "stability-live-grid") else ("离线自生成JPEG图案不覆盖真实源站／网络／磁盘预览冷热缓存或下载竞争" if offline_preview_format == "jpeg" else "离线自绘 SVG 不覆盖 JPEG／网络／磁盘预览冷热缓存或下载竞争"),
                   "readyMs 自 WebView performance.timeOrigin 起算，非全进程启动耗时"],
    }
    if stability:
        report["limits"].append("队列每秒及动作边界采样，Rust仅段末且非事务快照；light每秒及段尾检查DOM，可能遗漏瞬态异常/峰值")
    if image_ready_mode != 'default':
        report['limits'].append('图片就绪诊断仅比较decode Promise与load事件生命周期；load模式的decoded字段只是就绪标记，不代表完整解码／呈现或生产验收')
    if preview_mode != 'normal':
        report['limits'].append('保留同网格滚动但关闭图片读取/解码；placeholder不挂载预览，lease-only仍运行队列与IPC。启动可能加载少量预览，不算普通浏览验收')
    report["frame_summary"] = {phase["name"]: summarize_frames(phase["timestampsMs"], refresh_hz)
                               for phase in webview["phases"]} if webview else {}
    report["resource_summary"] = {
        "max_processes": max((sample["processes"] for sample in samples), default=0),
        "peak_rss_sum_bytes": max((sample["rss_sum_bytes"] for sample in samples), default=0),
        "peak_pss_sum_bytes": max((sample["pss_sum_bytes"] for sample in samples if sample["pss_sum_bytes"] is not None), default=None),
        "p95_cpu_percent_one_core": percentile([sample["cpu_percent_one_core"] for sample in samples if sample["cpu_percent_one_core"] is not None], .95),
    }
    report["process_resource_summary"] = summarize_processes(samples)
    if stability:
        report["disk_summary"] = {name: {
            "peak_bytes":max((item["directories"][name]["bytes"] for item in disk_samples
                              if item["directories"][name] is not None),default=None),
            "missing_samples":sum(item["directories"][name] is None for item in disk_samples),
            "last":disk_samples[-1]["directories"][name] if disk_samples else None,
        } for name in ("cache","data","config")}
    passed = process.returncode == 0 and not timed_out and invalid_receipts == 0 and bool(webview and webview["passed"])
    if report['requested_jsc_log_gc'] is not None:
        try:
            if (output/'native.log').stat().st_size>8*1024*1024: raise ValueError('GC日志超界')
            report['jsc_gc_summary']=summarize_jsc_gc((output/'native.log').read_text(errors='replace'))
        except (OSError,ValueError):
            report['jsc_gc_summary']={'format_observed':None,'reason':'missing_or_out_of_bounds_diagnostic_log'}
    if stability:
        try:
            report["stability_summary"] = summarize_stability(checkpoints, samples, duration_seconds, refresh_hz, workflow, preview_goal, cache_model, instrumentation, offline_preview_format if scenario == "stability" else None, scenario == "stability-live-grid", preview_mode, dom_cohort, native_frames)
            report['stability_summary']['image_cohort'] = dom_cohort_summary(checkpoints, image_cohort, 'imageCohort')
            if image_cohort and webview.get('imageCohort') != checkpoints[-1]['report'].get('imageCohort'):
                raise ValueError('终态图片弱引用样本与分段不一致')
            if scenario == "stability-live-grid" and live_grid_summary([{'report':webview}],True) != report["stability_summary"]["live_grid"]:
                raise ValueError("真实长网格终态不一致")
            if instrumentation_receipt(webview.get("instrumentation") if webview else None,instrumentation) != report["stability_summary"]["instrumentation"]:
                raise ValueError("仪器终态与分段不一致")
            if preview_mode_summary([{'report':webview}],preview_mode) != report['stability_summary']['preview_mode']:
                raise ValueError('终态预览模式与分段不一致')
            if dom_cohort and webview.get('domCohort') != checkpoints[-1]['report'].get('domCohort'):
                raise ValueError('终态DOM样本与分段不一致')
            if native_frames and webview.get('nativeFrames') != checkpoints[-1]['report'].get('nativeFrames'):
                raise ValueError('原生帧最终回执与末段不一致')
            if cache_model_receipt(webview.get("cacheModel") if webview else None,cache_model) != report["stability_summary"]["cache_model"]:
                raise ValueError("终态缓存模型回执不匹配")
            report["process_phase_summary"] = summarize_process_phases(checkpoints,samples)
            report['native_frame_trace_summary'] = native_frame_trace_summary(checkpoints,native_frames)
            report['transport_summary'] = transport_summary(checkpoints, transport)
            if transport_summary([{'report':webview}], transport) != report['transport_summary']:
                raise ValueError('终态传输回执与末段不一致')
            report['resource_uri_mode_summary'] = resource_uri_mode_summary(checkpoints,resource_uri_mode)
            if resource_uri_mode_summary([{'report':webview}],resource_uri_mode) != report['resource_uri_mode_summary']:
                raise ValueError('资源地址模式终态与分段不一致')
            report['image_visibility_summary'] = image_visibility_summary(checkpoints,image_visibility)
            if image_visibility_summary([{'report':webview}],image_visibility) != report['image_visibility_summary']:
                raise ValueError('图片CSS可见性终态与末段不一致')
            report['image_ready_summary'] = image_ready_summary(checkpoints,image_ready_mode)
            if image_ready_summary([{'report':webview}],image_ready_mode) != report['image_ready_summary']:
                raise ValueError('图片就绪终态与分段不一致')
            report['web_cache_probe_summary'] = web_cache_probe_summary(webview,samples,web_cache_probe,web_cache_idle_control)
        except (ValueError, KeyError, TypeError):
            report["stability_summary"] = {"valid": False, "reason": "incomplete_or_invalid_trace"}
            passed = False
        passed = passed and bool(webview and webview["stage"] == "complete")
        if preview_goal:
            coverage = webview.get("coverage", {}) if webview else {}
            passed = passed and isinstance(coverage, dict) and coverage.get("goal") == preview_goal \
                and type(coverage.get("decodedPosts")) is int and coverage["decodedPosts"] >= preview_goal \
                and type(coverage.get("pageChanges")) is int and coverage["pageChanges"] >= math.ceil(preview_goal / 24) - 1 \
                and coverage == checkpoints[-1]["report"].get("coverage")
    if workflow:
        try:
            report["workflow_database"] = inspect_workflow_database(output / "runtime", True)
        except (OSError, sqlite3.Error):
            report["workflow_database"] = {"passed":False,"reason":"database_verification_unavailable"}
        passed = passed and report["workflow_database"]["passed"]
    if scenario == "stability-live-grid":
        try:
            report["grid_database"] = inspect_workflow_database(output / "runtime", False, False)
        except (OSError, sqlite3.Error):
            report["grid_database"] = {"passed":False,"reason":"database_verification_unavailable"}
        passed = passed and report["grid_database"]["passed"]
    if scenario=='live':
        report['limits'].append('双任务同一IPC启动器；100ms观察可能遗漏短生命周期，连续两点皆活动仅为观察间隔估计，不证明持续网络竞争；不以保存成功替代预算')
        try:
            report['download_probe_summary']=summarize_download_probe(webview['live'].get('downloadProbe'),download_variant)
            report['download_files']=inspect_download_files(output/'runtime',download_variant,report['download_probe_summary']['post_ids'])
            if original_format!='all' and any(item['format']!=original_format for item in report['download_files']['verified_files']):
                raise ValueError('实际原文件格式与测量请求不符')
        except (OSError,ValueError,KeyError,TypeError,sqlite3.Error):
            report['download_probe_summary']={'valid':False,'reason':'incomplete_or_invalid_download_evidence'}
            passed=False
    report["execution_passed"] = passed
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps({"passed": passed, "frame_summary": report["frame_summary"], "resource_summary": report["resource_summary"]}, ensure_ascii=False, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", choices=("offline", "live", "stability", "stability-live", "stability-live-grid"), default="offline")
    parser.add_argument('--download-variant',choices=('preview','sample','jpeg','original'),default='preview',help='仅live短程：同一有界双任务启动器比较已开放JPEG变体，单独记录实际重叠覆盖')
    parser.add_argument('--original-file-selection',choices=('largest','smallest'),default='largest',help='仅live／original：固定网格中按声明字节选择最大或最小两条，变量为任务工作包，不隔离字节与尺寸因果')
    parser.add_argument('--original-format',choices=('all','jpeg','png'),default='all',help='仅live／original：限定已登记的原文件格式，字节／文件按实际持久格式核验')
    parser.add_argument("--duration-seconds", type=int, default=1800, help="稳定性测量60..1800秒，30秒倍数；正式长期场景使用1800")
    parser.add_argument("--workflow", action="store_true", help="稳定性场景每段查看/本地收藏往返，首段及每5分钟切换查询；仅操作专属空数据目录")
    parser.add_argument("--preview-goal", type=int, choices=(0,48,300), default=0, help="真实稳定性交互每段至多翻页一次，按站点/图片ID去重解码计数；48仅短验证，正式目标300")
    parser.add_argument("--cache-model", choices=("default","document-browser","document-viewer"), default="default", help="仅Linux稳定性测试，default只读，另两种模型仅设置本测量进程WebView上下文")
    parser.add_argument("--offline-preview-format", choices=("svg","jpeg"), default="svg", help="仅离线稳定性：自生成SVG/JPEG格式定位，不能代替真实JPEG验收")
    parser.add_argument("--instrumentation", choices=("full","light"), default="full", help="full每帧检查DOM，light每秒及段尾检查；两者同滚动/交互与帧轨迹，light可能遗漏瞬态异常/峰值")
    parser.add_argument("--preview-mode", choices=("normal","placeholder","lease-only"), default="normal", help="仅离线无交互滚动：placeholder关闭预览组件，lease-only保留队列与IPC但无读取/解码；不能代替图片链路验收")
    parser.add_argument("--image-visibility", choices=("default","visible","hidden"), default="default", help="仅离线SVG：保留加载与decode，仅改变网格img的CSS可见性；隐藏组不能替代浏览验收")
    parser.add_argument("--image-ready-mode", choices=("default","decode","load"), default="default", help="仅离线正常预览：显式decode与load事件就绪对照；load不作为完整解码／呈现验收，不修改生产策略")
    parser.add_argument("--transport", choices=("custom","loopback"), default="custom", help="仅smoke离线SVG：保持租约及正文，比较自定义协议与回环HTTP；非生产网络入口")
    parser.add_argument("--resource-uri-mode", choices=("unique","stable-offline"), default="unique", help="仅离线正常预览：比较原独立租约地址与同图片稳定地址；保留活动租约与正文，不修改生产策略")
    parser.add_argument("--dom-cohort", action="store_true", help="仅诊断：首批256个已卸载卡片弱引用，每段末计数，不强制GC，未回收不作泄漏结论")
    parser.add_argument("--image-cohort", action="store_true", help="仅离线正常预览：配合dom-cohort，独立观察首批256个卸载img对象；不强制GC")
    parser.add_argument("--native-frames", action="store_true", help="仅Linux诊断：每段采集本窗口GDK after-paint及补读历史，最多8192条／120秒；不驱动帧时钟，不代替正文呈现／实体输入验收")
    parser.add_argument("--web-cache-probe", action="store_true", help="仅离线正常预览：滚动后等待本测试上下文内存／磁盘缓存异步清除完成，再空闲观察60秒；超时不报成功，不修改生产策略")
    parser.add_argument("--web-cache-idle-control", action="store_true", help="配合web-cache-probe，仅同样空闲60秒而不调用清缓存；须同副本与参数单独对照")
    parser.add_argument("--gdk-backend", choices=("x11", "wayland"), default="x11", help="仅本测量子进程选择GTK后端；Wayland能力补验不与X11基线合并")
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="本次专用的全新目录")
    parser.add_argument("--refresh-hz", type=float, required=True, help="实际显示模式；须对照 display 探测原文")
    args = parser.parse_args()
    if not math.isfinite(args.refresh_hz) or not 1 <= args.refresh_hz <= 1000:
        parser.error("刷新率须为 1..1000 的有限数值")
    if not 60 <= args.duration_seconds <= 1800 or args.duration_seconds % 30:
        parser.error("稳定性时长须为60..1800秒且是30的倍数")
    if args.workflow and not args.scenario.startswith("stability"):
        parser.error("--workflow仅用于稳定性场景")
    if args.preview_goal and (args.scenario != "stability-live" or not args.workflow):
        parser.error("--preview-goal需要stability-live及--workflow")
    if args.cache_model != "default" and not args.scenario.startswith("stability"):
        parser.error("--cache-model仅支持稳定性场景")
    raise SystemExit(run(binary=args.binary, output=args.output, refresh_hz=args.refresh_hz,
        scenario=args.scenario, duration_seconds=args.duration_seconds, workflow=args.workflow,
        preview_goal=args.preview_goal, cache_model=args.cache_model, instrumentation=args.instrumentation,
        offline_preview_format=args.offline_preview_format, preview_mode=args.preview_mode,
        dom_cohort=args.dom_cohort, image_cohort=args.image_cohort, native_frames=args.native_frames, web_cache_probe=args.web_cache_probe,
        gdk_backend=args.gdk_backend, web_cache_idle_control=args.web_cache_idle_control,
        resource_uri_mode=args.resource_uri_mode, download_variant=args.download_variant, transport=args.transport,
        original_file_selection=args.original_file_selection, original_format=args.original_format, image_ready_mode=args.image_ready_mode, image_visibility=args.image_visibility))
