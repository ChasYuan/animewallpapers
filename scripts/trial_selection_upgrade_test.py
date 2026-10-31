"""活动恢复副本升级工具的输入边界与语义审计，不启动GUI。"""
from pathlib import Path
import hashlib
import os
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import measure_trial_selection_upgrade as upgrade
from measure_trial_upgrade import seed_personal_data


class SelectionUpgradeTests(unittest.TestCase):
    def test_output_requires_new_project_batch(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            root = Path(directory)
            with patch.object(upgrade, 'RUNTIME', root):
                self.assertEqual(upgrade.dedicated_output(root / 'trial-selection-upgrade-new'), root / 'trial-selection-upgrade-new')
                for path in [root / 'other', root / 'nested/trial-selection-upgrade-new', root]:
                    with self.assertRaisesRegex(ValueError, 'dedicated_selection_upgrade_output'):
                        upgrade.dedicated_output(path)
                (root / 'trial-selection-upgrade-existing').mkdir()
                with self.assertRaisesRegex(ValueError, 'dedicated_selection_upgrade_output'):
                    upgrade.dedicated_output(root / 'trial-selection-upgrade-existing')

    def test_outside_fixture_refused_before_desktop_and_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            root = Path(directory)
            runtime = root / 'runtime'
            runtime.mkdir()
            output = runtime / 'trial-selection-upgrade-new'
            candidate = root / 'candidate'
            candidate.mkdir()
            binary = root / 'binary'
            binary.write_bytes(b'never executed')
            with patch.object(upgrade, 'RUNTIME', runtime), patch.object(upgrade, 'require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'project_snapshot_fixture_required'):
                    upgrade.run(candidate, candidate, binary, root, output)
                desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_snapshot_id_cannot_escape_dedicated_root(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            root = Path(directory)
            for value in ['../escape', '/tmp/escape', 'snapshot-1-1/escape', 'snapshot-1-1\\escape', 'recovered-1-1']:
                with self.assertRaisesRegex(ValueError, 'invalid_selection_upgrade_snapshot_id'):
                    upgrade.prepare_fixture(root, root, {'id': value})
                self.assertEqual(list(root.iterdir()), [])

    def test_image_destination_basename_does_not_become_traversal(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            root = Path(directory)
            fixture = root / 'fixture'
            fixture.mkdir()
            with sqlite3.connect(fixture / 'database.sqlite3') as db:
                db.execute('CREATE TABLE downloads(task_id INTEGER,destination TEXT)')
                db.execute('INSERT INTO downloads VALUES (1,?)', ('/any/path/..',))
            target = root / 'target'
            target.mkdir()
            with self.assertRaisesRegex(ValueError, 'invalid_selection_upgrade_image_name'):
                upgrade.prepare_fixture(fixture, target, {'id': 'snapshot-1-0'})
            self.assertEqual(list((target / 'saved-previews').iterdir()), [])
            self.assertFalse((root / 'escape').exists())

    def test_audit_allows_history_promotion_but_detects_data_loss(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            path = Path(directory) / 'database.sqlite3'
            with sqlite3.connect(path) as db:
                for migration in sorted((upgrade.ROOT / 'src-tauri/migrations').glob('*.sql')):
                    db.executescript(migration.read_text())
                seed_personal_data(db)
            before = upgrade.database_state(path)
            marker = upgrade.history_id(path)
            with sqlite3.connect(path) as db:
                spec = db.execute('SELECT spec FROM search_history ORDER BY history_id DESC LIMIT 1').fetchone()[0]
                db.execute('DELETE FROM search_history WHERE spec=?', (spec,))
                db.execute('INSERT INTO search_history(spec) VALUES (?)', (spec,))
            self.assertEqual(upgrade.database_state(path), before)
            self.assertGreater(upgrade.history_id(path), marker)
            with sqlite3.connect(path) as db:
                db.execute('DELETE FROM view_history')
            self.assertNotEqual(upgrade.database_state(path), before)

    def test_window_or_history_readiness_does_not_replace_download_verification(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            path = Path(directory) / 'database.sqlite3'
            with sqlite3.connect(path) as db:
                db.execute('CREATE TABLE search_history(history_id INTEGER)')
                db.execute('CREATE TABLE downloads(task_id INTEGER,state TEXT,needs_verification INTEGER)')
                db.execute('INSERT INTO search_history VALUES (2)')
                db.execute("INSERT INTO downloads VALUES (1,'completed',1)")
            self.assertFalse(upgrade.startup_observed(path, 1))
            with sqlite3.connect(path) as db:
                db.execute('UPDATE downloads SET needs_verification=0')
            self.assertTrue(upgrade.startup_observed(path, 1))
            self.assertFalse(upgrade.startup_observed(path, 2))

    def test_restored_images_must_keep_hash_and_independent_files(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-upgrade-') as directory:
            root = Path(directory)
            expected = hashlib.sha256(b'sample').hexdigest()
            databases = []
            for name in ('original', 'active'):
                folder = root / name
                (folder / 'saved-previews').mkdir(parents=True)
                image = folder / 'saved-previews/image.jpg'
                image.write_bytes(b'sample')
                database = folder / 'database.sqlite3'
                with sqlite3.connect(database) as db:
                    db.execute('CREATE TABLE downloads(task_id INTEGER,destination TEXT,sha256 TEXT)')
                    db.execute('INSERT INTO downloads VALUES (1,?,?)', (str(image), expected))
                databases.append(database)
            self.assertEqual(upgrade.audit_images(databases, expected)['independent_inodes'], 2)
            image = databases[1].parent / 'saved-previews/image.jpg'
            image.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'image_file_changed'):
                upgrade.audit_images(databases, expected)
            image.unlink()
            image.symlink_to(databases[0].parent / 'saved-previews/image.jpg')
            with self.assertRaisesRegex(ValueError, 'image_file_changed'):
                upgrade.audit_images(databases, expected)
            image.unlink()
            os.link(databases[0].parent / 'saved-previews/image.jpg', image)
            with self.assertRaisesRegex(ValueError, 'images_not_independent'):
                upgrade.audit_images(databases, expected)


if __name__ == '__main__':
    unittest.main()
