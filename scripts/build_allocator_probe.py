"""用已有系统C编译器构建仅项目内使用的分配器诊断库，不安装任何文件。"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess


def build(output):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=False, mode=0o700)
    source = output / 'observer.c'
    shutil.copyfile(Path(__file__).parent / 'native/allocator_observer.c', source)
    compiler = shutil.which('cc')
    if not compiler:
        raise RuntimeError('existing_c_compiler_required')
    library = output / 'observer.so'
    flags = ['-std=c11', '-Wall', '-Wextra', '-Werror', '-O2', '-fPIC', '-shared', '-pthread']
    result = subprocess.run([compiler, *flags, str(source), '-o', str(library)], capture_output=True, text=True, timeout=60)
    (output / 'build.log').write_text(result.stdout + result.stderr)
    result.check_returncode()
    manifest = {'schema_version': 1, 'source_sha256': hashlib.sha256(source.read_bytes()).hexdigest(), 'library_sha256': hashlib.sha256(library.read_bytes()).hexdigest(), 'compiler': compiler, 'flags': flags, 'compiler_version': subprocess.run([compiler, '--version'], capture_output=True, text=True, check=True).stdout.splitlines()[0]}
    (output / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps(manifest, ensure_ascii=False))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    build(parser.parse_args().output)
