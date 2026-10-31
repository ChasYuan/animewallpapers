"""缩略图验收不得漏掉被改写元数据、跨站身份或意外业务写入。"""
from contextlib import closing
import sqlite3
import tempfile
from pathlib import Path
import unittest
from measure_favorite_previews import audit, APP

class FavoritePreviewValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.output=Path(self.temp.name)
        root=self.output/'data'/APP;root.mkdir(parents=True)
        self.path=root/'wallpaper.sqlite3'
        with closing(sqlite3.connect(self.path)) as db, db:
            db.execute('CREATE TABLE local_favorites(site TEXT,post_id INTEGER)')
            db.execute('CREATE TABLE posts(width INTEGER,height INTEGER,aggregate_score INTEGER,uploader TEXT)')
            for table in ('account_mirror','sync_operations','downloads','view_history'):db.execute('CREATE TABLE '+table+'(value INTEGER)')
            for site,id in [('yandere',id) for id in [1270237,*range(1,26)]]+[('konachan',1270237)]:
                db.execute('INSERT INTO local_favorites VALUES(?,?)',(site,id));db.execute('INSERT INTO posts VALUES(100,200,5,?)',('收藏缩略图夹具',))
    def tearDown(self):self.temp.cleanup()
    def mutate(self,sql):
        with closing(sqlite3.connect(self.path)) as db, db:db.execute(sql)
    def test_complete_fixture(self):self.assertEqual(audit(self.output)['favorites'],27)
    def test_missing_other_site_or_missing_unavailable_post_is_failure(self):
        for condition in ["site='konachan'",'post_id=1']:
            with self.subTest(condition=condition):
                with closing(sqlite3.connect(self.path)) as db, db:
                    db.execute('BEGIN');db.execute('DELETE FROM local_favorites WHERE '+condition)
                    # 提交后让审计独立只读连接观察变更。
                    db.commit()
                with self.assertRaisesRegex(ValueError,'favorites_changed'):audit(self.output)
                if condition=="site='konachan'":
                    with closing(sqlite3.connect(self.path)) as db, db:db.execute("INSERT INTO local_favorites VALUES('konachan',1270237)")
    def test_remote_metadata_overwrite_is_failure(self):
        self.mutate('UPDATE posts SET width=4000 WHERE rowid=1')
        with self.assertRaisesRegex(ValueError,'metadata_changed'):audit(self.output)
    def test_duplicate_favorite_cannot_hide_behind_set_equality(self):
        self.mutate("INSERT INTO local_favorites VALUES('yandere',1270237)")
        with self.assertRaisesRegex(ValueError,'favorites_changed'):audit(self.output)
    def test_unrequested_view_write_is_failure(self):
        self.mutate('INSERT INTO view_history VALUES(1)')
        with self.assertRaisesRegex(ValueError,'business_write'):audit(self.output)
if __name__=='__main__':unittest.main()
