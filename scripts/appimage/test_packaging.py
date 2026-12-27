"""当前Electron运行时的来源、fuse和安全提取边界回归。"""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile
import electron_runtime

class RuntimeTests(unittest.TestCase):
    def test_cookie_fuse_rejects_unknown_or_ambiguous_schema(self):
        original = b'ELF' + electron_runtime.SENTINEL + b'\x01\x09101100011' + b'end'
        changed = electron_runtime.encrypted_cookie_binary(original)
        self.assertEqual(sum(a != b for a, b in zip(original, changed)), 1)
        self.assertIn(b'\x01\x09111100011', changed)
        for invalid in [b'empty', original * 2, changed,
                        original.replace(b'\x01\x09', b'\x02\x09'),
                        original.replace(b'\x01\x09', b'\x01\x08'),
                        original[:-5]]:
            with self.assertRaisesRegex(ValueError, 'electron_fuse_'):
                electron_runtime.encrypted_cookie_binary(invalid)

    @unittest.skipIf(sys.platform == 'win32', 'Linux AppImage ELF/POSIX 权限校验仅在 Linux 运行')
    def test_encrypted_runtime_is_verified_against_archive_not_manifest(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'electron.zip'
            binary = b'ELF' + electron_runtime.SENTINEL + b'\x01\x09101100011'
            with zipfile.ZipFile(archive, 'w') as bundle:
                for name in ['electron', 'version', 'LICENSE', 'LICENSES.chromium.html',
                             'icudtl.dat', 'resources.pak', 'chrome_crashpad_handler']:
                    entry = zipfile.ZipInfo(name)
                    entry.external_attr = (0o100755 if name == 'electron' else 0o100644) << 16
                    bundle.writestr(entry, binary if name == 'electron' else
                                    '43.8.6' if name == 'version' else 'fixture')
            digest = electron_runtime.sha(archive)
            (root / 'electron-runtime.json').write_text(json.dumps({'version': '43.8.6', 'sha256': digest}))
            (root / 'electron-launch').write_text('fixture')
            appdir = root / 'new'
            with patch.object(electron_runtime, 'HERE', root):
                electron_runtime.stage(archive, appdir, encrypt_cookies=True)
                electron_runtime.verified_files(archive, appdir, encrypt_cookies=True)
                with self.assertRaisesRegex(ValueError, 'content_or_mode'):
                    electron_runtime.verified_files(archive, appdir)
                with self.assertRaisesRegex(ValueError, 'new_output'):
                    electron_runtime.stage(archive, appdir, encrypt_cookies=True)
                installed = appdir / electron_runtime.RELATIVE / 'electron'
                installed.write_bytes(binary)
                with self.assertRaisesRegex(ValueError, 'content_or_mode'):
                    electron_runtime.verified_files(archive, appdir, encrypt_cookies=True)
                installed.unlink()
                source = root / 'source'
                source.write_bytes(binary)
                installed.symlink_to(source)
                with self.assertRaisesRegex(ValueError, 'content_or_mode'):
                    electron_runtime.verified_files(archive, appdir, encrypt_cookies=True)
            self.assertEqual(electron_runtime.sha(archive), digest)
            self.assertEqual(source.read_bytes(), binary)

    @unittest.skipIf(sys.platform == 'win32', 'Linux AppImage ELF/POSIX 权限校验仅在 Linux 运行')
    def test_electron_archive_is_locked_and_runtime_tampering_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'electron.zip'
            with zipfile.ZipFile(archive, 'w') as bundle:
                for name in ['electron', 'version', 'LICENSE', 'LICENSES.chromium.html',
                             'icudtl.dat', 'resources.pak', 'chrome_crashpad_handler']:
                    entry = zipfile.ZipInfo(name)
                    entry.external_attr = (0o104755 if name == 'electron' else 0o100644) << 16
                    bundle.writestr(entry, '43.8.6' if name == 'version' else 'fixture')
            lock = {'version': '43.8.6', 'sha256': electron_runtime.sha(archive)}
            (root / 'electron-runtime.json').write_text(json.dumps(lock))
            (root / 'electron-launch').write_text('fixture launcher')
            appdir = root / 'AppDir'
            with patch.object(electron_runtime, 'HERE', root):
                electron_runtime.stage(archive, appdir)
                electron_runtime.verified_files(archive, appdir)
                runtime = appdir / electron_runtime.RELATIVE
                self.assertEqual((runtime / 'electron').stat().st_mode & 0o7777, 0o755)
                with self.assertRaisesRegex(ValueError, 'new_output'):
                    electron_runtime.stage(archive, appdir)
                (runtime / 'electron').write_text('tampered')
                with self.assertRaisesRegex(ValueError, 'content_or_mode'):
                    electron_runtime.verified_files(archive, appdir)
                archive.write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError, 'checksum'):
                    electron_runtime.stage(archive, root / 'Other')
                self.assertFalse((root / 'Other').exists())

    def test_electron_archive_rejects_traversal_and_symlinks_before_writing(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for filename, mode in [('../outside', 0o100644), ('/absolute', 0o100644), ('link', 0o120777)]:
                archive = root / 'bad.zip'
                with zipfile.ZipFile(archive, 'w') as bundle:
                    entry = zipfile.ZipInfo(filename)
                    entry.external_attr = mode << 16
                    bundle.writestr(entry, 'fixture')
                with self.assertRaisesRegex(ValueError, 'path_or_limit'):
                    electron_runtime.archive_files(archive, {'sha256': electron_runtime.sha(archive)})

    def test_windows_runtime_staging_flips_cookie_fuse_and_rejects_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'electron-win.zip'
            binary = b'MZ' + electron_runtime.SENTINEL + b'\x01\x09101100011' + b'PE'
            with zipfile.ZipFile(archive, 'w') as bundle:
                for name, body in [
                    ('electron.exe', binary),
                    ('version', b'43.8.6'),
                    ('LICENSE', b'MIT'),
                    ('LICENSES.chromium.html', b'chromium'),
                    ('icudtl.dat', b'icu'),
                    ('resources.pak', b'pak'),
                    ('d3dcompiler_47.dll', b'd3d'),
                    ('ffmpeg.dll', b'ffmpeg'),
                    ('resources/default_app.asar', b'should-be-skipped'),
                ]:
                    bundle.writestr(name, body)
            digest = electron_runtime.sha(archive)
            lock = {'version': '43.8.6', 'sha256': '0' * 64, 'win32_x64': {'sha256': digest}}
            (root / 'electron-runtime.json').write_text(json.dumps(lock), encoding='utf-8')
            target = root / 'win-portable'
            with patch.object(electron_runtime, 'HERE', root):
                electron_runtime.stage_windows(archive, target, encrypt_cookies=True, exe_name='animewallpapers.exe')
                self.assertTrue((target / 'animewallpapers.exe').is_file())
                self.assertFalse((target / 'electron.exe').exists())
                self.assertFalse((target / 'resources/default_app.asar').exists())
                self.assertIn(b'\x01\x09111100011', (target / 'animewallpapers.exe').read_bytes())
                electron_runtime.verified_windows_files(archive, target, encrypt_cookies=True, exe_name='animewallpapers.exe')
                with self.assertRaisesRegex(ValueError, 'content'):
                    electron_runtime.verified_windows_files(archive, target, encrypt_cookies=False, exe_name='animewallpapers.exe')
                with self.assertRaisesRegex(ValueError, 'new_output'):
                    electron_runtime.stage_windows(archive, target, encrypt_cookies=True, exe_name='animewallpapers.exe')
                (target / 'animewallpapers.exe').write_bytes(binary)
                with self.assertRaisesRegex(ValueError, 'content'):
                    electron_runtime.verified_windows_files(archive, target, encrypt_cookies=True, exe_name='animewallpapers.exe')
                archive.write_bytes(b'corrupted')
                with self.assertRaisesRegex(ValueError, 'checksum'):
                    electron_runtime.stage_windows(archive, root / 'other', encrypt_cookies=True)
                self.assertFalse((root / 'other').exists())

if __name__ == '__main__':
    unittest.main()
