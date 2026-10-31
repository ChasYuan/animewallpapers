import tempfile
import hashlib
import sqlite3
from pathlib import Path
import unittest
from unittest.mock import patch
from measure_recovery_selection import PROTOCOL, check_database, require_binary, run
from measure_startup_recovery import STARTUP_MARKERS, require_startup_binary, run as run_startup


class SelectionValidationTests(unittest.TestCase):
    def test_startup_rejects_ordinary_and_old_protocol_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'candidate'
            for body in [b'', b'ordinary', *[b'\0'.join(marker for marker in STARTUP_MARKERS if marker != missing) for missing in STARTUP_MARKERS]]:
                binary.write_bytes(body)
                with patch('measure_startup_recovery.require_unlocked_desktop') as desktop, \
                        patch('measure_startup_recovery.subprocess.Popen') as process:
                    with self.assertRaisesRegex(ValueError, 'startup_recovery_smoke_artifact_required'):
                        run_startup(binary, root / 'missing-fixture', root / 'unused')
                    desktop.assert_not_called(); process.assert_not_called()
                    self.assertFalse((root / 'unused').exists())

    def test_startup_accepts_required_markers_without_executing_target(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / 'candidate'
            binary.write_bytes(b'\0'.join(STARTUP_MARKERS))
            require_startup_binary(binary)

    def test_startup_rejects_arbitrary_output_before_desktop_or_fixture(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'candidate'
            binary.write_bytes(b'\0'.join(STARTUP_MARKERS))
            with patch('measure_startup_recovery.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'new_dedicated_startup_output_required'):
                    run_startup(binary, root / 'missing-fixture', root / 'unused')
                desktop.assert_not_called()

    def test_unsupported_fault_is_rejected_before_binary_desktop_or_output(self):
        with patch('measure_recovery_selection.require_binary') as binary, \
                patch('measure_recovery_selection.require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError, 'unsupported_confirmation_fault'):
                run(Path('/missing'), Path('/missing'), Path('/missing'), 'arbitrary')
            binary.assert_not_called()
            desktop.assert_not_called()

    def test_empty_and_old_binary_are_rejected_before_fixture_output_or_process(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'old'
            for body in [b'', b'M0_SMOKE_START', PROTOCOL]:
                binary.write_bytes(body)
                with patch('measure_recovery_selection.subprocess.Popen') as launch, \
                        patch('measure_recovery_selection.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'selection_smoke_binary_required'):
                        run(binary, root / 'missing-fixture', root / 'output')
                    launch.assert_not_called()
                    desktop.assert_not_called()
                    self.assertFalse((root / 'output').exists())

    def test_protocol_requires_both_static_markers_without_executing_binary(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary = Path(temporary) / 'fixed'
            binary.write_bytes(PROTOCOL + b'\0M0_SMOKE_START')
            require_binary(binary)

    def test_output_outside_project_runtime_is_rejected_before_desktop_or_mutation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / 'fixed'
            binary.write_bytes(PROTOCOL + b'\0M0_SMOKE_START')
            with patch('measure_recovery_selection.validate_fixture', return_value=({}, {}, {})), \
                    patch('measure_recovery_selection.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_selection_output_required'):
                    run(binary, root, root / 'recovery-selection-outside')
                desktop.assert_not_called()
                self.assertFalse((root / 'recovery-selection-outside').exists())

    def test_prestartup_copy_requires_verification_but_opened_copy_must_have_completed_it(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            images = root / 'saved-previews'
            images.mkdir()
            image = images / 'test.jpg'
            image.write_bytes(b'fixture')
            database = root / 'wallpaper.sqlite3'
            with sqlite3.connect(database) as connection:
                connection.executescript("CREATE TABLE settings(rating TEXT); INSERT INTO settings VALUES('safe'); CREATE TABLE download_directory_permission(path TEXT); CREATE TABLE downloads(task_id INTEGER,destination TEXT,state TEXT,sha256 TEXT,needs_verification INTEGER);")
                connection.execute('INSERT INTO downloads VALUES(1,?,?,?,1)', (str(image), 'completed', hashlib.sha256(b'fixture').hexdigest()))
            check_database(database, 'safe', needs_verification=1)
            with self.assertRaisesRegex(ValueError, 'selection_download_state'):
                check_database(database, 'safe')
            with sqlite3.connect(database) as connection:
                connection.execute('UPDATE downloads SET needs_verification=0')
            check_database(database, 'safe')
            image.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'selection_download_path'):
                check_database(database, 'safe')


if __name__ == '__main__':
    unittest.main()
