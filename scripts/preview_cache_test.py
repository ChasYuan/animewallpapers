"""防止空回执、WebView 缓存和磁盘文件损坏被报告为缓存验证通过。"""
import copy
import hashlib
from pathlib import Path
import sqlite3
import tempfile
import unittest

from measure_preview_cache import cache_snapshot, valid_receipt


class CacheTests(unittest.TestCase):
    def receipt(self, phase):
        return {"passed": True, "posts": 4, "decoded": 4, "cache": {"samples": [
            {"phase": kind, "width": 300, "height": 169, "networkAttempts": int(kind == "cold"),
             "memoryHits": int(kind == "memory"), "diskHits": int(kind == "disk"),
             "networkBytes": 50 if kind == "cold" else 0}
            for kind in [phase, phase, "memory", "memory"]]}}

    def test_receipt_requires_actual_rust_path(self):
        for phase in ("cold", "disk"):
            receipt = self.receipt(phase)
            self.assertTrue(valid_receipt(receipt, phase))
            skipped = copy.deepcopy(receipt)
            skipped["cache"]["samples"][0].update(networkAttempts=0, diskHits=0, memoryHits=0)
            self.assertFalse(valid_receipt(skipped, phase))
            failed = copy.deepcopy(receipt)
            failed["passed"] = False
            self.assertFalse(valid_receipt(failed, phase))
        self.assertFalse(valid_receipt(None, "cold"))
        self.assertFalse(valid_receipt({"passed": True}, "cold"))

    def test_corrupted_or_extra_body_fails_snapshot(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            cache = root / "cache/io.github.ChasYuan.animewallpaper/previews-v1"
            cache.mkdir(parents=True)
            body = b"jpeg-test"
            with sqlite3.connect(cache / "index.sqlite3") as connection:
                connection.execute("CREATE TABLE previews(checksum TEXT, bytes INTEGER)")
                connection.execute("INSERT INTO previews VALUES (?, ?)", (hashlib.sha256(body).hexdigest(), len(body)))
            image = cache / "test.jpg"
            image.write_bytes(body)
            self.assertEqual(cache_snapshot(root)["entries"], 1)
            image.write_bytes(b"corrupted")
            with self.assertRaises(RuntimeError):
                cache_snapshot(root)
            image.write_bytes(body)
            (cache / "extra.jpg").write_bytes(body)
            with self.assertRaises(RuntimeError):
                cache_snapshot(root)


if __name__ == "__main__":
    unittest.main()
