"""核对项目内glib最小安全回移：原发布文件逐字节摘要及唯一两行上游修复。"""
import argparse
import hashlib
import json
from pathlib import Path
import stat
import tarfile


CRATE_SHA256 = '233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5'
FIX_URL = 'https://github.com/gtk-rs/gtk-rs-core/commit/b5a4071e439bef2b5eea76c3aa25e5ae84839e34'
VARIANT_FILE = 'src/variant_iter.rs'


def digest(body):
    return hashlib.sha256(body).hexdigest()


def read_file(path, limit=2 * 1024 * 1024):
    if not stat.S_ISREG(path.lstat().st_mode) or path.stat().st_size > limit:
        raise ValueError('vendor_unsafe_file')
    body = path.read_bytes()
    if len(body) > limit:
        raise ValueError('vendor_file_budget')
    return body


def original_variant(body):
    old = b'let p: *mut libc::c_char = std::ptr::null_mut();'
    new = b'let mut p: *mut libc::c_char = std::ptr::null_mut();'
    before = b'                &p,\n'
    after = b'                &mut p,\n'
    if body.count(new) != 1 or body.count(after) != 1 or old in body or before in body:
        raise ValueError('vendor_fix_missing_or_changed')
    return body.replace(new, old, 1).replace(after, before, 1)


def verify(project, archive=None):
    project = project.resolve(strict=True)
    parent = project / 'src-tauri/vendor'
    root = parent / 'glib'
    if parent.is_symlink() or root.is_symlink() or root.resolve(strict=True) != root:
        raise ValueError('vendor_unsafe_root')
    provenance_bytes = read_file(parent / 'glib-provenance.json', 64 * 1024)
    provenance = json.loads(provenance_bytes)
    if type(provenance['schema_version']) is not int or (provenance['schema_version'], provenance['name'], provenance['version'],
            provenance['crate_sha256'], provenance['upstream_fix'], provenance['advisory']) != (
            1, 'glib', '0.18.5', CRATE_SHA256, FIX_URL, 'RUSTSEC-2024-0429'):
        raise ValueError('vendor_origin_changed')
    if provenance['registry'] != 'https://crates.io/api/v1/crates/glib/0.18.5/download':
        raise ValueError('vendor_origin_changed')
    expected = provenance['original_files']
    if not isinstance(expected, dict) or not 1 <= len(expected) <= 256:
        raise ValueError('vendor_invalid_file_list')
    actual = {}
    size = 0
    for path in root.rglob('*'):
        mode = path.lstat().st_mode
        if stat.S_ISDIR(mode):
            continue
        if len(actual) >= 256:
            raise ValueError('vendor_file_count_budget')
        body = read_file(path)
        size += len(body)
        if size > 4 * 1024 * 1024:
            raise ValueError('vendor_tree_budget')
        relative = path.relative_to(root).as_posix()
        actual[relative] = digest(original_variant(body) if relative == VARIANT_FILE else body)
    if actual != expected:
        raise ValueError('vendor_original_files_changed')
    if archive is not None:
        body = read_file(archive, 4 * 1024 * 1024)
        if digest(body) != CRATE_SHA256:
            raise ValueError('vendor_archive_checksum')
        originals = {}
        with tarfile.open(archive) as packed:
            for member in packed.getmembers():
                parts = Path(member.name).parts
                if member.isdir():
                    continue
                if not member.isfile() or parts[0] != 'glib-0.18.5' or '..' in parts or member.size > 2 * 1024 * 1024:
                    raise ValueError('vendor_archive_entry')
                name = Path(*parts[1:]).as_posix()
                if name in originals:
                    raise ValueError('vendor_archive_duplicate')
                originals[name] = digest(packed.extractfile(member).read())
        if originals != expected:
            raise ValueError('vendor_archive_files_changed')
    return {'name': 'glib', 'version': '0.18.5', 'origin': 'crates.io',
            'crate_sha256': CRATE_SHA256, 'upstream_fix': FIX_URL,
            'advisory': 'RUSTSEC-2024-0429', 'local_fix_verified': True,
            'provenance_sha256': digest(provenance_bytes), 'files': len(actual),
            'manifest_sha256': digest(read_file(root / 'Cargo.toml'))}


def verified_package(project, package):
    """仅接受已校验的唯一已知本地补丁，不将任意path依赖当作公开注册表包。"""
    if package.get('source') is not None or (package['name'], package['version']) != ('glib', '0.18.5'):
        raise ValueError('vendor_package_unrecognized')
    if Path(package['manifest_path']) != project.resolve() / 'src-tauri/vendor/glib/Cargo.toml':
        raise ValueError('vendor_manifest_unrecognized')
    return verify(project)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, help='可选：对照SHA绑定的原crates.io发布包')
    args = parser.parse_args()
    print(json.dumps(verify(Path(__file__).resolve().parents[1], args.archive)))
