"""当前Electron交付的有界许可材料读取；不含旧Tauri打包／运行时逻辑。"""
import hashlib
import json
import os
from pathlib import Path
import stat

MAX_DOCUMENT_BYTES = 4 * 1024 * 1024
MAX_DOCUMENT_TOTAL_BYTES = 16 * 1024 * 1024

def read_document(root, relative, limit):
    if hasattr(os, 'O_DIRECTORY') and hasattr(os, 'O_NOFOLLOW'):
        directory = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            for component in relative.parts[:-1]:
                child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory)
                os.close(directory); directory = child
            descriptor = os.open(relative.name, os.O_RDONLY | os.O_NOFOLLOW | getattr(os, 'O_NONBLOCK', 0), dir_fd=directory)
            with os.fdopen(descriptor, 'rb') as source:
                before = os.fstat(source.fileno())
                if not stat.S_ISREG(before.st_mode) or not 0 <= before.st_size <= limit:
                    raise ValueError('unsafe_document_type_or_size')
                body = source.read(limit + 1)
                after = os.fstat(source.fileno())
            final = os.stat(relative.name, dir_fd=directory, follow_symlinks=False)
            identity = lambda value: (value.st_dev, value.st_ino, value.st_size, value.st_mtime_ns)
            if len(body) != before.st_size or identity(before) != identity(after) or identity(after) != identity(final):
                raise ValueError('document_changed_during_read')
            return body
        finally:
            os.close(directory)
    # Windows：无 POSIX dir_fd/O_DIRECTORY，先逐层拒绝符号链接再以非跟踪 lstat + 打开前后元数据一致性核验。
    source_path = root / relative
    before = source_path.lstat()
    if not stat.S_ISREG(before.st_mode) or not 0 <= before.st_size <= limit:
        raise ValueError('unsafe_document_type_or_size')
    with source_path.open('rb') as source:
        opened = os.fstat(source.fileno())
        if not stat.S_ISREG(opened.st_mode) or opened.st_size != before.st_size:
            raise ValueError('document_changed_during_read')
        body = source.read(limit + 1)
        after = os.fstat(source.fileno())
    final = source_path.lstat()
    identity = lambda value: (value.st_size, value.st_mtime_ns)
    if len(body) != before.st_size or identity(before) != identity(after) or identity(after) != identity(final):
        raise ValueError('document_changed_during_read')
    return body


def document_materials(root, relatives):
    """只读取仓库内普通文件，保存同一批原文字节，不跟随父目录链接。"""
    materials = {}
    total = 0
    for relative in relatives:
        path = Path(relative)
        if path.is_absolute() or '..' in path.parts or '\\' in relative or relative != path.as_posix() or relative in materials:
            raise ValueError('交付说明或许可材料缺失或不安全，未打包')
        source = root/path
        if any(parent.is_symlink() for parent in (source, *source.parents) if parent.is_relative_to(root)):
            raise ValueError('交付说明或许可材料缺失或不安全，未打包')
        try:
            body = read_document(root, path, min(MAX_DOCUMENT_BYTES, MAX_DOCUMENT_TOTAL_BYTES-total))
        except (OSError, ValueError) as error:
            raise ValueError('交付说明或许可材料缺失、变化或超限，未打包') from error
        if not body.strip():
            raise ValueError('交付说明或许可材料缺失或为空，未打包')
        total += len(body)
        materials[relative] = body
    license_index = 'docs/dependency-license-texts.json'
    if license_index in materials:
        try:
            index = json.loads(materials[license_index])
            expected = {'docs/THIRD_PARTY_LICENSE_TEXTS.txt':index['bundle_sha256'],
                        'docs/dependency-licenses.json':index['source_inventory_sha256'],
                        'docs/dependency-license-supplements.json':index['source_supplements_sha256']}
            if any(hashlib.sha256(materials[name]).hexdigest() != digest for name, digest in expected.items()):
                raise ValueError('license_material_digest_mismatch')
        except (KeyError, TypeError, ValueError) as error:
            raise ValueError('许可材料索引与原文不一致，未打包') from error
    return materials


def source_materials(project, documents):
    inventory_body = documents.get('docs/dependency-licenses.json')
    if inventory_body is None:
        raise ValueError('源码补充缺少对应许可材料')
    inventory = json.loads(inventory_body)
    if any(item.get('declared_license') == 'MPL-2.0' or item.get('local_patch') for item in inventory['cargo']):
        raise ValueError('当前依赖需要新增匹配的源码材料，不能复用已退役Tauri材料')
    lock_digest = hashlib.sha256((project / 'backend/Cargo.lock').read_bytes()).hexdigest()
    if inventory['inputs']['cargo_lock_sha256'] != lock_digest:
        raise ValueError('源码补充与Cargo锁不一致')
    report = {'schema_version': 2, 'cargo_lock_sha256': lock_digest,
              'inventory_sha256': hashlib.sha256(inventory_body).hexdigest(),
              'scope': '当前清单没有MPL-2.0源包或本地补丁依赖。'}
    return {'third-party-sources.json': (json.dumps(report, ensure_ascii=False, indent=2) + '\n').encode()}
