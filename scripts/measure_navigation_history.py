"""使用独立 XDG 和合成源站，验证真实 WebView 的回退、标签、投稿者及窄窗布局。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
from measure_recovery_selection import launch


def run(binary, output):
    project = Path(__file__).resolve().parents[1]
    output = output.resolve()
    if output.parent != project / '.tools/runtime' or not output.name.startswith('navigation-history-'):
        raise ValueError('dedicated_navigation_output_required')
    binary = binary.resolve(strict=True)
    body = binary.read_bytes()
    if b'M0_SMOKE_START' not in body or b'navigation-history-complete' not in body:
        raise ValueError('matching_smoke_binary_required')
    output.mkdir(mode=0o700, exist_ok=False)
    environment = dict(os.environ, GDK_BACKEND='x11', WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key, folder in [('XDG_DATA_HOME', 'data'), ('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache')]:
        path = output / folder
        path.mkdir(mode=0o700)
        environment[key] = str(path)
    result = launch(binary, output, environment, 'navigation-history')
    result['binary_sha256'] = hashlib.sha256(body).hexdigest()
    result['scope'] = 'synthetic source metadata, native WebKit DOM/IPC, isolated data; no real account'
    (output / 'report.json').write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n')
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('.tools/target/debug/anime-wallpaper'))
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    report = run(args.binary, args.output)
    print(json.dumps(report, ensure_ascii=False))
    raise SystemExit(0 if report['passed'] else 1)
