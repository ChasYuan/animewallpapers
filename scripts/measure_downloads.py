"""用独立数据目录运行预览保存真实WebView冒烟及重启恢复，不操作日常数据。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
from check_desktop import require_unlocked_desktop


def audit_directory(output):
    """只读核对本批固定目录；不按数据库中的自由路径打开文件。"""
    root = output.resolve() / "data"
    selected = root / "directory-selection-smoke"
    databases = list(root.glob("*/wallpaper.sqlite3"))
    if len(databases) != 1 or databases[0].is_symlink() or selected.is_symlink():
        raise ValueError("unexpected_directory_fixture")
    with sqlite3.connect(databases[0].as_uri() + "?mode=ro", uri=True) as connection:
        if connection.execute("PRAGMA quick_check").fetchone() != ("ok",) or connection.execute("PRAGMA foreign_key_check").fetchall():
            raise ValueError("invalid_directory_database")
        tasks = connection.execute("SELECT site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification FROM downloads").fetchall()
        if len(tasks) != 1:
            raise ValueError("unexpected_directory_task_count")
        site, post, variant, destination, state, expected, committed, digest, pending = tasks[0]
        expected_path = selected / f"{site}-{post}-{variant}.jpg"
        if site != "yandere" or variant != "sample" or state != "completed" or pending or destination != str(expected_path) or not 0 < expected <= 8 * 1024 * 1024 or committed != expected:
            raise ValueError("unexpected_directory_task")
        files = list(selected.iterdir())
        if files != [expected_path] or expected_path.is_symlink() or expected_path.stat().st_size != expected:
            raise ValueError("unexpected_directory_file")
        if hashlib.sha256(expected_path.read_bytes()).hexdigest() != digest:
            raise ValueError("invalid_directory_digest")
        if list(root.glob("*/saved-previews/*.jpg")):
            raise ValueError("unexpected_default_save")
    return {"passed": True, "database_integrity": "ok", "task_count": 1, "variant": variant,
            "bytes": expected, "sha256": digest, "state": state, "needs_verification": bool(pending),
            "external_destination_matches": True, "default_directory_untouched": True,
            "temporary_files_remaining": 0}


def run(binary, output, recovery_faults=False, sample=False, directory_mode=False, jpeg=False):
    if jpeg and (sample or directory_mode): raise ValueError('JPEG／Sample／目录专项分别运行')
    if directory_mode and recovery_faults:
        raise ValueError("目录选择批次与损坏／缺失批次分别运行")
    desktop = require_unlocked_desktop()
    binary = binary.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=False)
    copied = output.resolve() / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output.resolve() / name
        directory.mkdir()
        environment[variable] = str(directory)
    variant="jpeg" if jpeg else "sample" if sample or directory_mode else "preview"
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "phases": [], "passed": False,"variant":variant}
    prefix="downloads" if variant=='preview' else f"downloads-{variant}"
    phases = [prefix+"-live", prefix+"-restore"] + ([prefix+"-damaged", prefix+"-missing"] if recovery_faults else [])
    if directory_mode:
        phases = ["downloads-directory-cancel", "downloads-directory-save", "downloads-directory-restore"]
        report["directory_input"] = "GTK FileChooserNative programmatic response; not physical user input"
    fault_file = None
    for phase in phases:
        if phase.endswith("-damaged"):
            files = list((output.resolve() / "data").glob(f"**/saved-previews/*-{variant}.jpg"))
            if len(files) != 1 or files[0].is_symlink() or files[0].parent.is_symlink():
                raise RuntimeError("隔离测量必须恰有一个受控预览，拒绝覆盖其他文件")
            fault_file = files[0]
            original = fault_file.read_bytes()
            with fault_file.with_suffix(".recovery-original").open("xb") as backup:
                backup.write(original)
            fault_file.write_bytes(bytes(len(original)))
        elif phase.endswith("-missing"):
            evidence = fault_file.with_suffix(".damaged-evidence")
            if evidence.exists(): raise RuntimeError("已有诊断文件，拒绝覆盖")
            fault_file.rename(evidence)  # 保存损坏证据，模拟原路径缺失，不删除图片。
        require_unlocked_desktop()
        environment["ANIMEWALLPAPER_SMOKE"] = phase
        timed_out = False
        with (output / (phase + ".log")).open("w+") as log:
            process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                process.wait(timeout=150)
            except subprocess.TimeoutExpired:
                timed_out = True
            finally:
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
        count = receipt.get("posts", -1) if receipt else -1
        valid_count = count == 0 if phase.endswith("-cancel") else 0 < count <= 24
        passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == phase + "-complete" and valid_count
        report["phases"].append({"phase": phase, "passed": passed, "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt})
        if not passed:
            break
    report["passed"] = len(report["phases"]) == len(phases) and all(phase["passed"] for phase in report["phases"])
    if directory_mode and report["passed"]:
        try:
            report["file_audit"] = audit_directory(output)
        except (OSError, ValueError, sqlite3.Error):
            report["file_audit"] = {"passed": False, "reason": "directory_fixture_audit_failed"}
            report["passed"] = False
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，保留日志与独立测试数据")
    parser.add_argument("--recovery-faults", action="store_true", help="仅在本次隔离预览上模拟损坏／缺失并保留证据")
    parser.add_argument("--sample", action="store_true", help="验证已核验的高清Sample保存／重启；仍只写本次隔离目录")
    parser.add_argument('--jpeg',action='store_true',help='验证专用JPEG版本保存／重启／可选隔离故障；不开放原文件回退')
    parser.add_argument("--directory", action="store_true", help="合成GTK选择／取消响应，验证Sample自选目录保存及重启重新授权；不等于实体输入")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output, args.recovery_faults,args.sample,args.directory,args.jpeg))
