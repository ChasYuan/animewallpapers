"""保存搜索大整数验证工具只接收本批固定夹具，拒绝舍入与额外业务写入。"""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
from measure_saved_integer import BASE,prepare_fixture,audit,run
from measure_downloads import DOWNLOAD_MARKERS

class SavedIntegerTests(unittest.TestCase):
    def setUp(self):
        temporary=tempfile.TemporaryDirectory();self.addCleanup(temporary.cleanup)
        self.root=Path(temporary.name);self.database=self.root/'fixture.sqlite3'
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('PRAGMA user_version=19')
            db.execute('CREATE TABLE saved_searches(search_id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT,spec TEXT,position INTEGER)')
            db.execute('CREATE TABLE settings(singleton INTEGER PRIMARY KEY,home_search_id INTEGER REFERENCES saved_searches(search_id))')
            db.execute('INSERT INTO settings VALUES(1,NULL)')
            for table in ('downloads','local_favorites','account_mirror','sync_operations','view_history'):db.execute('CREATE TABLE '+table+'(id INTEGER)')
            for i,(name,tag) in enumerate([('甲','tattoo'),('乙','seifuku')]):
                db.execute('INSERT INTO saved_searches(name,spec,position) VALUES(?,?,?)',(name,json.dumps({'tags':[tag]},ensure_ascii=False),i))

    def finish_fixture(self):
        expected=prepare_fixture(self.database)
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('DELETE FROM saved_searches WHERE search_id=?',(BASE+1,))
            db.execute('UPDATE saved_searches SET position=0 WHERE search_id=?',(BASE+2,))
            db.execute('INSERT INTO saved_searches(name,spec,position) VALUES(?,?,1)',('新增',json.dumps({'tags':[]})))
            db.execute('UPDATE settings SET home_search_id=? WHERE singleton=1',(BASE+2,))
        return expected

    def test_large_ids_home_and_original_spec_bytes_pass(self):
        expected=self.finish_fixture();result=audit(self.database,expected)
        self.assertTrue(result['passed']);self.assertEqual(result['ids'],[BASE+2,BASE+3])

    def test_wrong_seed_rejected_before_mutation(self):
        with closing(sqlite3.connect(self.database)) as db,db:db.execute("UPDATE saved_searches SET name='其他' WHERE search_id=1")
        with self.assertRaisesRegex(ValueError,'unexpected_saved_fixture'):prepare_fixture(self.database)
        with closing(sqlite3.connect(self.database)) as db:self.assertEqual(db.execute('SELECT search_id FROM saved_searches ORDER BY search_id').fetchall(),[(1,),(2,)])

    def test_seed_rejects_business_rows_and_symlink(self):
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('INSERT INTO downloads VALUES(1)')
        with self.assertRaisesRegex(ValueError,'unexpected_saved_fixture_business'):prepare_fixture(self.database)
        link=self.root/'link';link.symlink_to(self.database)
        with self.assertRaisesRegex(ValueError,'linked_saved_fixture'):prepare_fixture(link)

    def test_rounding_wrong_home_or_changed_spec_never_pass(self):
        expected=self.finish_fixture()
        for change,restore in [
            ('UPDATE saved_searches SET search_id=9007199254740992 WHERE name=\'乙\'','UPDATE saved_searches SET search_id=9007199254740994 WHERE name=\'乙\''),
            ('UPDATE settings SET home_search_id=NULL','UPDATE settings SET home_search_id=9007199254740994'),
            ('UPDATE saved_searches SET spec=\'{"tags":[]}\' WHERE name=\'乙\'','UPDATE saved_searches SET spec=? WHERE name=\'乙\''),
        ]:
            with closing(sqlite3.connect(self.database)) as db,db:db.execute(change)
            with self.assertRaises(ValueError):audit(self.database,expected)
            with closing(sqlite3.connect(self.database)) as db,db:db.execute(restore,(expected['second_spec'],) if '?' in restore else ())

    def test_unrelated_business_write_is_rejected(self):
        expected=self.finish_fixture()
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('INSERT INTO downloads VALUES(1)')
        with self.assertRaisesRegex(ValueError,'saved_unrelated_business_write'):audit(self.database,expected)

    def test_old_artifact_and_arbitrary_output_never_reach_desktop(self):
        binary=self.root/'program';binary.write_bytes(b'\0'.join(DOWNLOAD_MARKERS))
        with patch('measure_saved_integer.require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError,'saved_integer_artifact_required'):run(binary,self.root/'unused')
            desktop.assert_not_called()
        binary.write_bytes(binary.read_bytes()+b'\0ANIMEWALLPAPER_SAVED_INTEGER_V1')
        with patch('measure_saved_integer.require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError,'new_saved_integer_output_required'):run(binary,self.root/'unused')
            desktop.assert_not_called()
        self.assertFalse((self.root/'unused').exists())

if __name__=='__main__':unittest.main()
