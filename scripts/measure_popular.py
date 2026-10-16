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
import mmap
import math

MATRIX_PROTOCOL = b'ANIMEWALLPAPER_POPULAR_MATRIX_V1'


def require_binary(binary, matrix=False):
    with binary.open('rb') as source:
        if not os.fstat(source.fileno()).st_size: raise ValueError('popular_smoke_binary_required')
        with mmap.mmap(source.fileno(),0,access=mmap.ACCESS_READ) as body:
            if body.find(b'M0_SMOKE_START') < 0 or body.find(b'popular-restore') < 0:
                raise ValueError('popular_smoke_binary_required')
            if matrix and body.find(MATRIX_PROTOCOL) < 0: raise ValueError('popular_matrix_binary_required')


def valid_matrix(cases):
    if not isinstance(cases,list) or len(cases)!=16:return False
    pairs=set()
    for item in cases:
        if not isinstance(item,dict) or set(item)!={'period','rating','posts','visited','width','dpr','horizontalOverflow'}:
            return False
        if item['period'] not in ('recent','day','week','month') or item['rating'] not in ('all','safe','questionable','explicit'):
            return False
        if any(type(item[key]) is not int for key in ('posts','visited','width')) or not 0<=item['posts']==item['visited']<=40 \
                or not 240<=item['width']<=410 or item['horizontalOverflow'] is not False \
                or type(item['dpr']) not in (int,float) or not math.isfinite(item['dpr']) or not .5<=item['dpr']<=4:return False
        pairs.add((item['period'],item['rating']))
    return len(pairs)==16


def run(binary, output, matrix=True):
    if type(matrix) is not bool:raise ValueError('invalid_matrix_scope')
    binary = binary.resolve(strict=True)
    require_binary(binary,matrix)
    desktop = require_unlocked_desktop()
    output.mkdir(parents=True, exist_ok=False)
    copied = output.resolve() / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    require_binary(copied,matrix)
    sources={}
    for name in ('scripts/measure_popular.py','scripts/webview-popular-smoke.js','src-tauri/src/popular_validation.rs','src-tauri/src/lib.rs','src-tauri/src/providers/popular.rs','src/App.svelte','src/lib/text.ts'):
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(name,target)
        sources[name]=hashlib.sha256(target.read_bytes()).hexdigest()
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output.resolve() / name
        directory.mkdir()
        environment[variable] = str(directory)
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "matrix":matrix,"source_sha256":sources,"phases": [], "passed": False}
    for phase in ["popular-matrix" if matrix else "popular-live", "popular-matrix-restore" if matrix else "popular-restore"]:
        require_unlocked_desktop()
        environment["ANIMEWALLPAPER_SMOKE"] = phase
        timed_out = False
        with (output / (phase + ".log")).open("w+") as log:
            process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                process.wait(timeout=240 if matrix else 150)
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
        if phase=='popular-matrix':passed=passed and valid_matrix(receipt.get('popularCases') if receipt else None)
        report["phases"].append({"phase": phase, "passed": passed, "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt})
        if not passed:
            break
    report["passed"] = len(report["phases"]) == 2 and all(phase["passed"] for phase in report["phases"])
    report['sources_unchanged']=all(hashlib.sha256(Path(name).read_bytes()).hexdigest()==sha for name,sha in sources.items())
    report['passed']=report['passed'] and report['sources_unchanged']
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，保留日志与独立测试数据")
    parser.add_argument('--matrix',action='store_true',default=True,help='四周期／四分级与窄窗全批元数据，最终Safe查看及重启恢复（当前默认，保留显式参数兼容）')
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output,args.matrix))
