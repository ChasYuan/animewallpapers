"""独立数据目录验证本体单实例、重复进程不启动恢复，以及本次进程崩溃后重开。"""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop


def stop(process, sig=signal.SIGTERM):
    if process.returncode is not None:
        return
    try:
        os.killpg(process.pid, sig)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait()


def native_window_ready(pid):
    # 只取窗口ID与PID，匹配本次进程后才读其WM_STATE；不读取其他应用标题／内容。
    env = os.environ.copy()
    env["LC_ALL"] = "C"
    def query(*args):
        return subprocess.run(["xprop", *args], env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=2).stdout
    for window in re.findall(r"0x[0-9a-fA-F]+", query("-root", "_NET_CLIENT_LIST")):
        match = re.search(r"=\s*(\d+)\s*$", query("-id", window, "_NET_WM_PID"))
        if match and int(match.group(1)) == pid and "window state: Normal" in query("-id", window, "WM_STATE"):
            return True
    return False


def wait_ready(process, log, native=False):
    until = time.monotonic() + 30
    while time.monotonic() < until and process.poll() is None:
        log.seek(0)
        ready = native_window_ready(process.pid) if native else "M0_SMOKE_STAGE instance-ready" in log.read()
        if ready:
            return
        time.sleep(.1)
    raise RuntimeError("单实例主进程未进入可见就绪状态")


def run(binary, output, native=False):
    desktop = require_unlocked_desktop()
    binary = binary.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=False)
    output = output.resolve()
    copied = output / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1", ANIMEWALLPAPER_SMOKE="instance-hold")
    if native:
        if not shutil.which("xprop"): raise RuntimeError("普通构建窗口检查需要已有xprop，未安装工具")
        environment.pop("ANIMEWALLPAPER_SMOKE", None)
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output / name
        directory.mkdir()
        environment[variable] = str(directory)
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "readiness": "own-pid-wm-state-normal" if native else "visible-dom-decoded-smoke", "passed": False}
    processes = []
    try:
        with (output / "first.log").open("w+") as first_log:
            first = subprocess.Popen([str(copied)], env=environment, stdout=first_log, stderr=subprocess.STDOUT, start_new_session=True)
            processes.append(first)
            wait_ready(first, first_log, native)
            until = time.monotonic() + 5
            databases = list((output / "data").glob("**/wallpaper.sqlite3"))
            while native and not databases and time.monotonic() < until:
                time.sleep(.1)
                databases = list((output / "data").glob("**/wallpaper.sqlite3"))
            if len(databases) != 1: raise RuntimeError("隔离数据库数量异常")
            database = databases[0]
            if native:
                # 原生窗口就绪不能证明数据迁移完毕，另等初始化的表可读取。
                until = time.monotonic() + 5
                while True:
                    try:
                        with sqlite3.connect(database) as connection: connection.execute("SELECT count(*) FROM downloads").fetchone()
                        break
                    except sqlite3.Error:
                        if time.monotonic() > until: raise
                        time.sleep(.1)
            directory = database.parent / "saved-previews"
            directory.mkdir(exist_ok=True)
            partial = directory / ".download-task-900.part"
            partial.write_bytes(b"synthetic-partial-preserve")
            with sqlite3.connect(database) as connection:
                connection.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,needs_verification) VALUES (900,'yandere',1,?,'transferring',1)", (str(directory / "yandere-1-preview.jpg"),))
                before = connection.execute("SELECT state,revision,needs_verification FROM downloads WHERE task_id=900").fetchone()
            lock = database.parent / ".instance.lock"
            lock_before = lock.read_bytes()
            with (output / "duplicate.log").open("w+") as duplicate_log:
                duplicate = subprocess.Popen([str(copied)], env=environment, stdout=duplicate_log, stderr=subprocess.STDOUT, start_new_session=True)
                processes.append(duplicate)
                duplicate.wait(timeout=15)
                duplicate_log.seek(0)
                message = duplicate_log.read()
            with sqlite3.connect(database) as connection:
                after = connection.execute("SELECT state,revision,needs_verification FROM downloads WHERE task_id=900").fetchone()
            report.update(duplicate_exit=duplicate.returncode, duplicate_refused="应用数据目录已在使用，请返回已有窗口。" in message,
                          duplicate_page_started=None if native else "M0_SMOKE_PAGE_READY" in message, first_survived=first.poll() is None,
                          pending_unchanged=before == after, partial_preserved=partial.read_bytes() == b"synthetic-partial-preserve",
                          lock_preserved=lock.exists() and lock.read_bytes() == lock_before)
            # 只强制终止采样器本次创建的进程组，证明无须删除锁文件重开。
            stop(first, signal.SIGKILL)
            with (output / "restart.log").open("w+") as restart_log:
                restarted = subprocess.Popen([str(copied)], env=environment, stdout=restart_log, stderr=subprocess.STDOUT, start_new_session=True)
                processes.append(restarted)
                wait_ready(restarted, restart_log, native)
                until = time.monotonic() + 5
                while True:
                    with sqlite3.connect(database) as connection:
                        recovered = connection.execute("SELECT state,revision FROM downloads WHERE task_id=900").fetchone()
                    if not native or recovered == ("paused", before[1] + 1) or time.monotonic() > until: break
                    time.sleep(.1)
                report.update(restart_ready=True, interrupted_paused=recovered == ("paused", before[1] + 1),
                              restart_partial_preserved=partial.read_bytes() == b"synthetic-partial-preserve")
                stop(restarted)
        report["passed"] = report["duplicate_exit"] == 1 and report["duplicate_refused"] and (native or report["duplicate_page_started"] is False) and all(report[key] for key in ["first_survived", "pending_unchanged", "partial_preserved", "lock_preserved", "restart_ready", "interrupted_paused", "restart_partial_preserved"])
    finally:
        for process in processes: stop(process)
        (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--native", action="store_true", help="普通Release，仅匹配本次PID的XWayland WM_STATE，不要求smoke IPC")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output, args.native))
