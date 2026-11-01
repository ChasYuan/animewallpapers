"""独立XDG验证数字分页及本窗口标题图标，不读取其他应用内容。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time
from check_desktop import require_unlocked_desktop
from measure_instance import stop


def icon_matches(pid, png):
    def query(*args):
        return subprocess.check_output(['xprop', *args], text=True, stderr=subprocess.DEVNULL, timeout=5)
    for window in re.findall(r'0x[0-9a-fA-F]+', query('-root', '_NET_CLIENT_LIST')):
        identity = query('-id', window, '_NET_WM_PID')
        if not re.search(r'=\s*' + str(pid) + r'\s*$', identity):
            continue
        raw = query('-id', window, '-f', '_NET_WM_ICON', '32c', '_NET_WM_ICON')
        values = [int(value) for value in re.findall(r'\d+', raw.split('=', 1)[1])]
        rgba = subprocess.check_output(['magick', str(png), '-depth', '8', 'rgba:-'])
        expected = [(rgba[i+3] << 24) | (rgba[i] << 16) | (rgba[i+1] << 8) | rgba[i+2] for i in range(0, len(rgba), 4)]
        offset = 0
        while offset + 2 <= len(values):
            width, height = values[offset:offset+2]
            end = offset + 2 + width * height
            if width == 128 and height == 128 and values[offset+2:end] == expected:
                return True
            if end <= offset or end > len(values):
                break
            offset = end
    return False


def run(binary, output):
    require_unlocked_desktop()
    binary = binary.resolve(strict=True)
    output = output.resolve()
    project = Path(__file__).resolve().parents[1]
    if output.parent != project / '.tools/runtime' or not output.name.startswith('numbered-pages-'):
        raise ValueError('dedicated_numbered_pages_output_required')
    output.mkdir(mode=0o700, exist_ok=False)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1', ANIMEWALLPAPER_SMOKE='numbered-pages')
    for key, folder in [('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')]:
        path = output / folder
        path.mkdir(mode=0o700)
        environment[key] = str(path)
    report = {'passed': False, 'binary_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(), 'scope': 'synthetic pages; native WebKit DOM and own-PID X11 icon; isolated XDG'}
    log_path = output / 'numbered-pages.log'
    with log_path.open('w') as log:
        process = subprocess.Popen([str(binary)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            deadline = time.monotonic() + 45
            checked = False
            while process.poll() is None and time.monotonic() < deadline:
                if not checked and 'M0_SMOKE_STAGE numbered-pages-icon-ready' in log_path.read_text():
                    report['native_titlebar_icon_matches_tile'] = icon_matches(process.pid, project / 'src-tauri/icons/128x128.png')
                    checked = True
                time.sleep(.05)
            report['timed_out'] = process.poll() is None
        finally:
            stop(process)
    rows = [json.loads(line.removeprefix('M0_SMOKE ')) for line in log_path.read_text().splitlines() if line.startswith('M0_SMOKE ')]
    report['receipt'] = rows[0] if len(rows) == 1 else None
    report['exit_code'] = process.returncode
    report['passed'] = bool(report.get('native_titlebar_icon_matches_tile') and not report['timed_out'] and process.returncode == 0 and report['receipt'] and report['receipt'].get('passed') and report['receipt'].get('stage') == 'numbered-pages-complete')
    (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    return report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/debug/anime-wallpaper'))
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = run(args.binary, args.output)
    print(json.dumps(result, ensure_ascii=False))
    raise SystemExit(0 if result['passed'] else 1)
