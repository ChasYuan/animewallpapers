from contextlib import closing
import fcntl
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
import subprocess
from unittest.mock import patch

import trial_checkpoint as checkpoint


class CheckpointTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-checkpoint-test-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.data = self.root / 'trial-data'
        for name in checkpoint.PARTS:
            (self.data / name).mkdir(parents=True)
        self.db = self.data / 'data/wallpaper.sqlite3'
        with closing(sqlite3.connect(self.db)) as connection, connection:
            connection.execute('CREATE TABLE sample (value TEXT)')
            connection.execute("INSERT INTO sample VALUES ('before')")
        self.backup = self.root / 'before'
        self.retained = self.root / 'after'

    def test_wal_is_copied_and_rollback_preserves_both_generations(self):
        with closing(sqlite3.connect(self.db)) as connection, connection:
            connection.execute('PRAGMA journal_mode=WAL')
            connection.execute("INSERT INTO sample VALUES ('wal')")
            connection.commit()
            with checkpoint.idle(self.data):
                checkpoint.backup_locked(self.data, self.backup)
            self.assertTrue((self.backup / 'payload/data/wallpaper.sqlite3-wal').exists())
        with closing(sqlite3.connect(self.db)) as connection, connection:
            connection.execute("INSERT INTO sample VALUES ('after')")
        with checkpoint.idle(self.data):
            before = checkpoint.inventory(self.data / 'data')
            checkpoint.rollback_locked(self.data, self.backup, self.retained)
        self.assertEqual(before, checkpoint.inventory(self.retained / 'original-data'))
        self.assertEqual(before, checkpoint.inventory(self.retained / 'payload/data'))
        with closing(sqlite3.connect(self.db)) as connection, connection:
            self.assertEqual(connection.execute('SELECT value FROM sample').fetchall(), [('before',), ('wal',)])
        checkpoint.verify(self.backup)
        checkpoint.verify(self.retained)

    def test_busy_and_corrupt_checkpoints_never_touch_current_data(self):
        with (self.data / 'run.lock').open('w') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with self.assertRaises(ValueError), checkpoint.idle(self.data):
                self.fail('锁未阻止操作')
        with checkpoint.idle(self.data):
            checkpoint.backup_locked(self.data, self.backup)
            before = checkpoint.inventory(self.data)
            (self.backup / 'payload/data/wallpaper.sqlite3').write_bytes(b'corrupt')
            with self.assertRaises(ValueError):
                checkpoint.rollback_locked(self.data, self.backup, self.retained)
            self.assertEqual(before, checkpoint.inventory(self.data))
            self.assertFalse(self.retained.exists())

    def test_partial_rename_failure_restores_original_and_keeps_checkpoint(self):
        with checkpoint.idle(self.data):
            checkpoint.backup_locked(self.data, self.backup)
            (self.data / 'config/new-setting').write_text('keep')
            before = {name: checkpoint.inventory(self.data / name) for name in checkpoint.PARTS}
            rename = Path.rename
            def fail_config(path, target):
                if path.parent.name.startswith('restore-') and path.name == 'config':
                    raise OSError('模拟提交中断')
                return rename(path, target)
            with patch.object(Path, 'rename', fail_config), self.assertRaises(OSError):
                checkpoint.rollback_locked(self.data, self.backup, self.retained)
            self.assertEqual(before, {name: checkpoint.inventory(self.data / name) for name in checkpoint.PARTS})
            checkpoint.verify(self.backup)
            checkpoint.verify(self.retained)

    def test_launcher_uses_selected_binary_and_rejects_digest_change(self):
        scripts = self.root / 'scripts'
        scripts.mkdir()
        launcher = scripts / 'run-trial.sh'
        launcher.write_text((checkpoint.ROOT / 'scripts/run-trial.sh').read_text())
        stage = self.root / '.tools/ordinary/candidate'
        stage.mkdir(parents=True)
        binary = stage / 'anime-wallpaper'
        binary.write_text('#!/bin/sh\nprintf selected-release\n')
        binary.chmod(0o700)
        digest = checkpoint.hashlib.sha256(binary.read_bytes()).hexdigest()
        (stage / 'binary.sha256').write_text(digest + '  anime-wallpaper\n')
        (stage.parent / 'current').symlink_to(stage.name)
        result = subprocess.run(['bash', str(launcher)], capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, 'selected-release')
        binary.write_text('#!/bin/sh\nprintf changed\n')
        result = subprocess.run(['bash', str(launcher)], capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')

    def test_cli_activation_launch_and_rollback_use_ordinary_binary_name(self):
        scripts = self.root / 'scripts'
        scripts.mkdir()
        for name in ('trial_checkpoint.py', 'run-trial.sh'):
            (scripts / name).write_text((checkpoint.ROOT / 'scripts' / name).read_text())
        data = self.root / '.tools/trial-data'
        data.parent.mkdir()
        self.data.rename(data)
        stages = self.root / '.tools/ordinary'
        for name in ('old', 'new'):
            stage = stages / name
            stage.mkdir(parents=True)
            binary = stage / 'anime-wallpaper'
            binary.write_text('#!/bin/sh\nprintf ' + name + '\n')
            binary.chmod(0o700)
            (stage / 'binary.sha256').write_text(checkpoint.hashlib.sha256(binary.read_bytes()).hexdigest() + '  anime-wallpaper\n')
        (stages / 'current').symlink_to('old')
        def command(*arguments):
            result = subprocess.run(arguments, cwd=self.root, capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 0, result.stderr)
            return result
        command(sys.executable, str(scripts / 'trial_checkpoint.py'), 'backup', str(self.backup), '--activate', str(stages / 'new'))
        self.assertEqual((stages / 'current').resolve(), stages / 'new')
        self.assertEqual(command('bash', str(scripts / 'run-trial.sh')).stdout, 'new')
        (data / 'config/after').write_text('keep')
        command(sys.executable, str(scripts / 'trial_checkpoint.py'), 'rollback', str(self.backup), '--retained', str(self.retained), '--activate', str(stages / 'old'))
        self.assertEqual(command('bash', str(scripts / 'run-trial.sh')).stdout, 'old')
        self.assertEqual((self.retained / 'payload/config/after').read_text(), 'keep')
        self.assertFalse((data / 'config/after').exists())


if __name__ == '__main__':
    unittest.main()
