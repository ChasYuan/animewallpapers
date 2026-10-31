"""创建独立本机受控程序材料，不启动会话、不写源站、不覆盖普通包。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile
from account_write_launcher import open_file, verify, verify_ordinary

ROOT = Path(__file__).resolve().parents[1]


def prepare(binary, output, post_id, ordinary_binary=None):
    parent = ROOT / '.tools' / 'account-write'
    if parent.resolve(strict=True) != parent or output.parent != parent \
            or not re.fullmatch(r'[a-z0-9][a-z0-9-]{0,79}', output.name):
        raise ValueError('仅创建本项目.tools/account-write中的新目录')
    if output.exists() or output.is_symlink():
        raise ValueError('不覆盖既有受控材料')
    if type(post_id) is not int or not 1 <= post_id <= 9_007_199_254_740_991:
        raise ValueError('需要有效且明确指定的图片ID')
    # 先在新私有暂存目录复制和检查，失败不会留下可误用的完成目录。
    with tempfile.TemporaryDirectory(prefix='.prepare-', dir=parent) as temporary:
        staging = Path(temporary)
        target = staging / 'animewallpapers-controlled'
        descriptor = open_file(binary)
        try:
            with os.fdopen(os.dup(descriptor), 'rb') as source, target.open('xb') as destination:
                shutil.copyfileobj(source, destination, 64 * 1024)
        finally:
            os.close(descriptor)
        target.chmod(0o500)
        with target.open('rb') as source:
            digest = hashlib.file_digest(source, 'sha256').hexdigest()
        info = json.loads((ROOT / 'package.json').read_text())
        manifest = {'protocol': 'ANIMEWALLPAPER_CONTROLLED_TRIAL_V1', 'version': info['version'],
                    'sha256': digest, 'bytes': target.stat().st_size, 'post_id': post_id, 'targets': [0, 3]}
        descriptor = open_file(target)
        try:
            verify(descriptor, manifest)
        finally:
            os.close(descriptor)
        (staging / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
        if ordinary_binary is not None:
            ordinary = staging / 'animewallpapers-ordinary'
            descriptor = open_file(ordinary_binary)
            try:
                with os.fdopen(os.dup(descriptor), 'rb') as source, ordinary.open('xb') as destination:
                    shutil.copyfileobj(source, destination, 64 * 1024)
            finally:
                os.close(descriptor)
            ordinary.chmod(0o500)
            ordinary_info = {'protocol': 'ANIMEWALLPAPER_BUILD_INFO_V1', 'version': manifest['version'],
                             'sha256': hashlib.sha256(ordinary.read_bytes()).hexdigest(), 'bytes': ordinary.stat().st_size}
            descriptor = open_file(ordinary)
            try:
                verify_ordinary(descriptor, ordinary_info)
            finally:
                os.close(descriptor)
            (staging / 'ordinary.json').write_text(json.dumps(ordinary_info, ensure_ascii=False, indent=2) + '\n')
        shutil.copyfile(ROOT / 'scripts/account_write_launcher.py', staging / 'run.py')
        (staging / 'README.txt').write_text(
            f'仅本机受控验证，非普通试用包，未公开发布。图片#{post_id}，目标仅0／3。\n'
            '启动检查协议V2；原评分也须为0／3，只允许0→3或3→0，原评分2或未知时不准备发送。\n'
            '先执行 python3 run.py --check；此操作不启动业务数据或发送源站请求。\n'
            '尚未取得具体账号、记录及0→3→0恢复操作授权前，不启动写回会话。\n'
            '获授权后使用 python3 run.py --enable-controlled-session。须在新会话本地登录，\n'
            '核对账号与原评分，逐次审阅并重输图片ID确认，结束后恢复原状态。\n'
            '未知结果先在同步记录只读核验，不盲目重试。数据仅保存在本目录runtime。\n'
            '不复制E／D或日常数据、凭据；不自动读取账号或执行任何评分。\n')
        if ordinary_binary is not None:
            with (staging / 'README.txt').open('a') as notes:
                notes.write('丢回执专项另需明确授权：--enable-lost-reply-session仅在成功评分3后一次丢回执，不影响恢复0。\n'
                            '关闭受控窗口后，用--check-recovery只读核对普通程序，再用--recover-with-ordinary打开同一runtime。\n'
                            '恢复会话不携带受控或丢回执变量；先重新认证并只读核验未知记录，不重复提交3；核对后恢复0。\n')
        # rename不能覆盖已有非空目录；完成前再次拒绝包括空目录与链接的竞争结果。
        if output.exists() or output.is_symlink():
            raise ValueError('不覆盖既有受控材料')
        staging.rename(output)
    return manifest


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--post-id', type=int, required=True)
    parser.add_argument('--ordinary-binary', type=Path)
    args = parser.parse_args()
    result = prepare(args.binary.absolute(), args.output.absolute(), args.post_id,
                     args.ordinary_binary.absolute() if args.ordinary_binary else None)
    print(json.dumps(result, ensure_ascii=False))
