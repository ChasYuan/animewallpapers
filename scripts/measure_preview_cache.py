"""独立 Release 进程验证真实 JPEG 冷读、内存命中和重启后磁盘命中。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess

from check_desktop import desktop_state


def valid_receipt(receipt, phase):
    if not isinstance(receipt, dict) or receipt.get("passed") is not True:
        return False
    samples = receipt.get("cache", {}).get("samples", [])
    if receipt.get("posts") != 4 or receipt.get("decoded") != 4 or len(samples) != 4:
        return False
    for sample, expected in zip(samples, [phase, phase, "memory", "memory"]):
        if sample.get("phase") != expected or sample.get("width", 0) <= 0 or sample.get("height", 0) <= 0:
            return False
        if any(sample.get(key) != int(expected == value) for key, value in (
            ("networkAttempts", "cold"), ("diskHits", "disk"), ("memoryHits", "memory"),
        )):
            return False
        if expected == "cold" and sample.get("networkBytes", 0) <= 0:
            return False
        if expected != "cold" and sample.get("networkBytes") != 0:
            return False
    return True


def cache_snapshot(directory):
    cache = directory / "cache/io.github.ChasYuan.animewallpaper/previews-v1"
    with sqlite3.connect((cache / "index.sqlite3").resolve().as_uri() + "?mode=ro", uri=True) as connection:
        rows = connection.execute("SELECT checksum, bytes FROM previews ORDER BY checksum").fetchall()
    files = list(cache.glob("*.jpg"))
    if len(files) != len(rows):
        raise RuntimeError("缓存文件与索引数量不一致")
    bodies = sorted((hashlib.sha256(path.read_bytes()).hexdigest(), path.stat().st_size) for path in files)
    if bodies != rows:
        raise RuntimeError("缓存正文与索引摘要或字节数不一致")
    # 不把 URL 和由 URL 派生的文件名写进报告。
    return {"entries": len(rows), "bytes": sum(size for _, size in rows), "bodies": bodies}


def run_phase(binary, output, phase):
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1",
                       ANIMEWALLPAPER_SMOKE="preview-cache-" + phase)
    for variable, name in (("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config")):
        directory = output / name
        directory.mkdir(exist_ok=True)
        environment[variable] = str(directory.resolve())
    timed_out = False
    with (output / (phase + ".log")).open("w+") as log:
        process = subprocess.Popen([str(binary)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            process.wait(timeout=150)
        except subprocess.TimeoutExpired:
            timed_out = True
        finally:
            # 只收尾本脚本创建的进程组；异常和中断时也不留下测试窗口。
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
    return {"passed": process.returncode == 0 and not timed_out and valid_receipt(receipt, "cold" if phase in ("cold", "fallback") else "disk"),
            "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt}


def run(binary, output):
    binary = binary.resolve(strict=True)
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    copied = output / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    report = {"binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(),
              "desktop": desktop_state(), "scope": "jpeg-cache-only", "passed": False}
    report["cold"] = run_phase(copied, output, "cold")
    if report["cold"]["passed"]:
        report["cold_cache"] = cache_snapshot(output)
        report["warm"] = run_phase(copied, output, "warm")
        report["warm_cache"] = cache_snapshot(output)
        report["passed"] = report["warm"]["passed"] and report["cold_cache"] == report["warm_cache"]
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="本次专属全新目录；不覆盖旧记录")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output))
