"""运行时来源采集器的身份／路径／预算风险；不启动桌面程序。"""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from collect_runtime_objects import MAX_MAP_BYTES, bound_object, collect, descendants, executable_maps, namespace_preflight, process_stat, snapshot


def stat_body(parent=1, start=77, name='application (worker)'):
    fields = ['S', str(parent)] + ['0'] * 17 + [str(start)] + ['0'] * 4
    return ('123 (' + name + ') ' + ' '.join(fields)).encode()


def elf():
    data = bytearray(64)
    data[:7] = b'\x7fELF\x02\x01\x01'
    data[16:20] = b'\x03\0\x3e\0'
    return bytes(data)


class RuntimeObjectsTests(unittest.TestCase):
    def test_namespace_mismatch_rejected_even_when_inode_matches(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / 'self').mkdir()
            app = root / 'app'
            app.write_bytes(elf())
            info = app.stat()
            (root / 'self/exe').symlink_to(app)
            device = f'{os.major(info.st_dev):x}:{os.minor(info.st_dev):x}'
            body = f'1000-2000 r-xp 0 {device} {info.st_ino} {app}\n'
            (root / 'self/maps').write_text(body)
            namespace_preflight(root)
            (root / 'self/maps').write_text(body.replace(f' {device} ', ' ff:ff '))
            with self.assertRaisesRegex(ValueError, 'runtime_mapping_namespace_mismatch'):
                namespace_preflight(root)

    def test_process_stat_parentheses_and_identity_boundaries(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / 'stat'
            path.write_bytes(stat_body())
            self.assertEqual(process_stat(path), (1, 77))
            for body in (b'', b'not proc stat', stat_body(start=0), stat_body(parent=-1), b'x' * 16385):
                path.write_bytes(body)
                with self.assertRaises(ValueError):
                    process_stat(path)

    def test_descendants_excludes_peers_and_rejects_reused_root(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for pid, parent, start in ((10, 1, 50), (20, 10, 60), (30, 20, 70), (40, 1, 80)):
                (root / str(pid)).mkdir()
                (root / str(pid) / 'stat').write_bytes(stat_body(parent, start))
            self.assertEqual(descendants(10, 50, root), {10: 50, 20: 60, 30: 70})
            with self.assertRaisesRegex(ValueError, 'root_identity_changed'):
                descendants(10, 51, root)

    def test_descendant_count_budget(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for pid in range(1, 131):
                (root / str(pid)).mkdir()
                (root / str(pid) / 'stat').write_bytes(stat_body(0 if pid == 1 else 1, pid))
            with self.assertRaisesRegex(ValueError, 'runtime_process_budget'):
                descendants(1, 1, root)

    def test_maps_only_file_executables_and_no_addresses_in_result(self):
        body = (b'1000-2000 r--p 0000 08:02 9 /usr/lib/libsample.so\n'
                b'2000-3000 r-xp 1000 08:02 9 /usr/lib/libsample.so\n'
                b'3000-4000 r-xp 0000 00:00 0 [vdso]\n'
                b'4000-5000 r-xp 0000 08:02 11 /usr/lib/gone.so (deleted)\n'
                b'5000-6000 r-xp 0000 08:02 12 /usr/lib/escaped\\012name.so\n')
        rows, excluded = executable_maps(body)
        self.assertEqual(rows, [{'path': '/usr/lib/libsample.so', 'device': [8, 2], 'inode': 9}])
        self.assertEqual(excluded, {'non_executable': 1, 'anonymous': 1, 'deleted': 1, 'unsupported_path': 1})

    def test_maps_rejects_empty_malformed_overlapping_or_oversized(self):
        for body in (b'', b'malformed', b'1000-2000 rwxp 0 08:01 1\n1000-2000 rwxp 0 08:01 2\n',
                     b'2000-1000 r-xp 0 08:01 1 /usr/lib/a.so\n', b'x' * (MAX_MAP_BYTES + 1)):
            with self.assertRaises(ValueError):
                executable_maps(body)

    def test_object_matches_actual_inode_device_and_elf_and_preserves_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            app = root / 'application'
            app.write_bytes(elf())
            info = app.stat()
            row = {'path': str(app), 'device': [os.major(info.st_dev), os.minor(info.st_dev)], 'inode': info.st_ino}
            value = bound_object(row, app, roots=())
            self.assertEqual(value['bytes'], 64)
            self.assertEqual(value['kind'], 'application')
            self.assertEqual(app.read_bytes(), elf())
            for changed in ({**row, 'inode': info.st_ino + 1}, {**row, 'device': [99, 99]}):
                with self.assertRaisesRegex(ValueError, 'runtime_object_mapping_changed'):
                    bound_object(changed, app, roots=())
            app.write_bytes(b'\x7fELF')
            with self.assertRaisesRegex(ValueError, 'runtime_elf_header_invalid'):
                bound_object(row, app, roots=())

    def test_outside_paths_and_system_alias_to_private_file_not_read(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            allowed = root / 'system'
            allowed.mkdir()
            private = root / 'private'
            private.write_bytes(elf())
            alias = allowed / 'alias.so'
            alias.symlink_to(private)
            info = private.stat()
            row = {'path': str(private), 'device': [os.major(info.st_dev), os.minor(info.st_dev)], 'inode': info.st_ino}
            self.assertIsNone(bound_object(row, root / 'application', roots=(allowed,)))
            self.assertIsNone(bound_object({**row, 'path': str(alias)}, root / 'application', roots=(allowed,)))
            self.assertEqual(private.read_bytes(), elf())

    def test_nonregular_object_does_not_block_or_follow_late_symlink(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            pipe = root / 'fifo'
            os.mkfifo(pipe)
            info = pipe.stat()
            row = {'path': str(pipe), 'device': [os.major(info.st_dev), os.minor(info.st_dev)], 'inode': info.st_ino}
            with self.assertRaisesRegex(ValueError, 'runtime_object_type_or_size'):
                bound_object(row, pipe, roots=())

    def test_snapshot_rejects_reused_identity_before_reading_maps(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / '10'
            directory.mkdir()
            (directory / 'stat').write_bytes(stat_body(start=100))
            with self.assertRaisesRegex(ValueError, 'process_identity_changed'):
                snapshot(10, 99, root / 'app', root)
            self.assertFalse((directory / 'maps').exists())

    def test_output_and_ordinary_artifact_rejected_before_desktop(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / 'candidate'
            binary.write_bytes(elf())
            with patch('collect_runtime_objects.require_unlocked_desktop') as desktop:
                with self.assertRaises(ValueError):
                    collect(binary, Path(temporary) / 'runtime-objects-unused')
                desktop.assert_not_called()

    def test_namespace_preflight_blocks_before_gui_or_output_creation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            runtime = root / '.tools/runtime'
            runtime.mkdir(parents=True)
            binary = root / '.tools/candidate'
            binary.write_bytes(elf())
            output = runtime / 'runtime-objects-unused'
            with patch('collect_runtime_objects.PROJECT', root), patch('collect_runtime_objects.RUNTIME', runtime), \
                 patch('collect_runtime_objects.require_release') as release, \
                 patch('collect_runtime_objects.namespace_preflight', side_effect=ValueError('runtime_mapping_namespace_mismatch')), \
                 patch('collect_runtime_objects.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'runtime_mapping_namespace_mismatch'):
                    collect(binary, output)
                release.assert_called_once()
                desktop.assert_not_called()
            self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()
