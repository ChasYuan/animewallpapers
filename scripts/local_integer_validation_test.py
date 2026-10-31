"""大整数验收须核对v1数字、跨站邻接身份和取消后仍保留的元数据。"""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from measure_local_integer import APP,A,B,MAXIMUM,audit

class LocalIntegerAuditTests(unittest.TestCase):
    def setUp(self):
        temp=tempfile.TemporaryDirectory(prefix='animewallpaper-local-integer-');self.addCleanup(temp.cleanup)
        self.output=Path(temp.name);root=self.output/'data'/APP;folder=root/'collection-exports';folder.mkdir(parents=True)
        def item(site,id):return {'site':site,'postId':id,'width':100,'height':200,'uploader':'test','contentRating':'safe','aggregateScore':-9223372036854775808 if id==MAXIMUM else 5,'tags':[]}
        original=[item('yandere',id) for id in [A,B,MAXIMUM,*range(1,24)]]+[item('konachan',A)]
        remaining=[item('yandere',id) for id in range(2,24)]+[item('konachan',A)]
        self.original=folder/'original.json';self.after=folder/'after.json';self.restart=folder/'restart.json'
        for path,items in [(self.original,original),(self.after,remaining),(self.restart,remaining)]:
            path.write_text(json.dumps({'format':'anime-wallpaper.local-favorites','version':1,'items':items}));path.chmod(0o600)
        self.database=root/'wallpaper.sqlite3'
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('CREATE TABLE posts(site TEXT,post_id INTEGER,aggregate_score INTEGER)');db.execute('CREATE TABLE local_favorites(site TEXT,post_id INTEGER)')
            db.executemany('INSERT INTO posts VALUES(?,?,?)',[(row['site'],row['postId'],row['aggregateScore']) for row in original])
            db.executemany('INSERT INTO local_favorites VALUES(?,?)',[(row['site'],row['postId']) for row in remaining])
            for table in ('account_mirror','sync_operations','downloads','view_history'):db.execute('CREATE TABLE '+table+'(id INTEGER)')

    def test_exact_numeric_v1_range_and_cross_site_remaining_records_pass(self):
        self.assertTrue(audit(self.output)['passed'])
    def test_stringifying_v1_integer_is_rejected(self):
        value=json.loads(self.original.read_text());value['items'][0]['postId']=str(A);self.original.write_text(json.dumps(value))
        with self.assertRaises(ValueError):audit(self.output)
    def test_wrong_neighbor_and_removed_metadata_are_rejected(self):
        with closing(sqlite3.connect(self.database)) as db,db:db.execute('UPDATE local_favorites SET post_id=? WHERE site=?',(B,'konachan'))
        with self.assertRaises(ValueError):audit(self.output)
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('UPDATE local_favorites SET post_id=? WHERE site=?',(A,'konachan'));db.execute('DELETE FROM posts WHERE post_id=?',(MAXIMUM,))
        with self.assertRaises(ValueError):audit(self.output)

if __name__=='__main__':unittest.main()
