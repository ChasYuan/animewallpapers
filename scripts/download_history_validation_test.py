"""历史清理GUI工具只读审计必须保护原图片与未决任务；不访问真实桌面。"""
import hashlib
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
from measure_download_history import APP,PROTOCOL,REFRESH_PROTOCOL,FOCUS_PROTOCOL,audit,run


class DownloadHistoryValidationTests(unittest.TestCase):
    def test_ordinary_and_empty_binaries_are_rejected_before_desktop_and_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'binary';output=root/'download-history-case'
            for body in (b'',b'ordinary-release',PROTOCOL,REFRESH_PROTOCOL,PROTOCOL+REFRESH_PROTOCOL):
                binary.write_bytes(body)
                with patch('measure_download_history.require_unlocked_desktop') as desktop:
                    with self.assertRaises(ValueError):run(binary,output)
                    desktop.assert_not_called();self.assertFalse(output.exists())

    def test_unrelated_output_is_rejected_before_any_desktop_access(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'test';binary.write_bytes(PROTOCOL+REFRESH_PROTOCOL+FOCUS_PROTOCOL)
            with patch('measure_download_history.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_history_output_required'):
                    run(binary,root/'unrelated')
                desktop.assert_not_called()

    def test_file_bytes_and_unresolved_record_and_id_watermark_are_independently_audited(self):
        with tempfile.TemporaryDirectory() as temporary:
            output=Path(temporary);root=output/'data'/APP;directory=root/'saved-previews'
            directory.mkdir(parents=True)
            hashes={}
            for post in range(1,5):
                body=b'preserve-unresolved-file' if post==3 else b'\xff\xd8\xffimage'+bytes([post])+b'\xff\xd9'
                name=f'yandere-{post}-preview.jpg';(directory/name).write_bytes(body)
                hashes[name]=hashlib.sha256(body).hexdigest()
            (root/'download-history-fixture.json').write_text(json.dumps(hashes))
            with closing(sqlite3.connect(root/'wallpaper.sqlite3')) as connection:
                connection.executescript("CREATE TABLE downloads(task_id INTEGER PRIMARY KEY AUTOINCREMENT,post_id INTEGER,state TEXT,needs_verification INTEGER); INSERT INTO downloads VALUES(3,3,'paused',1); UPDATE sqlite_sequence SET seq=4 WHERE name='downloads'; CREATE TABLE account_mirror(post_id INTEGER); CREATE TABLE sync_operations(operation_id INTEGER);")
            self.assertTrue(audit(output)['passed'])
            image=directory/'yandere-1-preview.jpg';original=image.read_bytes()
            image.write_bytes(b'\xff\xd8\xffchanged-but-valid-boundaries\xff\xd9')
            with self.assertRaisesRegex(ValueError,'original_file_changed'):audit(output)
            image.write_bytes(original)
            with closing(sqlite3.connect(root/'wallpaper.sqlite3')) as connection:
                connection.execute("UPDATE sqlite_sequence SET seq=3 WHERE name='downloads'")
                connection.commit()
            with self.assertRaisesRegex(ValueError,'watermark_changed'):audit(output)


if __name__=='__main__':unittest.main()
