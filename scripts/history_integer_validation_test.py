"""历史整数验收只接受专属固定夹具，不能把舍入／额外业务写入记作通过。"""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
from measure_history_integer import BASE,prepare_fixture,audit,run
from measure_downloads import DOWNLOAD_MARKERS

class HistoryIntegerTests(unittest.TestCase):
    def setUp(self):
        temporary=tempfile.TemporaryDirectory();self.addCleanup(temporary.cleanup)
        self.root=Path(temporary.name);self.database=self.root/'wallpaper.sqlite3'
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('CREATE TABLE search_history(history_id INTEGER PRIMARY KEY AUTOINCREMENT,spec TEXT)')
            db.execute('CREATE TABLE view_history(history_id INTEGER PRIMARY KEY AUTOINCREMENT,site TEXT,post_id INTEGER,snapshot TEXT)')
            for table in ('posts','local_favorites','account_mirror','sync_operations','downloads','saved_searches'):db.execute('CREATE TABLE '+table+'(id INTEGER)')
            for i in range(1,26):
                db.execute('INSERT INTO search_history(spec) VALUES(?)',(json.dumps({'site':'yandere','tags':[f'history_fixture_{i}']}),))
                post={'site':'yandere','postId':i,'width':100,'height':200,'uploader':'fixture','contentRating':'safe','aggregateScore':5,'tags':[]}
                db.execute('INSERT INTO view_history(site,post_id,snapshot) VALUES(?,?,?)',('yandere',i,json.dumps(post)))

    def test_big_ids_numeric_snapshots_and_exact_views_pass(self):
        expected=prepare_fixture(self.database);result=audit(self.database,expected)
        self.assertTrue(result['passed']);self.assertEqual(result['views'],25)
        self.assertTrue(all(row[0]>BASE for row in expected['views']))

    def test_wrong_fixture_is_rejected_before_updating_other_rows(self):
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('DELETE FROM search_history WHERE history_id=1')
        before=self.database.read_bytes()
        with self.assertRaisesRegex(ValueError,'unexpected_history_fixture'):prepare_fixture(self.database)
        self.assertEqual(before,self.database.read_bytes())

    def test_changed_ids_or_snapshot_bytes_do_not_pass_readback(self):
        expected=prepare_fixture(self.database)
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('UPDATE view_history SET snapshot=? WHERE post_id=?',('{}',BASE))
        with self.assertRaisesRegex(ValueError,'history_records_changed_or_rounded'):audit(self.database,expected)

    def test_extra_business_write_is_rejected(self):
        expected=prepare_fixture(self.database)
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('INSERT INTO downloads VALUES(1)')
        with self.assertRaisesRegex(ValueError,'history_unrelated_business_write'):audit(self.database,expected)

    def test_old_program_or_arbitrary_output_never_reaches_desktop_or_fixture(self):
        binary=self.root/'program';binary.write_bytes(b'\0'.join(DOWNLOAD_MARKERS))
        with patch('measure_history_integer.require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError,'history_integer_artifact_required'):run(binary,self.root/'history-integer-unused')
            desktop.assert_not_called()
        binary.write_bytes(binary.read_bytes()+b'\0ANIMEWALLPAPER_HISTORY_INTEGER_V1')
        with patch('measure_history_integer.require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError,'new_history_integer_output_required'):run(binary,self.root/'history-integer-unused')
            desktop.assert_not_called()
        self.assertFalse((self.root/'history-integer-unused').exists())

if __name__=='__main__':unittest.main()
