#!/usr/bin/env python3
"""从逐文件核对的同基线 AppDir 更新应用，避免 CLI 依赖宿主文件监视额度。"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rebuild(baseline, audit_path, binary, project, output):
    audit = json.loads(audit_path.read_text())
    if audit['failures'] or output.exists() or not binary.is_file():
        raise ValueError('verified_baseline_and_new_output_required')
    for row in audit['elf'] + audit['assets']:
        relative = Path(row['file'])
        if relative.is_absolute() or '..' in relative.parts:
            raise ValueError('unsafe_baseline_path')
        source = baseline / relative
        if not source.is_file() or digest(source) != row['sha256']:
            raise ValueError('baseline_content_changed: ' + row['file'])
    for row in audit['links']:
        source = baseline / row['file']
        if not source.is_symlink() or str(source.readlink()) != row['target'] or not source.resolve().is_relative_to(baseline.resolve()):
            raise ValueError('baseline_link_changed')
    shutil.copytree(baseline, output, symlinks=True)
    shutil.copy2(binary, output / 'usr/bin/anime-wallpaper')
    shutil.copy2('/usr/bin/secret-tool', output / 'usr/bin/secret-tool')
    for dimension, name in [('32x32', '32x32.png'), ('128x128', '128x128.png'), ('256x256@2', '128x128@2x.png')]:
        shutil.copy2(project / 'src-tauri/icons' / name, output / 'usr/share/icons/hicolor' / dimension / 'apps/anime-wallpaper.png')
    shutil.copy2(project / 'src-tauri/icons/128x128@2x.png', output / 'animewallpapers.png')
    resources = output / 'usr/lib/animewallpapers/_up_/docs'
    for name in ['THIRD_PARTY_LICENSE_TEXTS.txt', 'THIRD_PARTY_NOTICES.md']:
        shutil.copy2(project / 'docs' / name, resources / name)
    notices = output / 'usr/share/doc/animewallpapers'
    version = json.loads((project / 'src-tauri/tauri.conf.json').read_text())['version']
    shutil.copy2(project / 'docs/releases' / f'appimage-{version}.md', notices / 'README.md')
    shutil.copy2(project / 'docs/THIRD_PARTY_LICENSE_TEXTS.txt', notices / 'licenses/THIRD_PARTY_LICENSE_TEXTS.txt')
    shutil.copy2(project / 'docs/THIRD_PARTY_NOTICES.md', notices / 'licenses/THIRD_PARTY_NOTICES.md')
    print(json.dumps({'baseline_files_verified': len(audit['elf']) + len(audit['assets']), 'output': str(output)}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ['baseline', 'audit', 'binary', 'project', 'output']:
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    rebuild(args.baseline.resolve(), args.audit, args.binary, args.project.resolve(), args.output)
