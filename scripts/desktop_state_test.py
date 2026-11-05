"""保留当前桌面可访问性判断，不依赖旧WebKit测量工具。"""
import subprocess
import unittest
from unittest.mock import patch
from check_desktop import desktop_state, require_unlocked_desktop

class DesktopStateTests(unittest.TestCase):
    def test_locked_and_unlocked_are_distinct(self):
        for output, expected in (("true\n", "locked"), ("false\n", "unlocked")):
            with patch("check_desktop.subprocess.run", return_value=subprocess.CompletedProcess([], 0, output, "")):
                self.assertEqual(desktop_state()["state"], expected)

    def test_unavailable_and_timeout_are_unknown(self):
        for error in (FileNotFoundError(), subprocess.TimeoutExpired([], 5)):
            with patch("check_desktop.subprocess.run", side_effect=error):
                self.assertEqual(desktop_state()["state"], "unknown")

    def test_failure_and_unexpected_response_are_unknown(self):
        for result in (subprocess.CompletedProcess([], 1, "false", ""), subprocess.CompletedProcess([], 0, "unexpected", "")):
            with patch("check_desktop.subprocess.run", return_value=result):
                self.assertEqual(desktop_state()["state"], "unknown")

    def test_visible_measurement_requires_confirmed_unlocked_session(self):
        for state in ("locked", "unknown"):
            with patch("check_desktop.desktop_state", return_value={"state": state}):
                with self.assertRaises(RuntimeError):
                    require_unlocked_desktop()

if __name__ == '__main__':
    unittest.main()
