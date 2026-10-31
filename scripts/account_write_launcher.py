"""仅供本机明确授权后的受控会话；--check只读，不创建业务目录。"""
import fcntl
import hashlib
import json
import mmap
import os
from pathlib import Path
import stat
import re
import subprocess
import sys
import tempfile

MAX_BINARY = 256 * 1024 * 1024


def open_file(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        info = os.fstat(descriptor)
        if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= MAX_BINARY:
            raise ValueError('不支持的程序文件')
        return descriptor
    except BaseException:
        os.close(descriptor)
        raise


def clean_environment():
    return {key: value for key, value in os.environ.items()
            if not key.startswith(('ANIMEWALLPAPER_', 'VITE_ANIMEWALLPAPER_'))}


def verify(descriptor, manifest):
    if not isinstance(manifest, dict) or set(manifest) != {'protocol', 'version', 'sha256', 'bytes', 'post_id', 'targets'} \
            or manifest['protocol'] != 'ANIMEWALLPAPER_CONTROLLED_TRIAL_V1' \
            or type(manifest['post_id']) is not int \
            or not 1 <= manifest['post_id'] <= 9_007_199_254_740_991 \
            or type(manifest['bytes']) is not int or not 0 < manifest['bytes'] <= MAX_BINARY \
            or not isinstance(manifest['version'], str) or not manifest['version'] \
            or not isinstance(manifest['sha256'], str) or not re.fullmatch('[a-f0-9]{64}', manifest['sha256']) \
            or manifest['targets'] != [0, 3] or any(type(value) is not int for value in manifest['targets']):
        raise ValueError('受控清单无效')
    before = os.fstat(descriptor)
    os.lseek(descriptor, 0, os.SEEK_SET)
    with os.fdopen(os.dup(descriptor), 'rb') as source:
        digest = hashlib.file_digest(source, 'sha256').hexdigest()
    if before.st_size != manifest['bytes'] or digest != manifest['sha256']:
        raise ValueError('程序摘要不匹配，未启动')
    with mmap.mmap(descriptor, 0, access=mmap.ACCESS_READ) as body:
        if body[:5] != b'\x7fELF\x02' or int.from_bytes(body[18:20], 'little') != 62 \
                or body.find(b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1') < 0 \
                or body.find(b'ANIMEWALLPAPER_ACCOUNT_WRITE_PREFLIGHT_V2') < 0 \
                or any(body.find(marker) >= 0 for marker in (b'M0_SMOKE_START', b'__ANIMEWALLPAPER_PREVIEW_QUEUE__')):
            raise ValueError('仅接受含新启动检查的Linux受控非smoke程序')
    # 同一打开FD完成身份与能力检查，路径替换不能切换到另一程序。
    executable = f'/proc/self/fd/{descriptor}'
    with tempfile.TemporaryDirectory(prefix='animewallpaper-write-check-') as temporary:
        environment = clean_environment()
        paths = [Path(temporary) / name for name in ('data', 'config', 'cache')]
        environment.update(dict(zip(('XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME'), map(str, paths))))
        reports = []
        for argument in ('--build-info', '--account-write-preflight-v2'):
            result = subprocess.run([executable, argument], pass_fds=(descriptor,),
                                    env=environment, check=True, capture_output=True, timeout=10)
            if len(result.stdout) > 4096 or result.stderr:
                raise ValueError('程序检查回执无效')
            reports.append(json.loads(result.stdout))
        if any(path.exists() for path in paths):
            raise ValueError('只读检查意外启动业务数据')
    identity, capabilities = reports
    if identity != {'protocol': 'ANIMEWALLPAPER_BUILD_INFO_V1', 'version': manifest['version'],
                    'sha256': digest, 'bytes': before.st_size} \
            or capabilities != {'protocol': 'ANIMEWALLPAPER_ACCOUNT_WRITE_PREFLIGHT_V2',
                                'version': manifest['version'], 'smoke': False, 'writeUi': True, 'targets': [0, 3],
                                'transitions': [[0, 3], [3, 0]]}:
        raise ValueError('仅接受受控非smoke程序，未启动')
    after = os.fstat(descriptor)
    if (before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_size, after.st_mtime_ns, after.st_ctime_ns):
        raise ValueError('检查期间程序变化，未启动')
    return executable


def private_directory(path):
    path.mkdir(mode=0o700, exist_ok=True)
    info = path.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() \
            or stat.S_IMODE(info.st_mode) & 0o077:
        raise ValueError('受控数据目录须为当前用户独占普通目录')


def verify_ordinary(descriptor, manifest):
    if not isinstance(manifest, dict) or set(manifest) != {'protocol', 'version', 'sha256', 'bytes'} \
            or manifest['protocol'] != 'ANIMEWALLPAPER_BUILD_INFO_V1' \
            or type(manifest['bytes']) is not int or not 0 < manifest['bytes'] <= MAX_BINARY \
            or not isinstance(manifest['version'], str) or not manifest['version'] \
            or not isinstance(manifest['sha256'], str) or not re.fullmatch('[a-f0-9]{64}', manifest['sha256']):
        raise ValueError('普通恢复程序身份无效')
    before = os.fstat(descriptor)
    os.lseek(descriptor, 0, os.SEEK_SET)
    with os.fdopen(os.dup(descriptor), 'rb') as source:
        digest = hashlib.file_digest(source, 'sha256').hexdigest()
    if before.st_size != manifest['bytes'] or digest != manifest['sha256']:
        raise ValueError('普通恢复程序摘要不符')
    with mmap.mmap(descriptor, 0, access=mmap.ACCESS_READ) as body:
        if body[:5] != b'\x7fELF\x02' or int.from_bytes(body[18:20], 'little') != 62 \
                or any(body.find(marker) >= 0 for marker in (
                    b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1',
                    b'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1', b'__ANIMEWALLPAPER_PREVIEW_QUEUE__')):
            raise ValueError('恢复只接受普通非诊断程序')
    executable = f'/proc/self/fd/{descriptor}'
    with tempfile.TemporaryDirectory(prefix='animewallpaper-recovery-check-') as temporary:
        environment = clean_environment()
        paths = [Path(temporary) / name for name in ('data', 'config', 'cache')]
        environment.update(dict(zip(('XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME'), map(str, paths))))
        result = subprocess.run([executable, '--build-info'], pass_fds=(descriptor,), env=environment,
                                check=True, capture_output=True, timeout=10)
        if len(result.stdout) > 4096 or result.stderr or json.loads(result.stdout) != manifest \
                or any(path.exists() for path in paths):
            raise ValueError('普通恢复程序检查未通过')
    after = os.fstat(descriptor)
    if (before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (after.st_size, after.st_mtime_ns, after.st_ctime_ns):
        raise ValueError('普通恢复程序检查期间变化')
    return executable


def main(arguments, root=None):
    if arguments not in (['--check'], ['--enable-controlled-session'],
                         ['--enable-lost-reply-session'], ['--check-recovery'], ['--recover-with-ordinary']):
        raise ValueError('先用 --check 核对；取得具体记录写回授权后才能使用 --enable-controlled-session')
    root = Path(__file__).resolve().parent if root is None else root
    recovery = arguments in (['--check-recovery'], ['--recover-with-ordinary'])
    lost_reply = arguments == ['--enable-lost-reply-session']
    manifest_descriptor = open_file(root / ('ordinary.json' if recovery else 'manifest.json'))
    with os.fdopen(manifest_descriptor, 'rb') as source:
        manifest = json.loads(source.read(4097))
    descriptor = open_file(root / ('animewallpapers-ordinary' if recovery else 'animewallpapers-controlled'))
    try:
        executable = verify_ordinary(descriptor, manifest) if recovery else verify(descriptor, manifest)
        if lost_reply:
            with mmap.mmap(descriptor, 0, access=mmap.ACCESS_READ) as body:
                if body.find(b'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1') < 0:
                    raise ValueError('此受控程序不支持丢回执验证，未启动')
        print('普通恢复程序核对通过。' if recovery else f"受控非smoke程序核对通过：#{manifest['post_id']}，仅评分0／3；检查不会发送源站请求。", flush=True)
        if arguments in (['--check'], ['--check-recovery']):
            return 0
        runtime = root / 'runtime'
        if recovery and not runtime.exists():
            raise ValueError('尚无受控数据，不能启动恢复会话')
        os.umask(0o077)
        private_directory(runtime)
        for name in ('data', 'config', 'cache'):
            private_directory(runtime / name)
        lock = os.open(runtime / 'run.lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
        try:
            if not stat.S_ISREG(os.fstat(lock).st_mode):
                raise ValueError('受控会话锁无效')
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            environment = clean_environment()
            environment.update({
                'XDG_DATA_HOME': str(runtime / 'data'), 'XDG_CONFIG_HOME': str(runtime / 'config'),
                'XDG_CACHE_HOME': str(runtime / 'cache'), 'GDK_BACKEND': 'x11',
                'WEBKIT_DISABLE_DMABUF_RENDERER': '1',
            })
            if not recovery:
                environment.update(ANIMEWALLPAPER_ACCOUNT_WRITE_OPT_IN='1',
                                   ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID=str(manifest['post_id']))
            if lost_reply:
                environment['ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1'] = '1'
            return subprocess.run([executable], pass_fds=(descriptor,), env=environment, check=False).returncode
        finally:
            os.close(lock)
    finally:
        os.close(descriptor)


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except (OSError, ValueError, subprocess.SubprocessError):
        print('受控启动未完成；请核对本机材料、目录和授权，已有数据保留。', file=sys.stderr)
        sys.exit(1)
