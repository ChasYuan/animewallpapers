#!/usr/bin/env python3
"""原生Electron隔离世界→Rust既有解析器；不使用调试模式。"""
import argparse
import fcntl
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import json
import re
import threading
import time

ROOT = Path(__file__).resolve().parent.parent


def browser_environment(directory: Path) -> dict[str, str]:
    env = os.environ.copy()
    # 不继承应用的 WebKit 渲染参数；不改变桌面显示、代理或沙箱配置。
    for name in ("GDK_BACKEND", "WEBKIT_DISABLE_DMABUF_RENDERER",
                 "CHROME_USER_DATA_DIR", "CHROME_CONFIG_HOME"):
        env.pop(name, None)
    for name, sub in (("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"),
                      ("XDG_DATA_HOME", "data"), ("XDG_STATE_HOME", "state")):
        target = directory / sub
        target.mkdir(mode=0o700)
        env[name] = str(target)
    return env


def stop_group(process: subprocess.Popen) -> None:
    # start_new_session 创建的自有进程组；不扫描或结束用户其他浏览器。
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        pass
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    process.wait(timeout=5)


def process_sample(root_pid):
    rows = {}
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit():
            continue
        try:
            fields = (entry / 'stat').read_text().rsplit(')', 1)[1].split()
            rows[int(entry.name)] = (int(fields[1]), int(fields[19]), int(fields[11]) + int(fields[12]))
        except (OSError, ValueError, IndexError):
            continue
    owned = {root_pid}
    while True:
        children = {pid for pid, row in rows.items() if row[0] in owned}
        if children <= owned:
            break
        owned |= children
    result = {'at': time.monotonic(), 'processes': []}
    for pid in owned:
        if pid not in rows:
            continue
        try:
            text = Path(f'/proc/{pid}/smaps_rollup').read_text()
            pss = re.search(r'^Pss:\s+(\d+)', text, re.M)
            result['processes'].append({'pid': pid, 'start': rows[pid][1],
                                        'cpu_ticks': rows[pid][2], 'pss_kib': int(pss[1])})
        except (OSError, TypeError):
            continue
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--local', action='store_true')
    mode.add_argument('--search', action='store_true', help='定向读取高级搜索契约，不写源站')
    mode.add_argument('--calendar', action='store_true', help='定向读取日期／时段评分排行，不写源站')
    parser.add_argument('--debug-probe', action='store_true', help='使用当前debug探测器，不冒用冻结Release')
    parser.add_argument('--electron', type=Path, default=Path('/usr/lib/electron43/electron'),
                        help='指定绝对路径的待验运行时或随包launch')
    parser.add_argument('--hold-seconds', type=int, default=0, help='读取后驻留0–60秒，仅用于观测')
    parser.add_argument('--measure', action='store_true', help='只读采样读取完成后的驻留阶段')
    parser.add_argument('--label', default='last', help='本次报告标签')
    args = parser.parse_args()
    if not args.electron.is_absolute() or not args.electron.is_file():
        parser.error('运行时必须是存在的绝对路径文件')
    if not 0 <= args.hold_seconds <= 60 or not re.fullmatch(r'[a-z0-9-]{1,64}', args.label):
        parser.error('驻留时间或标签无效')
    if args.measure and not args.hold_seconds:
        parser.error('--measure需要--hold-seconds')
    os.umask(0o077)
    state = ROOT / '.tools/runtime/konachan-native-host'
    state.mkdir(parents=True, exist_ok=True)
    with (state / 'run.lock').open('a') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit('已有原生宿主实验在运行')
        with tempfile.TemporaryDirectory(prefix='session-', dir=state) as name:
            directory = Path(name)
            (directory / 'cancel-id').write_bytes(bytes(8))
            env = browser_environment(directory)
            env.pop('ELECTRON_RUN_AS_NODE', None)
            env.pop('NODE_OPTIONS', None)
            probe = ROOT / f'.tools/target/{"debug" if args.debug_probe else "release"}/examples/konachan_native_host_probe'
            process = subprocess.Popen([str(probe), str(args.electron), str(directory),
                                        'local' if args.local else ('search' if args.search else ('calendar' if args.calendar else 'site')), str(args.hold_seconds)],
                                       env=env, start_new_session=True,
                                       stdout=subprocess.PIPE if args.measure else None)
            done = threading.Event()
            sampling = threading.Event()
            samples = []
            def observe():
                while not done.wait(0.5):
                    if sampling.is_set():
                        samples.append(process_sample(process.pid))
            thread = None
            if args.measure:
                def read_output():
                    for line in process.stdout:
                        # 探测器仅输出固定状态和计数；不保留页面、查询或凭据。
                        if line.startswith(b'NATIVE_HOST_') and len(line) < 512:
                            print(line.decode().rstrip(), flush=True)
                        if line.startswith(b'NATIVE_HOST_IDLE_START '):
                            sampling.set()
                threading.Thread(target=read_output, daemon=True).start()
                thread = threading.Thread(target=observe, daemon=True)
                thread.start()
            def cancel(_signum, _frame):
                raise KeyboardInterrupt
            signal.signal(signal.SIGTERM, cancel)
            try:
                result = process.wait(timeout=330 + args.hold_seconds)
            except (KeyboardInterrupt, subprocess.TimeoutExpired):
                result = 1
            finally:
                done.set()
                if thread:
                    thread.join(timeout=3)
                stop_group(process)
            if args.measure:
                (state / f'{args.label}.json').write_text(json.dumps({
                    'label': args.label, 'mode': 'local' if args.local else 'site',
                    'exit_code': result, 'hold_seconds': args.hold_seconds,
                    'samples': samples, 'scope': '原生宿主与Rust探测器读取后短时驻留，仅CPU/PSS，不等同完整应用性能',
                }, ensure_ascii=False, indent=2) + '\n')
        print('原生宿主实验已退出，临时配置已清理。', flush=True)
        return result


if __name__ == '__main__':
    raise SystemExit(main())
