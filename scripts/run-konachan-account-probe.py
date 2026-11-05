#!/usr/bin/env python3
"""本机终端的单次K认证输入；凭据只经匿名管道，不写参数、环境或文件。"""
import argparse
import getpass
import json
import re
from pathlib import Path
import subprocess
import sys
import warnings

ROOT = Path(__file__).resolve().parents[1]


def main(reads=False, attempt=1, vote_post=None, approved_vote=False, vote_steps='3', inspect_vote=None):
    inspecting = inspect_vote is not None
    vote = vote_post is not None and not inspecting
    if inspecting and (not re.fullmatch(r'konachan-vote-[A-Za-z0-9]{6}', inspect_vote) or reads or approved_vote or vote_steps != '3' or type(vote_post) is not int or not 0 < vote_post <= 9007199254740991):
        raise ValueError('只读核验范围无效')
    if vote_steps not in ('3', '1-2') or (vote_steps != '3' and not vote):
        raise ValueError('受控评分步骤无效')
    if (vote or approved_vote) and (not vote or not approved_vote or reads or type(vote_post) is not int or not 0 < vote_post <= 9007199254740991):
        raise ValueError('受控写回须先确认具体图片、评分步骤及恢复方案')
    if not sys.stdin.isatty():
        raise RuntimeError('请从本机终端启动，不能从聊天或命令参数提供凭据')
    directory = ROOT / ('.tools/validation/konachan-account-vote-2026-11-05' if vote or inspecting else '.tools/validation/konachan-account-api-contract-2026-11-04')
    if attempt not in (1,2,3):
        raise ValueError('验证轮次无效')
    suffix = '-1-2' if vote_steps == '1-2' else ''
    if vote and attempt != 1:
        suffix += f'-attempt-{attempt}'
    path = directory / (f'vote-{vote_post}{suffix}-observed.json' if vote else ('read-observed.json' if attempt==1 else f'read-observed-{attempt}.json') if reads else 'login-observed.json')
    if inspecting:
        path = directory / f'inspect-{inspect_vote}-observed.json'
    if path.exists():
        raise RuntimeError('已有本次证据，不重复认证')
    warnings.simplefilter('error', getpass.GetPassWarning)
    sequence = '0→1→2→0' if vote_steps == '1-2' else '0→3→0'
    print(f'Konachan 只读恢复核验：图片{vote_post}，只读取原试验队列和远端评分，不提交评分。' if inspecting else f'Konachan 受控写回：图片{vote_post}，仅Safe且原评分0时执行{sequence}；失败即停，保留队列。' if vote else f'Konachan 只读链验证：第{attempt}轮' if reads else 'Konachan 单次认证验证')
    child = subprocess.Popen([
        '/usr/lib/electron43/electron', 'scripts/konachan-session-api-probe.cjs',
        '--api-page', '--isolated-api', '--account-login',
    ] + ([f'--inspect-vote-dir={inspect_vote}', f'--vote-post-id={vote_post}'] if inspecting else ['--account-vote', f'--vote-post-id={vote_post}', '--approved-vote-test', f'--vote-steps={vote_steps}'] if vote else ['--account-reads'] if reads else []), cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        print('请在新官网窗口完成验证，等API显示JSON。不要在网页登录；本次账号只用于一次API认证。')
        input('显示JSON且加载完成后，在这里按回车；取消请按Ctrl+C。')
        username = input('K账号：')
        password = getpass.getpass('K密码（隐藏输入，不会保存）：')
        if not username or len(username.encode()) > 128 or username.strip() != username or any(ord(c)<32 or ord(c)==127 for c in username):
            raise ValueError('账号格式不符')
        if not password or len(password.encode()) > 1024 or '\0' in password:
            raise ValueError('密码格式不符')
        wire = json.dumps(dict(username=username, password=password), ensure_ascii=False) + '\n'
        username = password = None
        output, _ = child.communicate(wire, timeout=300 if vote or inspecting else 180 if reads else 45)
        wire = None
        reports = []
        for line in output.splitlines():
            try:
                result = json.loads(line)
            except ValueError:
                continue
            allowed = {'probe', 'kind', 'sameSession', 'site', 'identityVerified', 'applicationLogin', 'apiRequests', 'bodyDiskWrites','mirrorSeen','mirrorState','personalScoreRead','stage','trace'}
            if vote:
                allowed |= {'postId','expectedBase','target','firstOutcome','restoreOutcome','restoreRequired','operationIds','dataRetained','dataDirectory','steps','outcomes'}
            if inspecting:
                allowed |= {'postId','score','zeroConfirmed','operationId','inspectionOutcome','writeRequests'}
            if isinstance(result, dict) and result.get('probe') == ('konachan_vote_inspection' if inspecting else 'konachan_account_vote' if vote else 'konachan_account_read' if reads else 'konachan_account_login') and result.keys() <= allowed:
                reports.append(result)
        if len(reports) != 1:
            raise RuntimeError('未收到完整认证结果；不自动重试')
        report = dict(reports[0], exitCode=child.returncode, stderrSuppressed=True)
        directory.mkdir(parents=True, exist_ok=True)
        # 不覆盖已有证据，避免重复运行掩盖首次失败。
        with path.open('x') as target:
            json.dump(report, target, ensure_ascii=False, indent=2)
            target.write('\n')
        print(json.dumps(report, ensure_ascii=False))
        input('结果已保存（不含账号、密码或认证材料）。按回车关闭。')
    finally:
        if child.poll() is None:
            try:
                child.stdin.write('quit\n')
                child.stdin.flush()
            except (BrokenPipeError, OSError, ValueError):
                pass
            try:
                child.wait(timeout=7)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


if __name__ == '__main__':
    try:
        parser=argparse.ArgumentParser()
        parser.add_argument('--reads',action='store_true')
        parser.add_argument('--attempt',type=int,choices=(1,2,3),default=1)
        parser.add_argument('--vote-post-id',type=int)
        parser.add_argument('--approved-vote-test',action='store_true')
        parser.add_argument('--vote-steps', choices=('3', '1-2'), default='3')
        parser.add_argument('--inspect-vote-dir')
        args=parser.parse_args()
        main(args.reads,args.attempt,args.vote_post_id,args.approved_vote_test,args.vote_steps,args.inspect_vote_dir)
    except (KeyboardInterrupt, EOFError):
        print('\n已取消，不自动重试。')
    except Exception:
        # 不打印异常对象或局部变量，避免第三方异常带出认证输入。
        print('本次认证验证未完成；保留停止点，不自动重试。')
        sys.exit(1)
