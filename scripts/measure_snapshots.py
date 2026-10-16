"""独立数据目录验证数据库快照创建／核验／关闭后发布／重启读取；不覆盖恢复日常数据。"""
import argparse
import hashlib
import json
import math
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


def summarize_snapshot_metrics(metrics, refresh_hz):
    if not isinstance(metrics, dict) or not isinstance(metrics.get("operations"), list) or not 1 <= len(metrics["operations"]) <= 16:
        raise ValueError("快照测量缺少有界操作记录")
    frames=metrics.get("framesMs")
    if not isinstance(frames,list) or not 2<=len(frames)<=8192 or any(type(value) not in (int,float) or not math.isfinite(value) or value<0 for value in frames):
        raise ValueError("快照测量缺少帧轨迹")
    summary=summarize_frames(frames,refresh_hz)
    operations=[]
    for operation in metrics["operations"]:
        start,end=operation.get("startedMs"),operation.get("finishedMs")
        if operation.get("name") not in ("backup","restore","verify-database","verify-backup","rehearse-database") or type(start) not in (int,float) or type(end) not in (int,float) or not math.isfinite(start) or not math.isfinite(end) or not 0<=start<=end or end-start>60000:
            raise ValueError("快照测量操作无效")
        selected=[frame for frame in frames if start<=frame<=end]
        operations.append({"name":operation["name"],"duration_ms":end-start,"frames":summarize_frames(selected,refresh_hz),"insufficient_frame_samples":len(selected)<10})
    return {"overall_frames":summary,"operations":operations,"viewport":{"width":metrics.get("width"),"height":metrics.get("height"),"dpr":metrics.get("dpr")}}

