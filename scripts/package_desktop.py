#!/usr/bin/env python3
"""创建当前Linux环境的独立Electron候选目录；拒绝覆盖，复用锁定运行时。"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from build_desktop import ROOT, IDENTIFIER, digest
from appimage.electron_runtime import stage, verified_files, RELATIVE
from package_materials import document_materials, source_materials


def package(output, archive):
    output = output.absolute()
    if output.exists() or output.is_symlink():
        raise ValueError('new_desktop_output_required')
    # 先只读核对整套工作区产物；来源变化不通过重新写摘要来掩盖。
    subprocess.run(['node', '-e', "require('./desktop/layout.cjs').loadLayout(process.cwd())"], cwd=ROOT, check=True)
    build = json.loads((ROOT / '.tools/desktop-build-release.json').read_text())
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.desktop-package-', dir=output.parent) as temporary:
        target = Path(temporary) / 'candidate'
        app = target / 'app'
        app.mkdir(parents=True)
        shutil.copytree(ROOT / 'desktop', app / 'desktop', ignore=shutil.ignore_patterns('__pycache__'))
        # 普通宿主仅需会话／窗口安全策略，不再分发旧DOM提取脚本。
        for name in ['browser_role.cjs']:
            dst = app / 'backend/src/site_access' / name
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / 'backend/src/site_access' / name, dst)
        shutil.copytree(ROOT / '.tools/electron-ui', app / 'ui')
        (app / 'worker').mkdir()
        shutil.copy2(ROOT / '.tools/target/release/desktop-worker', app / 'worker/desktop-worker')
        files = {str(p.relative_to(app)): digest(p) for p in sorted(app.rglob('*')) if p.is_file()}
        (app / 'desktop-distribution.json').write_text(json.dumps(dict(v=1, profile='release',
            identifier=IDENTIFIER, version=build['version'], files=files), ensure_ascii=False, indent=2) + '\n')
        stage(archive, target / 'runtime', encrypt_cookies=True)
        verified_files(archive, target / 'runtime', encrypt_cookies=True)
        launcher = target / 'animewallpapers'
        launcher.write_text('#!/usr/bin/env bash\nset -euo pipefail\n'
            'bundle_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"\n'
            'unset ELECTRON_RUN_AS_NODE ANIMEWALLPAPER_DESKTOP_PROFILE ANIMEWALLPAPER_K_API_WRITE_TRIAL\n'
            'export ANIMEWALLPAPER_K_API_WRITE="${ANIMEWALLPAPER_K_API_WRITE:-1}"\n'
            f'exec "$bundle_root/runtime/{RELATIVE}/launch" "$bundle_root/app/desktop/main.cjs" "$@"\n')
        launcher.chmod(0o755)
        names = ['APPLICATION_LICENSE.md', 'THIRD_PARTY_NOTICES.md', 'DEPENDENCY_LICENSES.md',
            'dependency-licenses.json', 'DEPENDENCY_LICENSE_TEXTS.md', 'dependency-license-texts.json',
            'THIRD_PARTY_LICENSE_TEXTS.txt', 'dependency-license-supplements.json']
        paths = ['docs/' + name for name in names]
        paths += [str(p.relative_to(ROOT)) for p in sorted((ROOT / 'docs/licenses').rglob('*')) if p.is_file()]
        paths += ['backend/icons/README.md', 'backend/icons/LICENSE.moebooru']
        documents = document_materials(ROOT, paths)
        inventory = json.loads(documents['docs/dependency-licenses.json'])
        for key, path in [('cargo_lock_sha256', 'backend/Cargo.lock'), ('package_lock_sha256', 'package-lock.json')]:
            if inventory['inputs'][key] != build['files'][path]:
                raise ValueError('desktop_license_build_mismatch')
        for name, body in {**documents, **source_materials(ROOT, documents)}.items():
            dst = target / 'materials' / name
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(body)
        # 当前机器动态依赖清单，不宣称Ubuntu基线或所有Linux可运行；不复制宿主共享库。
        native = ''
        for role, binary in [('Rust worker', app / 'worker/desktop-worker'),
                             ('Electron', target / 'runtime' / RELATIVE / 'electron')]:
            native += role + '\n' + subprocess.check_output(['ldd', str(binary)], text=True) + '\n'
        if 'not found' in native:
            raise ValueError('desktop_native_dependency_missing')
        (target / 'native-requirements.txt').write_text(native.replace(str(target), '${BUNDLE_ROOT}'))
        (target / 'README.txt').write_text('animewallpapers Electron 本机候选 ' + build['version'] + '\n'
            '启动：./animewallpapers；完整性：sha256sum -c SHA256SUMS\n'
            'worker身份：' + build['files']['.tools/target/release/desktop-worker'] + '\n'
            '适用：当前Linux x86_64环境；无需全局Electron或Node。仍依赖native-requirements.txt列出的系统库。\n'
            '数据：${XDG_DATA_HOME:-~/.local/share}/' + IDENTIFIER + '/\n'
            '独立试用身份；不自动导入正式数据。回退：退出后使用旧正式包，保留此目录的数据。\n'
            'yande.re使用API账号密码登录与收藏／评分；可选使用当前系统Secret Service钱包记住登录。\n'
            '钱包助手使用/usr/bin/secret-tool（不随本候选捆绑）；缺失、锁定或不可用时仅保留内存登录并提示。\n'
            '双站钱包条目按站点与候选数据目录隔离，不读取、转换或清理旧钱包凭据；Konachan使用同Session API重新认证，加密门控通过时保留受控加密持久Session，弱后端自动退回内存。\n'
            '详情同步按钮先读取源站评分；未决提交仅在核验原评分仍有效后补交一次。账号面板仍提供只读核验。\n'
            '双站普通业务仅走API；Konachan使用受限同Session API。旧业务HTML／DOM解析、旧Tauri外壳与专属依赖已退出当前构建。\n'
            '本随包入口K写回默认开放；仅只读：ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers。详情点击星级确认目标后写回，不自动上传或重试；结果未知时先只读核验。\n'
            '当前Linux本机普通Release；实机与源站验收边界见仓库STATUS／TRIAL对应身份记录。故障恢复专项按用户决定后移至正式使用反馈。\n')
        manifest = {str(p.relative_to(target)): digest(p) for p in sorted(target.rglob('*')) if p.is_file()}
        (target / 'SHA256SUMS').write_text(''.join(f'{sha}  {name}\n' for name, sha in manifest.items()))
        # 校验拷贝后的应用，避免只证明源构建正确。
        subprocess.run(['node', '-e', "require(process.argv[1]).loadLayout(process.argv[2])",
            str(app / 'desktop/layout.cjs'), str(app)], check=True)
        # 复制期间源产物发生变化时拒绝交付。
        subprocess.run(['node', '-e', "require('./desktop/layout.cjs').loadLayout(process.cwd())"], cwd=ROOT, check=True)
        output.mkdir(mode=0o700)  # 独占保留新目标，绝不覆盖调用前已有的目录。
        target.rename(output)
    return {'directory': str(output), 'version': build['version'], 'files': len(manifest)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--archive', type=Path, default=ROOT / '.tools/runtime/electron-v43.8.6-linux-x64.zip')
    args = parser.parse_args()
    print(json.dumps(package(args.output, args.archive), ensure_ascii=False))
