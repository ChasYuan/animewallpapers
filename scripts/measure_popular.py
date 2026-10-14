"""用独立数据目录运行热门真实WebView冒烟及重启恢复，不操作日常数据。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
from check_desktop import require_unlocked_desktop


def run(binary, output):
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
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "phases": [], "passed": False}
    for phase in ["popular-live", "popular-restore"]:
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
        passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == phase + "-complete" and 0 < receipt.get("posts", 0) <= 40 and receipt.get("decoded", 0) > 0
        report["phases"].append({"phase": phase, "passed": passed, "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt})
        if not passed:
            break
    report["passed"] = len(report["phases"]) == 2 and all(phase["passed"] for phase in report["phases"])
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，保留日志与独立测试数据")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output))
