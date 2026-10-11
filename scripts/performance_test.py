"""验证帧统计与 Linux stat 字段，避免基线报告误算。"""
import tempfile
import unittest
from pathlib import Path

from measure_performance import percentile, read_stat, sample_tree, summarize_frames


class PerformanceTests(unittest.TestCase):
    def fake_process(self, root, pid, parent, start):
        directory = root / str(pid)
        directory.mkdir(exist_ok=True)
        fields = ["S", str(parent)] + ["0"] * 20
        fields[19], fields[21] = str(start), "2"
        (directory / "stat").write_text(f"{pid} (child) " + " ".join(fields))
        (directory / "smaps_rollup").write_text("Pss: 123 kB\n")

    def test_tree_includes_grandchildren_but_not_unrelated_processes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for pid, parent in ((100, 1), (101, 100), (102, 101), (200, 1)):
                self.fake_process(root, pid, parent, pid * 10)
            tree, pss = sample_tree(100, set(), root)
        self.assertEqual(set(tree), {(100, 1000), (101, 1010), (102, 1020)})
        self.assertEqual(pss, 3 * 123 * 1024)

    def test_reparented_child_is_tracked_and_pid_reuse_is_excluded(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            known = {(101, 1010), (102, 1020)}
            self.fake_process(root, 100, 1, 1000)
            self.fake_process(root, 101, 1, 1010)
            self.fake_process(root, 102, 1, 9999)
            (root / "101" / "smaps_rollup").unlink()
            tree, pss = sample_tree(100, known, root)
        self.assertEqual(set(tree), {(100, 1000), (101, 1010)})
        self.assertIsNone(pss)  # 缺失 PSS 不报告为零或不完整求和。

    def test_percentile_and_empty(self):
        self.assertIsNone(percentile([], .95))
        self.assertEqual(percentile(list(range(1, 101)), .95), 95)

    def test_regular_and_missed_callbacks(self):
        regular = summarize_frames([0, 10, 20, 30], 100)
        self.assertEqual(regular["over_1_5_budget"], 0)
        self.assertEqual(regular["estimated_missed_callbacks"], 0)
        missed = summarize_frames([0, 10, 40, 50], 100)
        self.assertEqual(missed["p99_ms"], 30)
        self.assertEqual(missed["over_1_5_budget"], 1)
        self.assertEqual(missed["estimated_missed_callbacks"], 2)

    def test_invalid_trace(self):
        for trace in ([0, 0], [10, 0], [0, float("nan")]):
            with self.assertRaises(ValueError):
                summarize_frames(trace, 60)
        self.assertEqual(summarize_frames([0], 60)["interval_count"], 0)

    def test_stat_with_spaces_and_parentheses(self):
        fields = ["S", "123"] + ["0"] * 20
        fields[11], fields[12], fields[19], fields[21] = "20", "30", "456", "2"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "stat"
            path.write_text("42 (WebKit (child)) " + " ".join(fields))
            stat = read_stat(path)
        self.assertEqual(stat["ppid"], 123)
        self.assertEqual(stat["ticks"], 50)
        self.assertEqual(stat["start"], 456)
        self.assertGreater(stat["rss_bytes"], 0)


if __name__ == "__main__":
    unittest.main()
