"""运行已识别的专项测试库，只做回环HTTP故障与独立临时数据库验证。"""
import argparse
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import subprocess

MARKERS = [b'ANIMEWALLPAPER_DOWNLOAD_TRANSPORT_TEST_V1', b'ANIMEWALLPAPER_DOWNLOAD_QUEUE_TEST_V1']
CASES = {'Disconnect', 'Timeout', 'Cancel', 'QueuedCancel'}


def digest(path):
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def require_binary(binary):
    with binary.open('rb') as source:
        if not os.fstat(source.fileno()).st_size:
            raise ValueError('transport_test_binary_required')
        with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as body:
            if any(body.find(marker) < 0 for marker in MARKERS):
                raise ValueError('transport_test_binary_required')


def validate(proofs):
    if not isinstance(proofs, list) or any(not isinstance(proof, dict) or not isinstance(proof.get('case'), str) for proof in proofs) \
            or len(proofs) != 4 or {proof.get('case') for proof in proofs} != CASES:
        raise ValueError('transport_cases_incomplete')
    for proof in proofs:
        if any(proof.get(key) is not True for key in ('passed', 'networkReleased', 'noPrematureFile', 'sentinelPreserved')) \
                or type(proof.get('requests')) is not int or proof['requests'] != 2 \
                or type(proof.get('expectedBytes')) is not int or not 0 < proof['expectedBytes'] <= 8 * 1024 * 1024 \
                or type(proof.get('prefixBytes')) is not int or proof['prefixBytes'] != proof['expectedBytes'] // 2 \
                or type(proof.get('oldTaskId')) is not int or type(proof.get('newTaskId')) is not int \
                or not 0 < proof['oldTaskId'] < proof['newTaskId']:
            raise ValueError('transport_proof_invalid')
        if proof['case'] == 'QueuedCancel':
            if proof.get('maxActive') != 2 or any(proof.get(key) is not True for key in ('thirdRejected', 'queuedRequestNotSent', 'queuedSlotReleased')):
                raise ValueError('transport_queue_proof_invalid')
        elif proof.get('restartVerified') is not True or proof.get('sourceFailure') != ('cancelled' if proof['case'] == 'Cancel' else 'network'):
            raise ValueError('transport_recovery_proof_invalid')


def run(binary, output):
    binary = binary.resolve(strict=True)
    require_binary(binary)
    runtime = Path(__file__).resolve().parents[1] / '.tools/runtime'
    output = output.resolve()
    if output.parent != runtime.resolve() or not output.name.startswith('download-transport-'):
        raise ValueError('dedicated_transport_output_required')
    output.mkdir(mode=0o700, exist_ok=False)
    fixed = output / 'download-transport-tests'
    shutil.copy2(binary, fixed)
    require_binary(fixed)
    sources = {}
    for name in ('scripts/measure_download_transport.py', 'src-tauri/src/downloads/manager/transport_tests.rs',
                 'src-tauri/src/downloads/manager.rs', 'src-tauri/src/providers/sample.rs',
                 'src-tauri/src/resources.rs', 'src-tauri/src/storage.rs', 'src-tauri/src/storage/startup.rs',
                 'src-tauri/src/storage/snapshots.rs', 'src-tauri/src/core/recovery.rs', 'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock'):
        source = Path(name)
        target = output / 'sources' / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
        sources[name] = digest(target)
    log_path = output / 'test.log'
    with log_path.open('w') as log:
        result = subprocess.run([str(fixed), 'downloads::manager::transport_tests::', '--ignored', '--nocapture', '--test-threads=1'], stdout=log, stderr=subprocess.STDOUT, timeout=20, check=False)
    if log_path.stat().st_size > 128 * 1024:
        raise ValueError('transport_log_budget')
    log = log_path.read_text()
    proofs = [json.loads(line.removeprefix('DOWNLOAD_TRANSPORT_PROOF ')) for line in log.splitlines() if line.startswith('DOWNLOAD_TRANSPORT_PROOF ')]
    validate(proofs)
    sources_unchanged = all(digest(Path(name)) == expected for name, expected in sources.items())
    passed = result.returncode == 0 and 'test result: ok. 2 passed; 0 failed; 0 ignored;' in log and sources_unchanged
    report = {'schema_version': 1, 'passed': passed, 'binary_sha256': digest(fixed), 'source_sha256': sources,
              'exit_code': result.returncode, 'sources_unchanged': sources_unchanged, 'cases': proofs,
              'scope': 'actual loopback HTTP JPEG prefixes and production manager/storage/file paths under cfg(test); synthetic metadata/body, no external CDN, GUI, account, daily data, production URL bypass, power loss or sustained performance acceptance'}
    (output / 'report.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    return report


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    report = run(args.binary, args.output)
    print(json.dumps({'passed': report['passed'], 'cases': [proof['case'] for proof in report['cases']]}))
    raise SystemExit(0 if report['passed'] else 1)
