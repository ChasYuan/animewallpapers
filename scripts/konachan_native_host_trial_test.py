"""现行原生宿主探测器的隔离环境与自有进程清理；不访问源站。"""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import konachan_native_host_trial as trial


class NativeHostTrialTests(unittest.TestCase):
    def test_environment_is_local_and_parent_is_unchanged(self):
        with tempfile.TemporaryDirectory() as name, patch.dict(os.environ, {
            "XDG_CONFIG_HOME": "/keep/config", "GDK_BACKEND": "x11",
            "CHROME_USER_DATA_DIR": "/keep/profile", "DISPLAY": ":42",
        }):
            directory = Path(name)
            env = trial.browser_environment(directory)
            self.assertEqual(env["XDG_CONFIG_HOME"], str(directory / "config"))
            self.assertNotIn("GDK_BACKEND", env)
            self.assertNotIn("CHROME_USER_DATA_DIR", env)
            self.assertEqual(env["DISPLAY"], ":42")
            self.assertEqual(os.environ["XDG_CONFIG_HOME"], "/keep/config")
            self.assertEqual((directory / "config").stat().st_mode & 0o777, 0o700)

    def test_cleanup_targets_owned_group(self):
        other = subprocess.Popen(["/bin/sleep", "30"], start_new_session=True)
        owned = subprocess.Popen(["/bin/sleep", "30"], start_new_session=True)
        try:
            trial.stop_group(owned)
            self.assertIsNotNone(owned.poll())
            self.assertIsNone(other.poll())
        finally:
            trial.stop_group(other)
            if owned.poll() is None:
                trial.stop_group(owned)


if __name__ == "__main__":
    unittest.main()
