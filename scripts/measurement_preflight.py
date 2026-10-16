"""测量产物专有CLI：先静态识别，再以有界回执和时限运行。"""
import json
import mmap
import os
import selectors
import signal
import subprocess
import time

PROTOCOL = 'ANIMEWALLPAPER_MEASUREMENT_PREFLIGHT_V1'
ARGUMENT = '--animewallpaper-measurement-preflight-v1'
MAX_OUTPUT = 8192


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError('duplicate_field')
        result[key] = value
    return result


def inspect_frontend(binary, timeout=5, descriptor=None):
    if descriptor is None:
        with binary.open('rb') as source:
            if not os.fstat(source.fileno()).st_size:
                raise ValueError('测量产物为空')
            with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as data:
                if data.find(PROTOCOL.encode()) < 0:
                    raise ValueError('产物缺少测量预检入口')
            return inspect_frontend(binary, timeout, descriptor=source.fileno())
    environment = os.environ.copy()
    # CLI 在业务初始化前返回，不能借用已有测量场景环境启动窗口。
    environment.pop('ANIMEWALLPAPER_SMOKE', None)
    # 使用同一已打开文件；macOS离线风险测试复用/dev/fd，不依赖Linux /proc。
    descriptor_root = '/proc/self/fd' if os.path.isdir('/proc/self/fd') else '/dev/fd'
    if not os.path.isdir(descriptor_root):
        raise ValueError('此平台不支持测量预检的固定文件执行')
    process = subprocess.Popen([f'{descriptor_root}/{descriptor}', ARGUMENT], stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE, env=environment, start_new_session=True,
                               pass_fds=(descriptor,))
    buffers = {process.stdout: bytearray(), process.stderr: bytearray()}
    deadline = time.monotonic() + timeout
    try:
        with selectors.DefaultSelector() as selector:
            for stream in buffers:
                selector.register(stream, selectors.EVENT_READ)
            while selector.get_map():
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise ValueError('测量前端预检超时')
                for key, _ in selector.select(min(remaining, 0.1)):
                    data = os.read(key.fileobj.fileno(), 4096)
                    if not data:
                        selector.unregister(key.fileobj)
                    else:
                        buffers[key.fileobj].extend(data)
                        if sum(map(len, buffers.values())) > MAX_OUTPUT:
                            raise ValueError('测量前端预检回执超量')
            try:
                code = process.wait(timeout=max(0.001, deadline - time.monotonic()))
            except subprocess.TimeoutExpired as error:
                raise ValueError('测量前端预检超时') from error
        if code != 0 or buffers[process.stderr]:
            raise ValueError('测量前端预检失败')
        try:
            result = json.loads(buffers[process.stdout], object_pairs_hook=unique_object)
        except (ValueError, UnicodeError) as error:
            raise ValueError('测量前端预检回执无效') from error
        expected = {'bridge', 'domCohort', 'imageReady'}
        if not isinstance(result, dict) or set(result) != {'protocol', 'frontend', 'error'} \
                or result['protocol'] != PROTOCOL or result['error'] is not None \
                or not isinstance(result['frontend'], dict) or set(result['frontend']) != expected \
                or any(type(value) is not bool for value in result['frontend'].values()):
            raise ValueError('测量前端预检协议无效')
        return result['frontend']
    finally:
        # 即使子进程提早退出，也清理由它留下且仍持有管道的同组后代。
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.wait()
        for stream in buffers:
            stream.close()
