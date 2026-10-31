import unittest
import tempfile
from pathlib import Path
from measure_cache_isolation import valid_fallback, supported_artifact


class FallbackEvidence(unittest.TestCase):
    def test_ordinary_or_incomplete_artifact_is_rejected_before_starting_a_window(self):
        with tempfile.TemporaryDirectory(prefix="animewallpaper-cache-artifact-") as root:
            binary = Path(root) / "binary"
            for contents, expected in [(b"", False), (b"ordinary", False),
                                       (b"preview-cache-cold", False),
                                       (b"ANIMEWALLPAPER_MEASUREMENT_PREFLIGHT_V1", False),
                                       (b"a-preview-cache-cold-b-ANIMEWALLPAPER_MEASUREMENT_PREFLIGHT_V1-c", True)]:
                binary.write_bytes(contents)
                self.assertIs(supported_artifact(binary), expected)

    def test_failed_phase_or_changed_files_never_count_as_preservation(self):
        before = {"index.sqlite3": "original", "body.jpg": "body"}
        self.assertTrue(valid_fallback({"passed": True}, before, dict(before), True))
        for phase, after, linked in [
            ({"passed": False}, before, True),
            ({}, before, True),
            ({"passed": 1}, before, True),
            ({"passed": True}, {**before, "index.sqlite3": "changed"}, True),
            ({"passed": True}, {"index.sqlite3": "original"}, True),
            ({"passed": True}, before, False),
            ({"passed": True}, before, 1),
        ]:
            self.assertFalse(valid_fallback(phase, before, after, linked))
        self.assertFalse(valid_fallback({"passed": True}, {}, {}, True))


if __name__ == "__main__":
    unittest.main()
