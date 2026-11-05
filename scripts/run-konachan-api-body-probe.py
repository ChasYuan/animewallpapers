#!/usr/bin/env python3
"""启动独立K原生正文诊断；文件限制由正文阶段临时设置，不影响字体初始化。"""
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
def main():
    if sys.platform != 'linux' or len(sys.argv) != 1:
        raise SystemExit('仅支持当前Linux，无额外参数。')
    env = os.environ.copy()
    env.pop('ELECTRON_RUN_AS_NODE', None)
    result = subprocess.run(['/usr/lib/electron43/electron',
        str(ROOT / 'scripts/konachan-session-api-probe.cjs'), '--api-page', '--native-body'],
        cwd=ROOT, env=env, check=False)
    return result.returncode if result.returncode >= 0 else 1

if __name__ == '__main__':
    sys.exit(main())
