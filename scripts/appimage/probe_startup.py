#!/usr/bin/env python3
"""启动普通 AppImage，使用全新 XDG 目录检查窗口、子进程和数据库；不触碰日常数据。"""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import signal
import shutil
import sqlite3
import subprocess
import time


def descendants(root_pid):
    parents, names = {}, {}
    for proc in Path('/proc').iterdir():
        if not proc.name.isdigit():
            continue
        try:
            fields = (proc / 'stat').read_text().rsplit(')', 1)[1].split()
            parents[int(proc.name)] = int(fields[1])
            names[int(proc.name)] = (proc / 'comm').read_text().strip()
        except (OSError, ValueError, IndexError):
            continue
    found = {root_pid}
    while True:
        added = {pid for pid, parent in parents.items() if parent in found} - found
        if not added:
            return {pid: names[pid] for pid in found if pid in names}
        found.update(added)


def probe(image, output, mode, backend):
    output.mkdir(parents=True, exist_ok=False)
    env = os.environ.copy()
    env.pop('APPIMAGE_EXTRACT_AND_RUN', None)
    env.pop('ANIMEWALLPAPER_SMOKE', None)
    env.pop('WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS', None)
    env['GDK_BACKEND'] = backend
    for name, folder in [('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')]:
        path = output / folder
        path.mkdir()
        env[name] = str(path)
    arguments = [str(image)]
    if mode == 'extract':
        arguments.append('--appimage-extract-and-run')
    image_hash = hashlib.sha256(image.read_bytes()).hexdigest()
    result = {'mode': mode, 'backend': backend, 'image': str(image), 'image_sha256': image_hash,
              'isolated_xdg': str(output)}
    processes = {}
    with (output / 'startup.log').open('w') as log:
        child = subprocess.Popen(arguments, env=env, stdout=log, stderr=log, start_new_session=True)
        try:
            for _ in range(20):
                if child.poll() is not None:
                    break
                time.sleep(1)
            processes = descendants(child.pid)
            result['alive_after_20s'] = child.poll() is None
            result['processes'] = list(processes.values())
            libraries, unreadable = set(), []
            for pid in processes:
                try:
                    for line in Path(f'/proc/{pid}/maps').read_text().splitlines():
                        if '/' in line and '.so' in line:
                            libraries.add(line[line.index('/'):])
                except OSError:
                    unreadable.append(processes[pid])
            result['loaded_libraries'] = sorted(libraries)
            result['unreadable_process_maps'] = unreadable
            result['tracker_loaded'] = any('tinysparql' in p.lower() or 'tracker-sparql' in p.lower() for p in libraries)
            if backend == 'x11' and shutil.which('xwininfo'):
                tree = subprocess.run(['xwininfo', '-root', '-tree'], env=env, capture_output=True, text=True, timeout=5)
                match = re.search(r'(0x[0-9a-f]+) "animewallpapers"', tree.stdout)
                result['window_created'] = tree.returncode == 0 and match is not None
                details = subprocess.run(['xwininfo', '-id', match[1]], env=env, capture_output=True,
                                         text=True, timeout=5) if match else None
                result['window_visible'] = details is not None and 'Map State: IsViewable' in details.stdout
                (output / 'windows.txt').write_text(tree.stdout + tree.stderr + (details.stdout if details else ''))
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait(timeout=5)
            time.sleep(1)
    checks = {}
    for path in output.rglob('*.sqlite3'):
        with sqlite3.connect(f'{path.as_uri()}?mode=ro', uri=True, timeout=5) as database:
            checks[str(path.relative_to(output))] = database.execute('PRAGMA quick_check').fetchone()[0]
    result['database_checks'] = checks
    result['image_unchanged'] = hashlib.sha256(image.read_bytes()).hexdigest() == image_hash
    result['passed'] = (result['image_unchanged'] and result['alive_after_20s'] and not result['tracker_loaded']
                        and any(name.startswith('WebKitWeb') for name in processes.values())
                        and result.get('window_visible', True)
                        and bool(checks) and all(value == 'ok' for value in checks.values()))
    (output / 'report.json').write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({key: value for key, value in result.items() if key != 'loaded_libraries'}))
    return result['passed']


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--image', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--mode', choices=['fuse', 'extract'], required=True)
    parser.add_argument('--backend', choices=['x11', 'wayland'], required=True)
    args = parser.parse_args()
    raise SystemExit(0 if probe(args.image.resolve(), args.output.resolve(), args.mode, args.backend) else 1)
