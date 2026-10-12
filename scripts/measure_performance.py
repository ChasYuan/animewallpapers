"""Linux Release 离线基线：专属运行目录、rAF 轨迹与 /proc 进程树采样。"""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import signal
import subprocess
import time

from collect_environment import collect
from check_desktop import require_unlocked_desktop


def percentile(values, fraction):
    ordered = sorted(values)
    if not ordered:
        return None
    # nearest-rank，保留原始轨迹以便用其他统计方法复核。
    return ordered[max(0, math.ceil(len(ordered) * fraction) - 1)]


def summarize_frames(timestamps, refresh_hz):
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
        "over_1_5_budget": sum(value > budget * 1.5 for value in intervals),
        "estimated_missed_callbacks": sum(max(0, math.floor(value / budget + .5) - 1) for value in intervals),
    }


def read_stat(path):
    raw = path.read_text()
    # comm 可含空格与括号，不用整行 split 解析字段。
    fields = raw[raw.rfind(")") + 2:].split()
    return {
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
        try:
            lines = (proc_root / str(pid) / "smaps_rollup").read_text().splitlines()
            pss_total += int(next(line.split()[1] for line in lines if line.startswith("Pss:"))) * 1024
        except (OSError, StopIteration, ValueError):
            pss_complete = False
    return result, pss_total if pss_complete and result else None


def run(binary, output, refresh_hz):
    if not Path("/proc/self/stat").exists():
        raise RuntimeError("本采样器仅支持 Linux /proc")
    binary = binary.resolve(strict=True)
    require_unlocked_desktop()
    output.mkdir(parents=True, exist_ok=False)  # 不覆盖已有测量或用户数据。
    environment = collect(include_display=True)
    environment["probes"] = {name: result for name, result in environment["probes"].items()
                              if name in ("display", "native_libraries", "graphics")}
    child_env = os.environ.copy()
    child_env.update(ANIMEWALLPAPER_SMOKE="performance", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    for variable, directory in (("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config")):
        path = output / "runtime" / directory
        path.mkdir(parents=True)
        child_env[variable] = str(path.resolve())
    samples = []
    known = set()
    previous_ticks = {}
    tick_rate = os.sysconf("SC_CLK_TCK")
    started = time.monotonic()
    timed_out = False
    with (output / "webview.log").open("w+") as log:
        process = subprocess.Popen([str(binary)], env=child_env, stdout=log, stderr=log, start_new_session=True)
        try:
            previous_time = started
            while process.poll() is None:
                now = time.monotonic()
                tree, pss = sample_tree(process.pid, known)
                delta_ticks = sum(max(0, stat["ticks"] - previous_ticks.get(identity, 0))
                                  for identity, stat in tree.items())
                for identity, stat in tree.items():
                    previous_ticks[identity] = stat["ticks"]
                samples.append({
                    "elapsed_ms": (now - started) * 1000,
                    "processes": len(tree),
                    "rss_sum_bytes": sum(stat["rss_bytes"] for stat in tree.values()),
                    "pss_sum_bytes": pss,
                    "cpu_percent_one_core": delta_ticks / tick_rate / max(now - previous_time, .001) * 100 if samples else None,
                })
                previous_time = now
                if now - started > 65:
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
        reports = [json.loads(line.removeprefix("M1_PERFORMANCE ")) for line in log if line.startswith("M1_PERFORMANCE ")]
    webview = reports[0] if len(reports) == 1 else None
    report = {
        "schema_version": 1,
        "environment": environment,
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "scenario": "offline-svg-1000-idle-2s-down-6s-up-6s-settle-2s",
        "declared_display_hz": refresh_hz,
        "compatibility_env": {"WEBKIT_DISABLE_DMABUF_RENDERER": "1"},
        "exit_code": process.returncode,
        "timed_out": timed_out,
        "wall_duration_ms": (time.monotonic() - started) * 1000,
        "webview": webview,
        "samples": samples,
        "limits": ["rAF 回调不等于合成器实际呈现；missed 只是按声明刷新率估算",
                   "RSS 求和重复计算共享页；PSS 缺项时保留 null",
                   "200ms 采样可能遗漏短命子进程／峰值，CPU 不含采样间隔内已退出进程的末段",
                   "离线自绘 SVG 不覆盖 JPEG／网络／磁盘预览冷热缓存或下载竞争",
                   "readyMs 自 WebView performance.timeOrigin 起算，非全进程启动耗时"],
    }
    report["frame_summary"] = {phase["name"]: summarize_frames(phase["timestampsMs"], refresh_hz)
                               for phase in webview["phases"]} if webview else {}
    report["resource_summary"] = {
        "max_processes": max((sample["processes"] for sample in samples), default=0),
        "peak_rss_sum_bytes": max((sample["rss_sum_bytes"] for sample in samples), default=0),
        "peak_pss_sum_bytes": max((sample["pss_sum_bytes"] for sample in samples if sample["pss_sum_bytes"] is not None), default=None),
        "p95_cpu_percent_one_core": percentile([sample["cpu_percent_one_core"] for sample in samples if sample["cpu_percent_one_core"] is not None], .95),
    }
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    passed = process.returncode == 0 and not timed_out and bool(webview and webview["passed"])
    print(json.dumps({"passed": passed, "frame_summary": report["frame_summary"], "resource_summary": report["resource_summary"]}, ensure_ascii=False, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="本次专用的全新目录")
    parser.add_argument("--refresh-hz", type=float, required=True, help="实际显示模式；须对照 display 探测原文")
    args = parser.parse_args()
    if not math.isfinite(args.refresh_hz) or not 1 <= args.refresh_hz <= 1000:
        parser.error("刷新率须为 1..1000 的有限数值")
    raise SystemExit(run(args.binary, args.output, args.refresh_hz))
