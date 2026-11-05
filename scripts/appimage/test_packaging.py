"""启动器环境隔离回归，不启动桌面或读取真实用户数据。"""
import os
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile
import electron_runtime

from audit_bundle import text_digest
from prepare_appdir import without_tiff_cache
from collect_sources import source_cached
from rebuild_verified_appdir import rebuild


class LauncherTests(unittest.TestCase):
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

    def test_rebuild_rejects_changed_baseline_without_creating_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            baseline = root / 'baseline'
            baseline.mkdir()
            (baseline / 'library').write_bytes(b'changed')
            audit = root / 'audit.json'
            audit.write_text(json.dumps({'failures': [], 'elf': [{'file': 'library', 'sha256': hashlib.sha256(b'original').hexdigest()}], 'assets': [], 'links': []}))
            binary = root / 'binary'
            binary.write_bytes(b'new-program')
            output = root / 'output'
            with self.assertRaisesRegex(ValueError, 'baseline_content_changed'):
                rebuild(baseline, audit, binary, root, output)
            self.assertFalse(output.exists())
            self.assertEqual((baseline / 'library').read_bytes(), b'changed')

    def test_rebuild_rejects_escaping_links_and_existing_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            baseline = root / 'baseline'
            baseline.mkdir()
            binary = root / 'binary'
            binary.write_bytes(b'program')
            (baseline / 'escape').symlink_to('../binary')
            audit = root / 'audit.json'
            audit.write_text(json.dumps({'failures': [], 'elf': [], 'assets': [], 'links': [{'file': 'escape', 'target': '../binary'}]}))
            output = root / 'output'
            with self.assertRaisesRegex(ValueError, 'baseline_link_changed'):
                rebuild(baseline, audit, binary, root, output)
            output.mkdir()
            with self.assertRaisesRegex(ValueError, 'new_output_required'):
                rebuild(baseline, audit, binary, root, output)

    def test_cached_source_requires_matching_version_and_complete_hashes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'source.tar.xz').write_bytes(b'archive')
            digest = hashlib.sha256(b'archive').hexdigest()
            (root / 'source.dsc').write_text(f'Source: fixture\nVersion: 1.0\nChecksums-Sha256:\n {digest} 7 source.tar.xz\n')
            self.assertTrue(source_cached(root, 'fixture', '1.0'))
            self.assertFalse(source_cached(root, 'fixture', '2.0'))
            (root / 'source.tar.xz').write_bytes(b'changed')
            self.assertFalse(source_cached(root, 'fixture', '1.0'))

    def test_tiff_removal_preserves_other_loader_descriptions(self):
        png = '"libpixbufloader-png.so"\n"png" 5 "gdk-pixbuf" "PNG" "LGPL"'
        tiff = '"libpixbufloader-tiff.so"\n"tiff" 5 "gdk-pixbuf" "TIFF" "LGPL"'
        svg = '"libpixbufloader-svg.so"\n"svg" 5 "gdk-pixbuf" "SVG" "LGPL"'
        self.assertEqual(without_tiff_cache('\n\n'.join([png, tiff, svg])), '\n\n'.join([png, svg]))

    def test_host_environment_saved_before_bundle_paths_and_arguments_preserved(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-apprun-') as directory:
            root = Path(directory)
            (root / 'usr/bin').mkdir(parents=True)
            (root / 'apprun-hooks').mkdir()
            shutil.copyfile(Path(__file__).with_name('AppRun'), root / 'AppRun')
            (root / 'apprun-hooks/linuxdeploy-plugin-gtk.sh').write_text(
                'export GTK_THEME="Adwaita:dark"\nexport GIO_MODULE_DIR="$APPDIR/usr/lib/gio/modules"\n')
            binary = root / 'usr/bin/anime-wallpaper'
            binary.write_text('#!/usr/bin/env bash\n/usr/bin/env -0\nprintf "ARG=%s\\0" "$@"\n')
            binary.chmod(0o755)
            env = {'PATH': '/usr/bin:/bin', 'GTK_THEME': 'HostTheme', 'LD_LIBRARY_PATH': '/host/lib',
                   'XDG_DATA_HOME': '/host/data', 'ANIMEWALLPAPER_KONACHAN_ELECTRON': '/host/electron'}
            result = subprocess.check_output(['bash', str(root / 'AppRun'), 'with spaces', '--flag'], env=env)
            entries = result.decode().split('\0')
            values = dict(line.split('=', 1) for line in entries if '=' in line)
            self.assertEqual(values['ANIMEWALLPAPER_DESKTOP_LD_LIBRARY_PATH'], '/host/lib')
            self.assertEqual(values['ANIMEWALLPAPER_DESKTOP_GTK_THEME'], 'HostTheme')
            self.assertEqual(values['ANIMEWALLPAPER_DESKTOP_XDG_DATA_HOME'], '/host/data')
            self.assertNotIn('ANIMEWALLPAPER_DESKTOP_GIO_MODULE_DIR', values)
            self.assertEqual(values['GTK_THEME'], 'Adwaita:dark')
            self.assertEqual(values['PWD'], str(root / 'usr'))
            self.assertEqual(values['ANIMEWALLPAPER_KONACHAN_ELECTRON'],
                             str(root / electron_runtime.RELATIVE / 'launch'))
            self.assertTrue(values['LD_LIBRARY_PATH'].startswith(str(root)))
            self.assertIn('ARG=with spaces', entries)
            self.assertIn('ARG=--flag', entries)
            env['ANIMEWALLPAPER_APPIMAGE_ENV_V1'] = '1'
            env['ANIMEWALLPAPER_DESKTOP_GTK_THEME'] = 'OriginalTheme'
            result = subprocess.check_output(['bash', str(root / 'AppRun')], env=env).decode()
            self.assertIn('ANIMEWALLPAPER_DESKTOP_GTK_THEME=OriginalTheme\0', result)

    def test_elf_text_identity_survives_debug_stripping(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-elf-') as directory:
            binary = Path(directory) / 'true'
            shutil.copyfile('/usr/bin/true', binary)
            before = text_digest(binary)
            self.assertIsNotNone(before)
            subprocess.run(['strip', '--strip-debug', str(binary)], check=True)
            self.assertEqual(before, text_digest(binary))


if __name__ == '__main__':
    unittest.main()
