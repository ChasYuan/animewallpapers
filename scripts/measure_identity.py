"""独立数据目录的可见账号／布局／进度冒烟；身份、单图与进度为模拟。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
from check_desktop import require_unlocked_desktop


def run(binary, output, scenario="identity"):
    mode, final_stage = {
        "identity": ("identity-check", "identity-complete"),
        "account-verification": ("account-verification", "account-verification-complete"),
        "account-sync-history": ("account-sync-history", "account-sync-history-complete"),
        "layout": ("layout", "layout-complete"),
        "preview-errors": ("preview-errors", "preview-errors-complete"),
        "download-progress": ("download-progress", "download-progress-complete"),
    }[scenario]
    desktop = require_unlocked_desktop()
    binary = binary.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=False)
    output = output.resolve()
    copied = output / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1", ANIMEWALLPAPER_SMOKE=mode)
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output / name
        directory.mkdir()
        environment[variable] = str(directory)
    timed_out = False
    with (output / f"{scenario}.log").open("w+") as log:
        process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            process.wait(timeout=55)
        except subprocess.TimeoutExpired:
            timed_out = True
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
    passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == final_stage
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "passed": passed, "timed_out": timed_out, "exit_code": process.returncode, "receipt": receipt}
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，不能指向用户数据目录")
    parser.add_argument("--scenario", choices=("identity", "account-verification", "account-sync-history", "layout", "preview-errors", "download-progress"), default="identity")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output, args.scenario))