def run(binary, output, preview=None, preview_count=1, refresh_hz=160):
    if not 1<=preview_count<=256 or not 1<=refresh_hz<=500:
        raise ValueError("测试数量或声明刷新率越界")
    preview_digest=None
    if preview is not None:
        if preview.is_symlink() or not preview.is_file() or preview.stat().st_size>512*1024 or preview.stat().st_nlink!=1:
            raise ValueError("预览测试输入必须是独立有界文件")
        preview=preview.resolve(strict=True)
        preview_digest=hashlib.sha256(preview.read_bytes()).hexdigest()
    desktop = require_unlocked_desktop()
    binary = binary.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=False)
    copied = output.resolve() / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    environment.pop("ANIMEWALLPAPER_SMOKE_PREVIEW",None)
    if preview is not None: environment["ANIMEWALLPAPER_SMOKE_PREVIEW"]=str(preview)
    environment["ANIMEWALLPAPER_SMOKE_PREVIEW_COUNT"]=str(preview_count)
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output.resolve() / name
        directory.mkdir()
        environment[variable] = str(directory)
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "phases": [], "passed": False}
    actual_environment=collect(include_display=True)
    report["environment"]={"probes":{name:result for name,result in actual_environment["probes"].items() if name in ("display","graphics","native_libraries")}}
    report["preview_fixture"]={"kind":"previously-saved-public-jpeg" if preview else "synthetic-jpeg","sha256":preview_digest,"records":preview_count,"distinct_input_images":1}
    report["declared_display_hz"]=refresh_hz
    report["limits"]=["重复一个已保存JPEG形成多条测试任务，不代表多图真实下载或当前源站网络成功。","rAF回调不是合成器实际呈现；短操作不足10帧不作帧预算判断。","200ms进程树采样可能遗漏短命进程／峰值，RSS求和包含共享页重复计数；不冻结完整性能预算。","不覆盖128MiB最大批次、高清、账号竞争、实体输入或其他平台。"]
    phases = ["snapshots-create", "snapshots-reopen"]
    for phase in phases:
        require_unlocked_desktop()
        environment["ANIMEWALLPAPER_SMOKE"] = phase
        timed_out = False
        samples=[];known=set();previous_ticks={};started=time.monotonic();previous_time=started;tick_rate=os.sysconf("SC_CLK_TCK")
        with (output / (phase + ".log")).open("w+") as log:
            process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                while process.poll() is None:
                    now=time.monotonic();tree,pss=sample_tree(process.pid,known)
                    delta_ticks=sum(max(0,stat["ticks"]-previous_ticks.get(identity,0)) for identity,stat in tree.items())
                    previous_ticks.update({identity:stat["ticks"] for identity,stat in tree.items()})
                    samples.append({"elapsed_ms":(now-started)*1000,"processes":len(tree),"rss_sum_bytes":sum(stat["rss_bytes"] for stat in tree.values()),"pss_sum_bytes":pss,"cpu_percent_one_core":delta_ticks/tick_rate/max(now-previous_time,.001)*100 if samples else None})
                    previous_time=now
                    if now-started>150:timed_out=True;break
                    time.sleep(.2)
            finally:
                if process.poll() is None:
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
            receipts = [json.loads(line.removeprefix("M0_SMOKE ")) for line in log if line.startswith("M0_SMOKE ")]
        receipt = receipts[0] if len(receipts) == 1 else None
        passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == phase + "-preview-restore-complete" and receipt.get("posts") == 2
        metrics=summarize_snapshot_metrics(receipt.get("snapshots"),refresh_hz) if passed else None
        resources={"peak_rss_sum_bytes":max((sample["rss_sum_bytes"] for sample in samples),default=0),"peak_pss_sum_bytes":max((sample["pss_sum_bytes"] for sample in samples if sample["pss_sum_bytes"] is not None),default=None),"max_processes":max((sample["processes"] for sample in samples),default=0),"p95_cpu_percent_one_core":percentile([sample["cpu_percent_one_core"] for sample in samples if sample["cpu_percent_one_core"] is not None],.95)}
        report["phases"].append({"phase": phase, "passed": passed, "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt,"metrics":metrics,"resources":resources,"samples":samples})
        if not passed:
            break
        if phase=="snapshots-create":
            originals=[]
            for offset in range(preview_count):
                found=list((output.resolve()/"data").glob(f"**/saved-previews/yandere-{999999-offset}-preview.jpg"))
                if len(found)!=1 or found[0].is_symlink():
                    report["fixture_cleanup_error"]="expected_test_preview_unavailable";passed=False;break
                originals.append(found[0])
            if not passed:report["phases"][-1]["passed"]=False;break
            for original in originals:original.unlink()
            report["test_sources_removed_before_reopen"]=True
    report["passed"] = len(report["phases"]) == len(phases) and all(phase["passed"] for phase in report["phases"])
    if report["passed"]:
        snapshots=[]
        leftovers=list((output.resolve()/"data").glob("**/database-snapshots/.rehearsal-*"))
        report["rehearsal_temporary_copies_removed"]=len(leftovers)==0
        for manifest in (output.resolve()/"data").glob("**/database-snapshots/snapshot-*/receipt.json"):
            database=manifest.parent/"database.sqlite3"
            if database.is_symlink() or manifest.is_symlink(): raise RuntimeError("测量快照不能是链接")
            metadata=json.loads(manifest.read_text())
            with sqlite3.connect(database.as_uri()+"?mode=ro",uri=True) as connection:
                check=connection.execute("PRAGMA quick_check").fetchone()[0]
                rating=connection.execute("SELECT rating FROM settings").fetchone()[0]
                count=connection.execute("SELECT count(*) FROM local_favorites").fetchone()[0]
            snapshots.append({"sha256_matches":hashlib.sha256(database.read_bytes()).hexdigest()==metadata["sha256"],"quick_check_ok":check=="ok","rating_safe":rating=="safe","favorite_count":count})
        report["snapshot_checks"]=snapshots
        backups=[]
        for manifest in (output.resolve()/"data").glob("**/database-snapshots/snapshot-*/preview-backup/receipt.json"):
            metadata=json.loads(manifest.read_text())
            database_metadata=json.loads((manifest.parent.parent/"receipt.json").read_text())
            entries=metadata["entries"]
            valid=metadata["databaseSha256"]==database_metadata["sha256"] and len(entries)==preview_count and metadata["omittedCount"]==1
            for entry in entries:
                image=manifest.parent/f"task-{entry['taskId']}.jpg"
                valid=valid and not image.is_symlink() and image.stat().st_size==entry["bytes"] and hashlib.sha256(image.read_bytes()).hexdigest()==entry["sha256"]
            backups.append({"verified":valid,"included_count":len(entries),"omitted_count":metadata["omittedCount"]})
        report["preview_backup_checks"]=backups
        report["passed"]=not leftovers and len(snapshots)==2 and len(backups)==2 and all(item["verified"] for item in backups) and all(item["sha256_matches"] and item["quick_check_ok"] and item["rating_safe"] and item["favorite_count"]==31 for item in snapshots)
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    if preview is not None:
        report["input_preview_preserved"]=hashlib.sha256(preview.read_bytes()).hexdigest()==preview_digest
        report["passed"]=report["passed"] and report["input_preview_preserved"]
        (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps({"passed":report["passed"],"preview_fixture":report["preview_fixture"],"phases":[{"phase":item["phase"],"passed":item["passed"],"metrics":item["metrics"],"resources":item["resources"]} for item in report["phases"]]}, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，保留日志与独立测试数据")
    parser.add_argument("--preview",type=Path,help="可选的既有公开测试JPEG，只读；默认自绘JPEG")
    parser.add_argument("--preview-count",type=int,default=1,help="将同一JPEG复制为1至256条测试记录")
    parser.add_argument("--refresh-hz",type=float,default=160,help="声明的显示刷新率，不代表实际呈现")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output,args.preview,args.preview_count,args.refresh_hz))
