from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from measure_viewer_navigation_write import audit,APP

class NavigationWriteAuditTests(unittest.TestCase):
    def fixture(self,root,count):
        folder=root/'data'/APP;folder.mkdir(parents=True);path=folder/'wallpaper.sqlite3'
        ids=[row['id'] for row in json.loads(Path('src-tauri/fixtures/yandere-safe.json').read_text())]
        with closing(sqlite3.connect(path)) as db,db:
            for table in ('local_favorites','view_history'):db.execute('CREATE TABLE '+table+'(site TEXT,post_id INTEGER)')
            for table in ('account_mirror','sync_operations','downloads'):db.execute('CREATE TABLE '+table+'(id INTEGER)')
            for id in ids[:count]:
                db.execute("INSERT INTO local_favorites VALUES('yandere',?)",(id,));db.execute("INSERT INTO view_history VALUES('yandere',?)",(id,))
        return path,ids
    def test_success_and_failure_retry_have_different_exact_records(self):
        for mode,count in [('success',2),('failure',1)]:
            with self.subTest(mode=mode),tempfile.TemporaryDirectory() as name:
                root=Path(name);self.fixture(root,count);self.assertTrue(audit(root,'viewer-navigation-write-'+mode)['passed'])
    def test_unvisited_third_history_or_wrong_site_is_rejected(self):
        for mutation in ["INSERT INTO view_history VALUES('yandere',1270233)","UPDATE local_favorites SET site='konachan'","INSERT INTO local_favorites SELECT * FROM local_favorites LIMIT 1"]:
            with self.subTest(sql=mutation),tempfile.TemporaryDirectory() as name:
                root=Path(name);path,_=self.fixture(root,2)
                with closing(sqlite3.connect(path)) as db,db:db.execute(mutation)
                with self.assertRaisesRegex(ValueError,'wrong_write_or_history'):audit(root,'viewer-navigation-write-success')
    def test_unrelated_download_write_is_rejected(self):
        with tempfile.TemporaryDirectory() as name:
            root=Path(name);path,_=self.fixture(root,2)
            with closing(sqlite3.connect(path)) as db,db:db.execute('INSERT INTO downloads VALUES(1)')
            with self.assertRaisesRegex(ValueError,'unrelated_write'):audit(root,'viewer-navigation-write-success')
if __name__=='__main__':unittest.main()
