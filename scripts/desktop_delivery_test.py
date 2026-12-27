"""桌面构建中途源码变化拒绝发布清单；打包拒绝覆盖已有数据。"""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import build_desktop
import package_desktop
import package_windows


class DeliveryTests(unittest.TestCase):
    def test_changed_sources_cannot_receive_a_new_manifest(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            with patch.object(build_desktop, 'inputs', return_value={'src/App.svelte': 'new'}):
                with self.assertRaisesRegex(ValueError, 'sources_changed'):
                    build_desktop.write_manifest(root, 'debug', {'src/App.svelte': 'old'}, None)
            self.assertFalse((root / '.tools/desktop-build-debug.json').exists())

    def test_unverified_or_replaced_worker_cannot_receive_manifest(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            worker_rel = f'.tools/target/debug/{build_desktop.WORKER_NAME}'
            worker = root / worker_rel
            worker.parent.mkdir(parents=True)
            worker.write_bytes(b'worker')
            before = {'src/App.svelte': 'same'}
            identity = dict(version='1.0.3', sha256=build_desktop.digest(worker), bytes=worker.stat().st_size)
            with patch.object(build_desktop, 'inputs', return_value=before), patch.object(build_desktop, 'release_info', return_value={'version': '1.0.3'}):
                for invalid in [None, {**identity, 'sha256': 'a' * 64}, {**identity, 'bytes': 1}]:
                    with self.assertRaisesRegex(ValueError, 'worker_identity_changed'):
                        build_desktop.write_manifest(root, 'debug', before, invalid)
                result = build_desktop.write_manifest(root, 'debug', before, identity)
                self.assertEqual(result['files'][worker_rel], identity['sha256'])

    def test_existing_package_directory_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            marker = root / 'user-file'
            marker.write_text('retained')
            with self.assertRaisesRegex(ValueError, 'new_desktop_output_required'):
                package_desktop.package(root, root / 'absent.zip')
            self.assertEqual(marker.read_text(), 'retained')

    def test_windows_package_refuses_to_overwrite_existing_output(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            marker = root / 'existing.exe'
            marker.write_text('retained')
            with patch.object(package_windows, 'release_info', return_value={'version': '1.0.18'}), \
                 patch.object(package_windows, 'ensure_runtime_archive') as ensure:
                with self.assertRaisesRegex(ValueError, 'new_release_directory_required'):
                    package_windows.build(root, root / 'absent.zip')
                ensure.assert_not_called()
            self.assertEqual(marker.read_text(), 'retained')

    def test_windows_portable_archive_and_trailer_contract(self):
        import struct
        import zlib
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            staged = root / 'staged'
            (staged / 'resources/app/worker').mkdir(parents=True)
            (staged / 'animewallpapers.exe').write_bytes(b'MZ-electron-fixture')
            (staged / 'resources/app/worker/desktop-worker.exe').write_bytes(b'MZ-worker-fixture')
            launcher = root / 'portable-launcher.exe'
            launcher.write_bytes(b'MZ-launcher-stub')
            payload = root / 'payload.zlib'
            sha, compressed_bytes, unpacked_bytes = package_windows.write_portable_archive(staged, payload)
            self.assertEqual(compressed_bytes, payload.stat().st_size)
            self.assertEqual(unpacked_bytes, len(b'MZ-electron-fixture') + len(b'MZ-worker-fixture'))
            out_exe = root / 'animewallpapers-1.0.18-win32-x64-portable.exe'
            package_windows.assemble_portable_exe(
                launcher, payload, out_exe, payload_sha256=sha, unpacked_bytes=unpacked_bytes
            )
            data = out_exe.read_bytes()
            trailer = data[-package_windows.TRAILER_SIZE:]
            self.assertEqual(trailer[:8], package_windows.TRAILER_MAGIC)
            offset, size, unpacked = struct.unpack('<QQQ', trailer[8:32])
            self.assertEqual(offset, launcher.stat().st_size)
            self.assertEqual(size, compressed_bytes)
            self.assertEqual(unpacked, unpacked_bytes)
            self.assertEqual(trailer[32:].hex(), sha)
            raw = zlib.decompress(data[offset:offset + size])
            self.assertTrue(raw.startswith(package_windows.ARCHIVE_MAGIC))


if __name__ == '__main__':
    unittest.main()
