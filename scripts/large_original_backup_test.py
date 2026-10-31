"""较大原JPEG／重复历史备份的独立文件、绑定与私有权限审计。"""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import tempfile
import unittest
from measure_large_original_backup import APP,audit
from measure_large_original_startup import rows, validate_records

class LargeBackupTests(unittest.TestCase):
    def setUp(self):
        temp=tempfile.TemporaryDirectory(prefix='animewallpaper-large-backup-');self.addCleanup(temp.cleanup)
        self.output=Path(temp.name);self.root=self.output/'data'/APP;self.root.mkdir(parents=True)
        self.images=self.root/'saved-previews';self.images.mkdir()
        self.body=b'x'*(8*1024*1024+1);self.digest=hashlib.sha256(self.body).hexdigest()
        self.original=self.images/'yandere-7-original.jpg';self.original.write_bytes(self.body)
        self.database=self.root/'wallpaper.sqlite3'
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('CREATE TABLE downloads(task_id INTEGER,site TEXT,post_id INTEGER,variant TEXT,format TEXT,destination TEXT,state TEXT,expected_bytes INTEGER,committed_bytes INTEGER,sha256 TEXT,width INTEGER,height INTEGER)')
            for id in (1,2):db.execute("INSERT INTO downloads VALUES(?,'yandere',7,'original','jpeg',?,'completed',?,?,?,2400,2000)",(id,str(self.original),len(self.body),len(self.body),self.digest))
            self.tables={'localFavorites':'local_favorites','searchHistory':'search_history','viewHistory':'view_history','savedSearches':'saved_searches','mirrorRecords':'account_mirror','syncRecords':'sync_operations'}
            for table in self.tables.values():db.execute('CREATE TABLE '+table+'(id INTEGER)')
            db.execute('CREATE TABLE download_directory_permission(id INTEGER)');db.execute('CREATE TABLE account_read_sessions(remote_user_id INTEGER)')
        snapshot=self.root/'database-snapshots/snapshot-1-1';snapshot.mkdir(parents=True);shutil.copyfile(self.database,snapshot/'database.sqlite3')
        snapshot_sha=hashlib.sha256((snapshot/'database.sqlite3').read_bytes()).hexdigest();(snapshot/'receipt.json').write_text(json.dumps({'sha256':snapshot_sha}))
        backup=snapshot/'preview-backup';backup.mkdir()
        for id in (1,2):(backup/f'task-{id}.jpg').write_bytes(self.body)
        self.outer=self.root/'recovery-profiles/recovered-1-1';self.copy=self.outer/'data'/APP/'wallpaper.sqlite3'
        image=self.copy.parent/'saved-previews'/self.original.name;image.parent.mkdir(parents=True);image.write_bytes(self.body)
        shutil.copyfile(self.database,self.copy)
        with closing(sqlite3.connect(self.copy)) as db,db:db.execute('UPDATE downloads SET destination=?',(str(image),))
        for directory in (self.outer,self.outer/'data',self.outer/'cache',self.outer/'config',self.copy.parent,image.parent):directory.mkdir(exist_ok=True);directory.chmod(0o700)
        for file in (self.copy,image):file.chmod(0o600)
        self.receipt=self.outer/'receipt.json';self.manifest={'formatVersion':1,'id':self.outer.name,'appIdentifier':APP,'restoredCount':2,'omittedCount':0,'sessionsRevoked':True,'workPaused':True,'sourceId':'snapshot-1-1','sourceSha256':snapshot_sha,'databaseSha256':hashlib.sha256(self.copy.read_bytes()).hexdigest(),'databaseBytes':self.copy.stat().st_size,'imageBytes':len(self.body)*2,'summary':{**{key:0 for key in self.tables},'downloadRecords':2}}
        self.receipt.write_text(json.dumps(self.manifest));self.receipt.chmod(0o600);self.image=image

    def test_duplicate_history_has_one_independent_physical_copy(self):
        result=audit(self.output);self.assertTrue(result['passed']);self.assertEqual(result['physical_images'],1);self.assertEqual(result['logical_bytes'],len(self.body)*2)
    def test_body_binding_and_independence_fail_without_mutating_source(self):
        self.image.write_bytes(b'corrupt')
        with self.assertRaises(ValueError):audit(self.output)
        self.assertEqual(self.original.read_bytes(),self.body)
        self.image.unlink();os.link(self.original,self.image)
        with self.assertRaises(ValueError):audit(self.output)
    def test_snapshot_manifest_and_extra_restore_file_rejected(self):
        self.manifest['restoredCount']=1;self.receipt.write_text(json.dumps(self.manifest))
        with self.assertRaises(ValueError):audit(self.output)
        self.manifest['restoredCount']=2;self.receipt.write_text(json.dumps(self.manifest))
        (self.image.parent/'unknown.jpg').write_bytes(b'keep')
        with self.assertRaises(ValueError):audit(self.output)
        self.assertEqual((self.image.parent/'unknown.jpg').read_bytes(),b'keep')

    def test_startup_audit_rejects_changed_identity_body_and_unverified_success(self):
        with closing(sqlite3.connect(self.copy)) as db,db:
            db.execute('ALTER TABLE downloads ADD COLUMN needs_verification INTEGER DEFAULT 0')
            db.execute('ALTER TABLE downloads ADD COLUMN error_code TEXT')
        expected=rows(self.copy)
        self.assertEqual(len(validate_records(self.copy,expected,True)),2)
        with closing(sqlite3.connect(self.copy)) as db,db:
            db.execute("UPDATE downloads SET state='paused',needs_verification=1,error_code='download_integrity'")
        self.assertEqual(len(validate_records(self.copy,expected,False)),2)
        with self.assertRaises(ValueError):validate_records(self.copy,expected,True)
        with closing(sqlite3.connect(self.copy)) as db,db:db.execute('UPDATE downloads SET post_id=8 WHERE task_id=1')
        with self.assertRaises(ValueError):validate_records(self.copy,expected,False)
        with closing(sqlite3.connect(self.copy)) as db,db:db.execute('UPDATE downloads SET post_id=7 WHERE task_id=1')
        self.image.write_bytes(b'changed')
        with self.assertRaises(ValueError):validate_records(self.copy,expected,False)
        self.assertEqual(self.original.read_bytes(),self.body)

if __name__=='__main__':unittest.main()
