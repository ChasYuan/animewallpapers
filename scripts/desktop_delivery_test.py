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
            marker = root / 'existing.zip'
            marker.write_text('retained')
            with patch.object(package_windows, 'release_info', return_value={'version': '1.0.17'}), \
                 patch.object(package_windows, 'ensure_runtime_archive') as ensure:
                with self.assertRaisesRegex(ValueError, 'new_release_directory_required'):
                    package_windows.build(root, root / 'absent.zip')
                ensure.assert_not_called()
            self.assertEqual(marker.read_text(), 'retained')


if __name__ == '__main__':
    unittest.main()
