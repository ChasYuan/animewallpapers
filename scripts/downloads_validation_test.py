"""重试回执审计须拒绝错误路径、第三条记录与损坏正文，不能误报闭环通过。"""
import hashlib
import os
import json
import shutil
from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

from measure_downloads import audit_retry, audit_directory, audit_permission_failure, audit_external_backup, isolated_missing_external_source, isolated_readonly_directory, run
from recovery_profile_validation import audit_recovery_profiles
from measure_download_open import audit as audit_open, matches_batch_viewer


class SystemOpenAuditTests(unittest.TestCase):
    def test_viewer_ownership_requires_gwenview_and_exact_batch_marker_or_file(self):
        output=Path('/tmp/animewallpaper-open-owned');target=output/'image.png'
        self.assertTrue(matches_batch_viewer(Path('/usr/bin/gwenview'),[str(target).encode()],[],output,target))
        self.assertTrue(matches_batch_viewer(Path('/usr/bin/gwenview'),[],[b'XDG_DATA_HOME='+str(output/'data').encode()],output,target))
        for executable,arguments,environment in [
            ('/usr/bin/other-app',[str(target).encode()],[]),
            ('/usr/bin/gwenview',[b'/user/daily/image.png'],[]),
            ('/usr/bin/gwenview',[str(target).encode()+b'.other'],[]),
            ('/usr/bin/gwenview',[],[b'XDG_DATA_HOME='+str(output/'data-other').encode()]),
        ]:
            self.assertFalse(matches_batch_viewer(Path(executable),arguments,environment,output,target))

    def test_open_audit_rejects_wrong_binding_extra_file_and_symlink_without_cleanup(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-open-audit-') as temporary:
            data=Path(temporary);directory=data/'saved-previews';directory.mkdir()
            fixtures=[('jpeg','preview',1,'jpg',b'bounded-jpeg',32,24),('png','original',2,'png',b'bounded-png',32,24)]
            database=data/'wallpaper.sqlite3'
            with closing(sqlite3.connect(database)) as connection,connection:
                connection.execute('CREATE TABLE downloads(task_id INTEGER PRIMARY KEY,site TEXT,post_id INTEGER,variant TEXT,destination TEXT,format TEXT,state TEXT,needs_verification INTEGER,sha256 TEXT,committed_bytes INTEGER,expected_bytes INTEGER,width INTEGER,height INTEGER,revision INTEGER)')
                for index,(image_format,variant,post,extension,body,width,height) in enumerate(fixtures,1):
                    target=directory/f'yandere-{post}-{variant}.{extension}';target.write_bytes(body)
                    connection.execute('INSERT INTO downloads VALUES(?,?,?,?,?,?,?,0,?,?,?,?,?,2)',(index,'yandere',post,variant,str(target),image_format,'completed',hashlib.sha256(body).hexdigest(),len(body),len(body),width,height))
            self.assertTrue(audit_open(data,fixtures)['files_unchanged'])
            with closing(sqlite3.connect(database)) as connection,connection:
                connection.execute("UPDATE downloads SET destination='/foreign/image.png' WHERE task_id=2")
            with self.assertRaises(ValueError):audit_open(data,fixtures)
            target=directory/'yandere-2-original.png'
            with closing(sqlite3.connect(database)) as connection,connection:
                connection.execute('UPDATE downloads SET destination=? WHERE task_id=2',(str(target),))
            extra=directory/'.download-task-2.part';extra.write_bytes(b'preserve')
            with self.assertRaises(ValueError):audit_open(data,fixtures)
            self.assertEqual(extra.read_bytes(),b'preserve');extra.unlink()
            original=data/'original.png';target.rename(original);target.symlink_to(original)
            with self.assertRaises(ValueError):audit_open(data,fixtures)
            self.assertEqual(original.read_bytes(),fixtures[1][4])


class RetryAuditTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="animewallpaper-retry-audit-")
        self.addCleanup(self.temporary.cleanup)
        self.output = Path(self.temporary.name)
        self.root = self.output / "data" / "test-app"
        self.directory = self.root / "saved-previews"
        self.directory.mkdir(parents=True)
        self.file = self.directory / "yandere-12-preview.jpg"
        self.body = b"synthetic bounded audit body"
        self.file.write_bytes(self.body)
        self.database = self.root / "wallpaper.sqlite3"
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("CREATE TABLE downloads(task_id INTEGER PRIMARY KEY, site TEXT,post_id INTEGER,variant TEXT,destination TEXT,state TEXT,expected_bytes INTEGER,committed_bytes INTEGER,sha256 TEXT,needs_verification INTEGER)")
            for task_id in (1, 2):
                connection.execute("INSERT INTO downloads VALUES(?, 'yandere',12,'preview',?,'completed',?,?,?,0)", (task_id,str(self.file),len(self.body),len(self.body),hashlib.sha256(self.body).hexdigest()))

    def recovery_fixture(self):
        original=self.file.with_name('yandere-12-sample.jpg');self.file.rename(original)
        tables={'localFavorites':'local_favorites','searchHistory':'search_history','viewHistory':'view_history','savedSearches':'saved_searches','mirrorRecords':'account_mirror','syncRecords':'sync_operations'}
        with closing(sqlite3.connect(self.database)) as db,db:
            db.execute('DELETE FROM downloads WHERE task_id=2');db.execute("UPDATE downloads SET variant='sample',destination=?",(str(original),))
            for name in tables.values():db.execute('CREATE TABLE '+name+'(id INTEGER)')
            db.execute('CREATE TABLE download_directory_permission(id INTEGER)');db.execute('CREATE TABLE account_read_sessions(remote_user_id INTEGER)')
        snapshot=self.root/'database-snapshots/snapshot-1-1';snapshot.mkdir(parents=True);shutil.copyfile(self.database,snapshot/'database.sqlite3')
        digest=hashlib.sha256((snapshot/'database.sqlite3').read_bytes()).hexdigest();(snapshot/'receipt.json').write_text(json.dumps({'sha256':digest}))
        outer=self.root/'recovery-profiles/recovered-1-1';copied=outer/'data/test-app';images=copied/'saved-previews';images.mkdir(parents=True)
        for path in (outer,outer/'data',outer/'cache',outer/'config',copied,images):path.mkdir(exist_ok=True);path.chmod(0o700)
        image=images/original.name;image.write_bytes(self.body);image.chmod(0o600)
        database=copied/'wallpaper.sqlite3';shutil.copyfile(self.database,database)
        with closing(sqlite3.connect(database)) as db,db:db.execute('UPDATE downloads SET destination=?,needs_verification=1',(str(image),))
        database.chmod(0o600)
        manifest={'id':outer.name,'appIdentifier':'test-app','sourceId':'snapshot-1-1','sourceSha256':digest,'databaseBytes':database.stat().st_size,'databaseSha256':hashlib.sha256(database.read_bytes()).hexdigest(),'restoredCount':1,'omittedCount':0,'imageBytes':len(self.body),'sessionsRevoked':True,'workPaused':True,'summary':{**{key:0 for key in tables},'downloadRecords':1}}
        receipt=outer/'receipt.json';receipt.write_text(json.dumps(manifest));receipt.chmod(0o600)
        return outer,database,image

    def test_recovery_copy_audit_keeps_creation_hash_and_checks_independent_image_and_source(self):
        outer,_,image=self.recovery_fixture()
        self.assertTrue(audit_recovery_profiles(self.output)['passed'])
        image.write_bytes(b'corrupt')
        with self.assertRaises(ValueError):audit_recovery_profiles(self.output)
        self.assertEqual(image.read_bytes(),b'corrupt');image.write_bytes(self.body)
        if hasattr(os,'link'):
            image.unlink();os.link(self.root/'saved-previews'/image.name,image)
            with self.assertRaises(ValueError):audit_recovery_profiles(self.output)
            self.assertTrue(outer.exists())

    def test_recovery_opened_audit_requires_both_actual_child_receipts(self):
        outer,database,_=self.recovery_fixture();(outer/'activation.receipt').write_text('synthetic-activation')
        child={'passed':True,'stage':'recovery-profile-opened-complete','connection':'recovered-profile-actual-application-startup'}
        (outer/'launch-smoke.log').write_text('M0_SMOKE '+json.dumps(child)+'\n')
        with self.assertRaises(OSError):audit_recovery_profiles(self.output,opened=True)
        second=outer/'relaunch-smoke.log';second.write_text('M0_SMOKE '+json.dumps({**child,'passed':False})+'\n')
        with self.assertRaises(ValueError):audit_recovery_profiles(self.output,opened=True)
        second.write_text('M0_SMOKE '+json.dumps(child)+'\n')
        self.assertTrue(audit_recovery_profiles(self.output,opened=True)['application_opened_twice'])
        # 实际WAL事务仍由一个连接持有，审计只读逻辑数据库，不删除业务侧文件。
        with closing(sqlite3.connect(database)) as db,db:
            db.execute('PRAGMA journal_mode=WAL');db.execute('INSERT INTO search_history VALUES (1)');db.commit()
            result=audit_recovery_profiles(self.output,opened=True)
            self.assertIn('wallpaper.sqlite3-wal',result['current_sqlite_files'])
            self.assertTrue(database.with_name('wallpaper.sqlite3-wal').exists())

    def test_verified_pair_is_accepted_but_wrong_variant_or_third_record_is_not(self):
        self.assertTrue(audit_retry(self.output, "preview")["passed"])
        with self.assertRaises(ValueError):
            audit_retry(self.output, "sample")
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("INSERT INTO downloads SELECT 3,site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification FROM downloads WHERE task_id=1")
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")

    def test_free_database_path_is_never_read_and_unknown_receipt_is_rejected(self):
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("UPDATE downloads SET destination='/outside/private.jpg'")
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("UPDATE downloads SET destination=?,needs_verification=1", (str(self.file),))
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")
        self.assertEqual(self.file.read_bytes(), self.body)

    def test_corrupt_or_symlinked_file_and_pending_partial_are_rejected_without_cleanup(self):
        self.file.write_bytes(bytes(len(self.body)))
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")
        self.file.unlink()
        outside = self.output / "preserved-body"
        outside.write_bytes(self.body)
        self.file.symlink_to(outside)
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")
        self.file.unlink()
        self.file.write_bytes(self.body)
        partial = self.directory / ".download-task-2.part"
        partial.write_bytes(b"preserve")
        with self.assertRaises(ValueError):
            audit_retry(self.output, "preview")
        self.assertEqual(outside.read_bytes(), self.body)
        self.assertEqual(partial.read_bytes(), b"preserve")

    def test_invalid_retry_setup_is_rejected_before_desktop_or_process_access(self):
        for options in ({"external_backup":True}, {"external_backup":True,"directory_mode":True,"directory_permissions":True}, {"directory_permissions":True}, {"directory_permissions":True,"directory_mode":True,"remember_directory":True}, {"remember_directory":True}, {"retry": True}, {"retry": True,"recovery_faults": True,"directory_mode": True}, {"post_id":12}, {"jpeg": True,"post_id":0}, {"original":True,"jpeg":True}):
            with self.assertRaises(ValueError):
                run(Path("/missing"), self.output, **options)
        with self.assertRaises(ValueError):
            run(Path('/missing'),self.output,original_format='png')

    def test_directory_audit_rejects_leftover_permission_without_touching_files(self):
        selected = self.output / 'data' / 'directory-selection-smoke'
        selected.mkdir()
        file = selected / 'yandere-12-sample.jpg'
        file.write_bytes(self.body)
        self.file.unlink()
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("DELETE FROM downloads WHERE task_id=2")
            connection.execute("UPDATE downloads SET variant='sample',destination=? WHERE task_id=1", (str(file),))
            connection.execute('CREATE TABLE download_directory_permission(singleton INTEGER PRIMARY KEY,identity TEXT)')
        self.assertTrue(audit_directory(self.output, True)['passed'])
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("INSERT INTO download_directory_permission VALUES(1,'stale-permission')")
        with self.assertRaisesRegex(ValueError, 'unexpected_persisted_directory'):
            audit_directory(self.output, True)
        self.assertEqual(file.read_bytes(), self.body)

    def test_readonly_fixture_restores_permissions_on_exception_and_refuses_existing_directories(self):
        selected = self.output/'data'/'directory-selection-smoke'
        with self.assertRaisesRegex(RuntimeError, 'simulated_process_failure'):
            with isolated_readonly_directory(self.output, True):
                self.assertEqual(selected.stat().st_mode & 0o777, 0o555)
                raise RuntimeError('simulated_process_failure')
        self.assertNotEqual(selected.stat().st_mode & 0o777, 0o555)
        self.assertEqual((selected/'user-sentinel').read_bytes(), b'animewallpaper-permission-keep')
        with self.assertRaises(FileExistsError):
            with isolated_readonly_directory(self.output, True):
                self.fail('existing_directory_was_modified')

    def test_permission_failure_audit_rejects_success_missing_reason_and_partial_files(self):
        with isolated_readonly_directory(self.output,True) as original_mode:
            pass
        selected=self.output/'data'/'directory-selection-smoke'
        with closing(sqlite3.connect(self.database)) as connection,connection:
            connection.execute('ALTER TABLE downloads ADD COLUMN error_code TEXT')
            connection.execute('DELETE FROM downloads WHERE task_id=2')
            connection.execute("UPDATE downloads SET variant='sample',destination=?,state='paused',committed_bytes=0,needs_verification=1,error_code='download_permission'",(str(selected/'yandere-12-sample.jpg'),))
        self.assertTrue(audit_permission_failure(self.output,original_mode)['passed'])
        with closing(sqlite3.connect(self.database)) as connection,connection:
            connection.execute("UPDATE downloads SET error_code='download_file'")
        with self.assertRaises(ValueError): audit_permission_failure(self.output,original_mode)
        with closing(sqlite3.connect(self.database)) as connection,connection:
            connection.execute("UPDATE downloads SET error_code='download_permission'")
        (selected/'.download-task-1.part').write_bytes(b'keep-evidence')
        with self.assertRaises(ValueError): audit_permission_failure(self.output,original_mode)
        self.assertEqual((selected/'.download-task-1.part').read_bytes(),b'keep-evidence')

    def test_missing_source_fixture_restores_after_exception_and_refuses_overwrite(self):
        selected=self.output/'data'/'directory-selection-smoke';selected.mkdir()
        source=selected/'yandere-12-sample.jpg';source.write_bytes(self.body)
        with self.assertRaisesRegex(RuntimeError,'process-failed'):
            with isolated_missing_external_source(self.output,True):
                self.assertFalse(source.exists())
                self.assertEqual((selected/'.external-source-preserved').read_bytes(),self.body)
                raise RuntimeError('process-failed')
        self.assertEqual(source.read_bytes(),self.body)
        self.assertEqual(source.stat().st_nlink,1)
        with self.assertRaises(FileExistsError):
            with isolated_missing_external_source(self.output,True):
                source.write_bytes(b'new-occupant')
        self.assertEqual(source.read_bytes(),b'new-occupant')
        self.assertEqual((selected/'.external-source-preserved').read_bytes(),self.body)

    def test_external_backup_audit_rejects_wrong_scope_corruption_and_unpublished_residue(self):
        selected=self.output/'data'/'directory-selection-smoke';selected.mkdir()
        source=selected/'yandere-12-sample.jpg';self.file.rename(source)
        digest=hashlib.sha256(self.body).hexdigest()
        identity=json.dumps({'path':str(selected),'device':selected.stat().st_dev,'inode':selected.stat().st_ino})
        with closing(sqlite3.connect(self.database)) as connection,connection:
            connection.execute('ALTER TABLE downloads ADD COLUMN width INTEGER DEFAULT 32')
            connection.execute('ALTER TABLE downloads ADD COLUMN height INTEGER DEFAULT 24')
            connection.execute('ALTER TABLE downloads ADD COLUMN error_code TEXT')
            connection.execute('CREATE TABLE download_directory_permission(singleton INTEGER PRIMARY KEY,identity TEXT)')
            connection.execute('INSERT INTO download_directory_permission VALUES(1,?)',(identity,))
            connection.execute('DELETE FROM downloads WHERE task_id=2')
            connection.execute("UPDATE downloads SET variant='sample',destination=?",(str(source),))
            connection.execute('PRAGMA user_version=18')
        snapshots=self.root/'database-snapshots';snapshots.mkdir()
        folders=[]
        for index in (1,2):
            snapshot_id=f'snapshot-1792000000000-{index}'
            folder=snapshots/snapshot_id;folder.mkdir();folders.append(folder)
            database=folder/'database.sqlite3';shutil.copyfile(self.database,database)
            sha=hashlib.sha256(database.read_bytes()).hexdigest()
            (folder/'receipt.json').write_text(json.dumps({'formatVersion':1,'id':snapshot_id,'createdAt':index,'schemaVersion':18,'bytes':database.stat().st_size,'sha256':sha}))
            if index==1:
                backup=folder/'preview-backup';backup.mkdir()
                (backup/'task-1.jpg').write_bytes(self.body)
                (backup/'receipt.json').write_text(json.dumps({'formatVersion':1,'id':snapshot_id,'databaseSha256':sha,'omittedCount':0,'entries':[{'taskId':1,'bytes':len(self.body),'sha256':digest,'width':32,'height':24}]}))
        with closing(sqlite3.connect(self.database)) as connection,connection:
            connection.execute("UPDATE downloads SET state='paused',error_code='file_missing',committed_bytes=0")
            connection.execute('DELETE FROM download_directory_permission')
        self.assertTrue(audit_external_backup(self.output)['passed'])
        archive=folders[0]/'preview-backup'/'task-1.jpg'
        archive.write_bytes(b'corrupt')
        with self.assertRaises(ValueError): audit_external_backup(self.output)
        self.assertEqual(archive.read_bytes(),b'corrupt')
        archive.write_bytes(self.body)
        residue=folders[1]/'preview-backup';residue.mkdir()
        with self.assertRaises(ValueError): audit_external_backup(self.output)
        self.assertTrue(residue.exists())

    def test_png_pair_requires_explicit_record_format_and_correct_extension(self):
        png = self.directory/'yandere-12-original.png'
        self.file.rename(png)
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("ALTER TABLE downloads ADD COLUMN format TEXT NOT NULL DEFAULT 'jpeg'")
            connection.execute("UPDATE downloads SET variant='original',format='png',destination=?",(str(png),))
        self.assertTrue(audit_retry(self.output,'original','png')['passed'])
        with self.assertRaises(ValueError): audit_retry(self.output,'original','jpeg')
        with closing(sqlite3.connect(self.database)) as connection, connection:
            connection.execute("UPDATE downloads SET format='jpeg'")
        with self.assertRaises(ValueError): audit_retry(self.output,'original','png')


if __name__ == "__main__":
    unittest.main()
