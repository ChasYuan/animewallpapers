#!/usr/bin/env python3
"""普通试用升级检查点；停机复制，回退保留当前数据，不覆盖备份。"""
import argparse
from contextlib import ExitStack, closing, contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import tempfile
import uuid

ROOT = Path(__file__).resolve().parent.parent
PARTS = ('data', 'config', 'cache')


def inventory(root):
    if root.is_symlink():
        raise ValueError('备份目录不能是链接')
    result = {}
    for path in sorted(root.rglob('*')):
        if path.is_symlink() or not (path.is_file() or path.is_dir()):
            raise ValueError('备份范围包含链接或特殊文件，未继续')
        if path.is_file():
            result[str(path.relative_to(root))] = hashlib.sha256(path.read_bytes()).hexdigest()
    return result


def sync_tree(root):
    for path in [*root.rglob('*'), root]:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)


@contextmanager
def idle(data):
    data.mkdir(parents=True, exist_ok=True)
    with ExitStack() as stack:
        paths = [data / 'run.lock', *sorted(data.rglob('.instance.lock'))]
        for path in paths:
            fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
            file = stack.enter_context(os.fdopen(fd, 'r+b'))
            try:
                fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise ValueError('试用程序或恢复窗口正在运行，请正常退出后重试') from None
        yield


def validate_databases(payload):
    count = 0
    # 在临时副本检查WAL，避免SQLite检查更改只读备份的共享内存文件。
    for database in payload.rglob('*.sqlite3'):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-checkpoint-') as temporary:
            target = Path(temporary) / database.name
            for suffix in ('', '-wal', '-shm'):
                source = Path(str(database) + suffix)
                if source.exists():
                    shutil.copy2(source, Path(str(target) + suffix))
            with closing(sqlite3.connect(target.as_uri() + '?mode=ro', uri=True)) as connection:
                if connection.execute('PRAGMA integrity_check').fetchall() != [('ok',)]:
                    raise ValueError('数据库完整性检查失败，未切换数据')
        count += 1
    return count


def verify(checkpoint):
    manifest = json.loads((checkpoint / 'manifest.json').read_text())
    if inventory(checkpoint / 'payload') != manifest['files']:
        raise ValueError('检查点摘要不符，未切换数据')
    validate_databases(checkpoint / 'payload')
    return manifest


def backup_locked(data, checkpoint):
    checkpoint.mkdir(mode=0o700)
    payload = checkpoint / 'payload'
    payload.mkdir(mode=0o700)
    for name in PARTS:
        source = data / name
        if source.exists():
            before = inventory(source)
            shutil.copytree(source, payload / name, symlinks=True)
            if inventory(source) != before or inventory(payload / name) != before:
                raise ValueError('复制期间数据变化，保留未完成检查点，未切换')
        else:
            (payload / name).mkdir()
    manifest = {'format': 1, 'files': inventory(payload), 'databases': validate_databases(payload)}
    (checkpoint / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
    verify(checkpoint)
    sync_tree(checkpoint)
    return manifest


def rollback_locked(data, checkpoint, retained):
    verify(checkpoint)
    backup_locked(data, retained)
    staged = data / ('restore-' + uuid.uuid4().hex)
    shutil.copytree(checkpoint / 'payload', staged)
    if inventory(staged) != verify(checkpoint)['files']:
        raise ValueError('恢复暂存摘要不符，原数据保留')
    sync_tree(staged)
    moved = []
    try:
        for name in PARTS:
            original = data / name
            previous = retained / ('original-' + name)
            if original.exists():
                original.rename(previous)
            moved.append((original, previous))
            (staged / name).rename(original)
    except BaseException:
        for original, previous in reversed(moved):
            if original.exists():
                original.rename(staged / original.name)
            if previous.exists():
                previous.rename(original)
        raise
    staged.rmdir()
    # retained同时保留试用后精确副本和原目录；无业务文件删除。


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('backup', 'verify', 'rollback'))
    parser.add_argument('checkpoint', type=Path)
    parser.add_argument('--retained', type=Path)
    parser.add_argument('--activate', type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    data = ROOT / '.tools/trial-data'
    if args.activate:
        stage = args.activate.resolve(strict=True)
        if stage.parent != (ROOT / '.tools/ordinary').resolve() or not os.access(stage / 'anime-wallpaper', os.X_OK):
            parser.error('只能激活项目ordinary目录中的已准备程序')
    if args.action == 'verify':
        result = verify(args.checkpoint)
    else:
        with idle(data):
            if args.action == 'backup':
                result = backup_locked(data, args.checkpoint)
            else:
                if args.retained is None:
                    parser.error('回退必须指定 --retained 保存试用后数据')
                rollback_locked(data, args.checkpoint, args.retained)
                result = verify(args.checkpoint)
            if args.activate:
                temporary = stage.parent / ('current-' + uuid.uuid4().hex)
                temporary.symlink_to(stage.name, target_is_directory=True)
                temporary.replace(stage.parent / 'current')
    print(json.dumps({'action': args.action, 'files': len(result['files']), 'databases': result['databases'], 'passed': True}))


if __name__ == '__main__':
    main()
