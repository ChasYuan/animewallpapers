"""测试桌面不可访问和非预期响应不能冒充可见验证通过。"""
from contextlib import closing
import subprocess
import json
from pathlib import Path
import tempfile
import unittest
import sqlite3
from unittest.mock import patch

from check_desktop import desktop_state, require_unlocked_desktop
from measure_identity import run as run_identity, valid_sample_routes, valid_sample_receipt, valid_viewer_receipt, security_observation, audit_empty_export, audit_import_data, audit_account_previews, valid_account_preview_live, audit_account_captures
from measure_snapshot_partial import run as run_snapshot_partial, run_write_states


class DesktopTests(unittest.TestCase):
    def test_account_capture_audit_rejects_missing_duplicate_and_free_names(self):
        names=['account-wide-light','account-wide-dark','account-narrow-light','account-narrow-dark']
        for values in [names[:3],[names[0]]*4,[*names[:3],'../private']]:
            with self.assertRaisesRegex(ValueError,'account_capture_names_invalid'):
                audit_account_captures(Path('/unused'),[{'capture':name} for name in values])

    def test_account_capture_audit_rejects_changed_file_before_decoder(self):
        names=['account-wide-light','account-wide-dark','account-narrow-light','account-narrow-dark']
        with tempfile.TemporaryDirectory() as root:
            folder=Path(root)
            rows=[{'capture':name,'width':100,'height':100,'bytes':6,'sha256':'0'*64,'geometry':{}} for name in names]
            (folder/(names[0]+'.png')).write_bytes(b'change')
            with self.assertRaisesRegex(ValueError,'account_capture_changed'):audit_account_captures(folder,rows)
            rows[0]['width']=True
            with self.assertRaisesRegex(ValueError,'account_capture_receipt_invalid'):audit_account_captures(folder,rows)

    def test_real_anonymous_thumbnail_proof_requires_body_and_exactly_one_read(self):
        receipt={'decoded':1,'connection':'synthetic-account-single-safe-real-anonymous-api-cdn','accountPreview':{'networkAttempts':1,'networkBytes':1024,'width':150,'height':120}}
        self.assertTrue(valid_account_preview_live(receipt))
        for key,value in [('networkAttempts',0),('networkAttempts',2),('networkBytes',0),('networkBytes',524289),('width',0),('height',False)]:
            changed={**receipt,'accountPreview':{**receipt['accountPreview'],key:value}}
            self.assertFalse(valid_account_preview_live(changed))
        self.assertFalse(valid_account_preview_live({**receipt,'decoded':0}))

    def test_account_preview_artifact_and_output_are_checked_before_desktop(self):
        output=Path(__file__).resolve().parents[1]/'.tools/runtime/account-previews-guard-unused'
        with tempfile.TemporaryDirectory() as root:
            binary=Path(root)/'candidate'
            for body in (b'',b'ordinary',b'M0_SMOKE_START'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'account_previews_artifact_required'):run_identity(binary,output,'account-previews')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_PREVIEWS_V1 seed_account_preview_smoke')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'account_previews_artifact_required'):run_identity(binary,output,'account-previews-live')
                desktop.assert_not_called()
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_account_previews_output_required'):run_identity(binary,Path(root)/'output','account-previews')
                desktop.assert_not_called()

    def test_account_preview_audit_rejects_changed_vote_metadata_and_business_write(self):
        with tempfile.TemporaryDirectory() as root:
            database=Path(root)/'fixture.sqlite3'
            with closing(sqlite3.connect(database)) as db, db:
                db.execute('CREATE TABLE account_mirror(site TEXT,remote_user_id INTEGER,post_id INTEGER,my_vote INTEGER,favorite INTEGER,needs_verification INTEGER,snapshot TEXT,snapshot_rating TEXT)')
                db.execute('CREATE TABLE posts(site TEXT,post_id INTEGER,width INTEGER,height INTEGER,uploader TEXT,content_rating TEXT,aggregate_score INTEGER)')
                for table in ('sync_operations','downloads','local_favorites'):db.execute('CREATE TABLE '+table+'(id INTEGER)')
                db.executemany('INSERT INTO account_mirror VALUES(?,?,?,?,?,?,?,?)',[('yandere',101,i,3,1,0,json.dumps({'site':'yandere','postId':i,'width':800,'height':600,'uploader':'合成缩略图','contentRating':'safe','aggregateScore':10,'tags':[]}), 'safe') for i in range(973,1001)])
            self.assertTrue(audit_account_previews(database)['passed'])
            for change,restore,error in [
                ('UPDATE account_mirror SET my_vote=2 WHERE post_id=973','UPDATE account_mirror SET my_vote=3 WHERE post_id=973','mirror_changed'),
                ("UPDATE account_mirror SET snapshot=replace(snapshot,'800','801') WHERE post_id=973","UPDATE account_mirror SET snapshot=replace(snapshot,'801','800') WHERE post_id=973",'metadata_changed'),
                ('INSERT INTO local_favorites VALUES(1)','DELETE FROM local_favorites','unexpected_write')]:
                with closing(sqlite3.connect(database)) as db, db:db.execute(change)
                with self.assertRaisesRegex(ValueError,error):audit_account_previews(database)
                with closing(sqlite3.connect(database)) as db, db:db.execute(restore)

    def test_sync_history_rejects_old_artifact_and_unrelated_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-sync-history-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'unused'
            for body in (b'',b'ordinary',b'M0_SMOKE_START',b'M0_SMOKE_START ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1',b'M0_SMOKE_START ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1 ANIMEWALLPAPER_SYNC_HISTORY_SCOPE_MISMATCH_V1 configure_sync_history_smoke',b'M0_SMOKE_START ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1 ANIMEWALLPAPER_SYNC_HISTORY_SCOPE_MISMATCH_V1 ANIMEWALLPAPER_SYNC_INSPECTION_SCOPE_V1 ANIMEWALLPAPER_SYNC_CANCEL_UNKNOWN_V1 ANIMEWALLPAPER_SYNC_PAGE_FOCUS_V1 configure_sync_history_smoke'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'sync_history_artifact_required'):
                        run_identity(binary,output,'account-sync-history')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1 ANIMEWALLPAPER_SYNC_HISTORY_SCOPE_MISMATCH_V1 ANIMEWALLPAPER_SYNC_INSPECTION_SCOPE_V1 ANIMEWALLPAPER_SYNC_CANCEL_UNKNOWN_V1 ANIMEWALLPAPER_SYNC_PAGE_FOCUS_V1 ANIMEWALLPAPER_SYNC_INTEGER_V1 configure_sync_history_smoke')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_sync_history_output_required'):
                    run_identity(binary,output,'account-sync-history')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_import_readback_rejects_old_binary_or_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-import-readback-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_IMPORT_READBACK_V1 import_smoke_control loseReceipt'
            for body in (b'',b'ordinary',markers.replace(b'M0_SMOKE_START ',b''),markers.replace(b' loseReceipt',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'import_readback_artifact_required'):run_identity(binary,output,'import-readback')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_import_readback_output_required'):run_identity(binary,output,'import-readback')
                desktop.assert_not_called()

    def test_import_audit_preserves_exact_metadata_and_normal_startup_search(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-import-audit-') as root:
            database=(Path(root)/'database.sqlite3').resolve()
            with closing(sqlite3.connect(database)) as db, db:
                db.executescript('CREATE TABLE posts(site,post_id,width,height,uploader,content_rating,aggregate_score); CREATE TABLE local_favorites(site,post_id); CREATE TABLE post_tags(site,post_id,tag); CREATE TABLE search_history(spec);')
                for table in ('account_mirror','sync_operations','downloads','download_directory_permission','view_history','saved_searches'):db.execute('CREATE TABLE '+table+'(id)')
                for key in [('konachan',910001),('yandere',910001),('yandere',910002)]:
                    db.execute('INSERT INTO posts VALUES(?,?,?,?,?,?,?)',(*key,1920,1080,'导入回执测试','safe',10))
                    db.execute('INSERT INTO local_favorites VALUES(?,?)',key);db.execute('INSERT INTO post_tags VALUES(?,?,?)',(*key,'import_probe'))
                spec={'site':'yandere','rating':'all','page':1,'limit':24,'tags':[],'excludedTags':[],'width':None,'height':None,'aspectRatio':None,'aggregateScore':None,'sort':'latest','direction':'desc','discovery':{'kind':'latest'}}
                db.execute('INSERT INTO search_history VALUES(?)',(json.dumps(spec),));db.commit()
                self.assertTrue(audit_import_data(database)['startup_search_preserved'])
                db.execute('UPDATE posts SET width=1');db.commit()
                with self.assertRaisesRegex(ValueError,'import_records_changed'):audit_import_data(database)
                db.execute('UPDATE posts SET width=1920');db.execute('INSERT INTO downloads VALUES(1)');db.commit()
                with self.assertRaisesRegex(ValueError,'import_unrelated_records_changed'):audit_import_data(database)
                db.execute('DELETE FROM downloads');db.execute('UPDATE search_history SET spec=?',(json.dumps({**spec,'rating':'safe'}),));db.commit()
                with self.assertRaisesRegex(ValueError,'import_startup_search_changed'):audit_import_data(database)

    def test_export_directory_rejects_old_binary_or_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-export-state-') as root:
            binary = Path(root)/'candidate'; output = Path(root)/'unused'
            markers = b'M0_SMOKE_START ANIMEWALLPAPER_EXPORT_DIRECTORY_STATE_V1 export_directory_smoke_control'
            for body in (b'', b'ordinary', markers.replace(b'M0_SMOKE_START ',b''), markers.replace(b' export_directory_smoke_control',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'export_directory_artifact_required'):
                        run_identity(binary,output,'export-directory-state')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_export_directory_output_required'):
                    run_identity(binary,output,'export-directory-state')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_empty_export_requires_exact_default_file_and_no_external_write(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-export-audit-') as root:
            root=Path(root);folder=root/'collection-exports';folder.mkdir()
            external=root/'export-directory-fixture';external.mkdir()
            path=folder/'local-favorites-v1-test.json'
            valid={'format':'anime-wallpaper.local-favorites','version':1,'items':[]}
            path.write_text(json.dumps(valid));path.chmod(0o600)
            self.assertEqual(audit_empty_export(root)['items'],0)
            second=folder/'local-favorites-v1-second.json';second.write_bytes(path.read_bytes());second.chmod(0o600)
            self.assertEqual(audit_empty_export(root,expected_files=2)['files'],2)
            with self.assertRaises(ValueError):audit_empty_export(root)
            second.unlink()
            for invalid in [{**valid,'version':True},{**valid,'secret':'unexpected'},{**valid,'items':[{}]},[]]:
                path.write_text(json.dumps(invalid))
                with self.assertRaises(ValueError):audit_empty_export(root)
            path.write_text(json.dumps(valid))
            other=external/'keep.txt';other.write_text('keep')
            with self.assertRaises(ValueError):audit_empty_export(root)
            self.assertEqual(other.read_text(),'keep');other.unlink()
            link=folder/'local-favorites-v1-link.json';link.symlink_to(path)
            with self.assertRaises(ValueError):audit_empty_export(root)
            self.assertTrue(path.exists())

    def test_viewer_favorite_rejects_old_artifact_and_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-viewer-favorite-') as root:
            binary = Path(root)/'candidate'; output = Path(root)/'unused'
            markers = b'M0_SMOKE_START ANIMEWALLPAPER_VIEWER_FAVORITE_STATE_V1 rejectWriteReceipt'
            for body in (b'', b'ordinary', markers.replace(b'M0_SMOKE_START ', b''), markers.replace(b' rejectWriteReceipt', b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'viewer_favorite_artifact_required'):
                        run_identity(binary, output, 'viewer-favorite-state')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_viewer_favorite_output_required'):
                    run_identity(binary, output, 'viewer-favorite-state')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_selection_read_rejects_old_artifact_and_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-selection-read-') as root:
            binary = Path(root)/'candidate'; output = Path(root)/'unused'
            markers = b'M0_SMOKE_START ANIMEWALLPAPER_SELECTION_READ_STATES_V1 fail_selection_read_smoke'
            for body in (b'', b'ordinary', markers.replace(b'M0_SMOKE_START ', b''), markers.replace(b' fail_selection_read_smoke', b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'selection_read_artifact_required'):
                        run_identity(binary, output, 'selection-read-states')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_selection_read_output_required'):
                    run_identity(binary, output, 'selection-read-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_security_observation_keeps_browser_and_rust_denial_distinct(self):
        value={'previewResult':'error','protocolDenials':0,'localControl':True,'remoteIpc':'deniedByAcl','settingsDelta':2}
        def receipt(data=value):
            return {'posts':5,'mode':'offline','connection':'actual-loopback-remote-acl-denial-main-positive-control','alert':json.dumps(data)}
        self.assertEqual(security_observation(receipt()),value)
        self.assertEqual(security_observation(receipt({**value,'protocolDenials':1}))['protocolDenials'],1)
        for data in [{**value,'previewResult':'loaded'}, {**value,'remoteIpc':'allowed'}, {**value,'localControl':False},
                     {**value,'protocolDenials':True},{**value,'protocolDenials':9},{**value,'settingsDelta':1},
                     {**value,'untrustedRaw':'discard'}, [], None]:
            with self.assertRaisesRegex(ValueError,'security_observation_invalid'):
                security_observation(receipt(data))
        for invalid in [None,{}, {'alert':'not-json'}, {**receipt(),'posts':4}]:
            with self.assertRaisesRegex(ValueError,'security_observation_invalid'):
                security_observation(invalid)

    def test_remote_security_rejects_old_artifact_and_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-security-boundary-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'security-boundary-unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_REMOTE_IPC_BOUNDARY_V1 start_remote_ipc_probe remote_ipc_probe_state close_remote_ipc_probe security-boundary-preview-protocol-denial security-boundary-same-window-control'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_REMOTE_IPC_BOUNDARY_V1', markers.replace(b' security-boundary-preview-protocol-denial',b''), markers.replace(b' security-boundary-same-window-control',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'security_artifact_required'):
                        run_identity(binary,output,'security-boundary')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_security_output_required'):
                    run_identity(binary,output,'security-boundary')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_grid_return_rejects_old_artifact_and_unrelated_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-grid-return-') as root:
            binary = Path(root)/'candidate'; output = Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_GRID_VIEWER_RETURN_V1', b'ANIMEWALLPAPER_GRID_VIEWER_RETURN_V3',
                         b'M0_SMOKE_START ANIMEWALLPAPER_GRID_VIEWER_RETURN_V2 resize_layout_smoke'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'grid_return_artifact_required'):
                        run_identity(binary, output, 'grid-viewer-return')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_GRID_VIEWER_RETURN_V3 resize_layout_smoke')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_grid_return_output_required'):
                    run_identity(binary, output, 'grid-viewer-return')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_directory_read_rejects_old_binary_or_unsafe_output_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-directory-read-') as root:
            binary = Path(root)/'candidate'; output = Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_DIRECTORY_READ_ORDER_V2'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'directory_read_artifact_required'):
                        run_identity(binary, output, 'directory-read-order')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_DIRECTORY_READ_ORDER_V2 directory_read_smoke_control')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_directory_read_output_required'):
                    run_identity(binary, output, 'directory-read-order')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_history_list_rejects_old_binary_and_outside_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-history-list-') as root:
            binary = Path(root)/'candidate'
            output = Path(root)/'history-list-states-unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_HISTORY_LIST_STATES_V1', b'M0_SMOKE_START ANIMEWALLPAPER_HISTORY_LIST_STATES_V1 ANIMEWALLPAPER_HISTORY_CLEAR_NOTICE_V1 ANIMEWALLPAPER_HISTORY_CLEAR_UNKNOWN_V1 history_list_smoke_control'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'history_list_artifact_required'):
                        run_identity(binary, output, 'history-list-states')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_HISTORY_LIST_STATES_V1 ANIMEWALLPAPER_HISTORY_CLEAR_NOTICE_V1 ANIMEWALLPAPER_HISTORY_CLEAR_UNKNOWN_V1 ANIMEWALLPAPER_LOCAL_PAGE_FOCUS_V1 ANIMEWALLPAPER_HISTORY_CLEAR_FOCUS_V1 history_list_smoke_control')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_history_list_output_required'):
                    run_identity(binary, output, 'history-list-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_partial_backup_runner_rejects_old_artifact_and_outside_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-partial-backup-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'',b'ordinary',b'M0_SMOKE_START'):
                binary.write_bytes(body)
                with patch('measure_snapshot_partial.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'backup_scale_artifact_required'):
                        run_snapshot_partial(binary,output)
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_SNAPSHOT_PARTIAL_V1')
            with patch('measure_snapshot_partial.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_snapshot_partial_output_required'):
                    run_snapshot_partial(binary,output)
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_backup_write_runner_rejects_missing_protocol_and_unrelated_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-backup-write-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'unused'
            for body in (b'',b'ordinary',b'M0_SMOKE_START',b'M0_SMOKE_START ANIMEWALLPAPER_BACKUP_WRITE_STATES_V1'):
                binary.write_bytes(body)
                with patch('measure_snapshot_partial.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'backup_scale_artifact_required'):
                        run_write_states(binary,output)
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_BACKUP_WRITE_STATES_V1 backup_write_smoke_control')
            with patch('measure_snapshot_partial.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_snapshot_write_output_required'):
                    run_write_states(binary,output)
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_saved_release_refuses_old_binary_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-saved-release-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_SAVED_POST_RELEASE_V1'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'saved_release_artifact_required'):
                        run_identity(binary,output,'saved-post-release')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_account_list_rejects_old_binary_and_unsafe_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-account-list-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'account-list-states-unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1', b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 configure_verification_smoke', b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 configure_verification_smoke configure_account_transition_smoke', b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 configure_verification_smoke configure_account_transition_smoke account-transition-status-unknown'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'account_list_artifact_required'):
                        run_identity(binary,output,'account-list-states')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 ANIMEWALLPAPER_ACCOUNT_INITIAL_STATUS_V1 ANIMEWALLPAPER_ACCOUNT_SCOPE_MISMATCH_V1 configure_verification_smoke configure_account_transition_smoke account-transition-status-unknown')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'account_list_artifact_required'):
                    run_identity(binary,output,'account-list-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 ANIMEWALLPAPER_ACCOUNT_INITIAL_STATUS_V1 ANIMEWALLPAPER_ACCOUNT_SCOPE_MISMATCH_V1 ANIMEWALLPAPER_ACCOUNT_SCAN_SEEN_V1 ANIMEWALLPAPER_ACCOUNT_PAGE_READ_TRANSITION_V1 ANIMEWALLPAPER_ACCOUNT_FORM_COMPOSITION_V1 ANIMEWALLPAPER_ACCOUNT_LIST_RESULT_FOCUS_V1 configure_verification_smoke configure_account_transition_smoke account-transition-status-unknown')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_account_list_output_required'):
                    run_identity(binary,output,'account-list-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_favorite_list_old_artifact_rejected_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-favorite-list-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_FAVORITE_LIST_STATES_V1', b'M0_SMOKE_START ANIMEWALLPAPER_FAVORITE_LIST_STATES_V1 ANIMEWALLPAPER_FAVORITE_LIST_MUTATION_V1 ANIMEWALLPAPER_FAVORITE_LIST_UNKNOWN_V1 favorite_mutation_smoke_stats favorite_list_smoke_control'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'favorite_list_artifact_required'):
                        run_identity(binary,output,'favorite-list-states')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_favorite_list_rejects_output_outside_dedicated_runtime(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-favorite-list-') as root:
            binary=Path(root)/'candidate';output=Path(root)/'favorite-list-states-unused'
            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_FAVORITE_LIST_STATES_V1 ANIMEWALLPAPER_FAVORITE_LIST_MUTATION_V1 ANIMEWALLPAPER_FAVORITE_LIST_UNKNOWN_V1 ANIMEWALLPAPER_LOCAL_PAGE_FOCUS_V1 ANIMEWALLPAPER_FAVORITE_FORM_COMPOSITION_V1 ANIMEWALLPAPER_FAVORITE_MUTATION_FOCUS_V1 favorite_mutation_smoke_stats favorite_list_smoke_control')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_favorite_list_output_required'):
                    run_identity(binary,output,'favorite-list-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_query_save_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-query-save-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_QUERY_SAVE_ORDER_V1'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'query_save_artifact_required'):
                        run_identity(binary,output,'query-save-order-success')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_composition_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-composition-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_COMPOSITION_INPUT_V1 ANIMEWALLPAPER_TAG_POPUP_BOUNDS_V1 composition-popup-complete input_smoke_state'
            for body in (b'', b'ordinary', markers.replace(b' ANIMEWALLPAPER_TAG_POPUP_BOUNDS_V1',b''),markers.replace(b' input_smoke_state',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'composition_artifact_required'):
                        run_identity(binary,output,'composition-input')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_composition_output_required'):
                    run_identity(binary,output,'composition-input')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_saved_drafts_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-saved-drafts-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_SAVED_DRAFTS_V1 ANIMEWALLPAPER_SAVED_WRITE_UNKNOWN_V1 ANIMEWALLPAPER_SAVED_FORM_COMPOSITION_V1 ANIMEWALLPAPER_SAVED_RESULT_FOCUS_V1 saved_drafts_smoke_state'
            for body in (b'', b'ordinary', markers.replace(b' ANIMEWALLPAPER_SAVED_WRITE_UNKNOWN_V1',b''),markers.replace(b' saved_drafts_smoke_state',b''),markers.replace(b' ANIMEWALLPAPER_SAVED_FORM_COMPOSITION_V1',b''),markers.replace(b' ANIMEWALLPAPER_SAVED_RESULT_FOCUS_V1',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'saved_drafts_artifact_required'):
                        run_identity(binary,output,'saved-search-drafts')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'dedicated_saved_drafts_output_required'):
                    run_identity(binary,output,'saved-search-drafts')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_download_list_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-download-list-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 download_list_smoke_control', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 download_list_smoke_control', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1 download_list_smoke_control', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1 download_list_smoke_control', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_CAPTURE_V1 download_list_smoke_control', b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_CAPTURE_V1 ANIMEWALLPAPER_DOWNLOAD_LANDING_POLL_V1 download_list_smoke_control'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'download_list_artifact_required'):
                        run_identity(binary,output,'download-list-states')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

            binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1 ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1 ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1 ANIMEWALLPAPER_DOWNLOAD_ITEM_CAPTURE_V1 ANIMEWALLPAPER_DOWNLOAD_LANDING_POLL_V1 ANIMEWALLPAPER_DOWNLOAD_PATH_WHITESPACE_V1 download_list_smoke_control')
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError, 'download_list_artifact_required'):
                    run_identity(binary,output,'download-list-states')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_search_actions_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-search-actions-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_SEARCH_ACTIONS_V1', b'M0_SMOKE_START ANIMEWALLPAPER_SEARCH_ACTIONS_V1 list_smoke_state', b'M0_SMOKE_START ANIMEWALLPAPER_SEARCH_ACTIONS_V1 ANIMEWALLPAPER_MAIN_LIST_FOCUS_V1 list_smoke_state', b'M0_SMOKE_START ANIMEWALLPAPER_SEARCH_ACTIONS_V1 ANIMEWALLPAPER_MAIN_LIST_FOCUS_V1 ANIMEWALLPAPER_MAIN_LIST_PENDING_FOCUS_V1 list_smoke_state', b'M0_SMOKE_START ANIMEWALLPAPER_SEARCH_ACTIONS_V1 ANIMEWALLPAPER_MAIN_LIST_FOCUS_V1 ANIMEWALLPAPER_MAIN_LIST_PENDING_FOCUS_V1 ANIMEWALLPAPER_FILTER_FORM_COMPOSITION_V1 list_smoke_state'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError, 'search_actions_artifact_required'):
                        run_identity(binary,output,'search-actions')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_image_tag_audit_checks_exact_records_and_unrelated_tables(self):
        from measure_identity import audit_image_tag
        with tempfile.TemporaryDirectory(prefix='animewallpaper-tag-audit-') as root:
            output=Path(root);directory=output/'data'/'synthetic';directory.mkdir(parents=True)
            database=directory/'wallpaper.sqlite3'
            with closing(sqlite3.connect(database)) as db, db:
                for table in ('local_favorites','view_history','account_mirror','sync_operations','downloads'):
                    db.execute('CREATE TABLE '+table+' (site TEXT,post_id INTEGER)')
                for table in ('local_favorites','view_history'):
                    db.execute('INSERT INTO '+table+' VALUES (?,?)',('yandere',1270237))
            self.assertTrue(audit_image_tag(output)['passed'])
            with closing(sqlite3.connect(database)) as db, db:
                db.execute('INSERT INTO downloads VALUES (?,?)',('yandere',1270237))
            with self.assertRaisesRegex(ValueError,'image_tag_unexpected_write'):
                audit_image_tag(output)
            with closing(sqlite3.connect(database)) as db, db:
                db.execute('DELETE FROM downloads')
                db.execute('UPDATE view_history SET post_id=1270235')
            with self.assertRaisesRegex(ValueError,'image_tag_unexpected_write'):
                audit_image_tag(output)

    def test_image_tag_artifact_and_output_reject_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-tag-search-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_IMAGE_TAG_SEARCH_V1 ANIMEWALLPAPER_VARIANT_CAPABILITY_V1 list_smoke_state'
            for body in (b'',b'ordinary',markers.replace(b' ANIMEWALLPAPER_IMAGE_TAG_SEARCH_V1',b''),markers.replace(b' ANIMEWALLPAPER_VARIANT_CAPABILITY_V1',b''),markers.replace(b' list_smoke_state',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'image_tag_artifact_required'):
                        run_identity(binary,output,'image-tag-search')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_image_tag_output_required'):
                    run_identity(binary,output,'image-tag-search')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_pagination_artifact_and_output_reject_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-pagination-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_MAIN_PAGE_FOCUS_V1 pagination_fixture'
            for body in (b'',b'ordinary',markers.replace(b' ANIMEWALLPAPER_MAIN_PAGE_FOCUS_V1',b''),markers.replace(b' pagination_fixture',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'pagination_artifact_required'):run_identity(binary,output,'pagination')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_pagination_output_required'):run_identity(binary,output,'pagination')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_viewer_preview_retry_requires_new_artifact_and_dedicated_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-viewer-preview-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_VIEWER_PREVIEW_RETRY_V1 configure_viewer_preview_smoke'
            for body in (b'',b'ordinary',markers.replace(b' ANIMEWALLPAPER_VIEWER_PREVIEW_RETRY_V1',b''),markers.replace(b' configure_viewer_preview_smoke',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'viewer_preview_artifact_required'):run_identity(binary,output,'viewer-preview-retry')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_viewer_preview_output_required'):run_identity(binary,output,'viewer-preview-retry')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_download_submission_requires_new_artifact_and_dedicated_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-download-submission-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            markers=b'M0_SMOKE_START ANIMEWALLPAPER_DOWNLOAD_SUBMISSION_V1 ANIMEWALLPAPER_VIEWER_DOWNLOAD_RECORDS_V1 ANIMEWALLPAPER_VIEWER_PREFERENCE_RETURN_V1 configure_download_submission_smoke'
            for body in (b'',b'ordinary',markers.replace(b' ANIMEWALLPAPER_DOWNLOAD_SUBMISSION_V1',b''),markers.replace(b' ANIMEWALLPAPER_VIEWER_DOWNLOAD_RECORDS_V1',b''),markers.replace(b' ANIMEWALLPAPER_VIEWER_PREFERENCE_RETURN_V1',b''),markers.replace(b' configure_download_submission_smoke',b'')):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaisesRegex(ValueError,'download_submission_artifact_required'):run_identity(binary,output,'download-submission')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())
            binary.write_bytes(markers)
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_download_submission_output_required'):run_identity(binary,output,'download-submission')
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_samples_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-samples-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'',b'ordinary',b'M0_SMOKE_START',b'ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1',b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1',b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1 ANIMEWALLPAPER_ACCOUNT_PAGINATION_V1',b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1 ANIMEWALLPAPER_ACCOUNT_PAGINATION_V2 ANIMEWALLPAPER_ACCOUNT_CONTINUATION_V2 probe_account_pagination'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop:
                    with self.assertRaises(ValueError):run_identity(binary,output,'account-samples')
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_samples_route_audit_rejects_missing_duplicate_or_extra_requests(self):
        expected=[1000,665115,1001,1270384,42,665115,665115,1270384,665115,1270384]
        self.assertTrue(valid_sample_routes(expected))
        for routes in ([],expected[:-1],expected+[42],expected[:2]+[1]+expected[3:],['1000']+expected[1:]):
            self.assertFalse(valid_sample_routes(routes))

    def test_samples_receipt_requires_new_capacity_and_page_limit_scenarios(self):
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':13})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':14})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':15})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':17})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':18})}))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':18})},18))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':20})},20))
        self.assertTrue(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':22})},22))
        self.assertFalse(valid_sample_receipt({'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'writeChecks':0})},18))
        for receipt in (None,{}, {'alert':'not-json'}, {'alert':'[]'}, {'alert':json.dumps({'unvotedChecks':8,'continuousChecks':7})}, {'alert':json.dumps({'unvotedChecks':8,'continuousChecks':9,'extra':True})}):
            self.assertFalse(valid_sample_receipt(receipt))
    def test_account_viewer_old_artifact_rejects_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-account-viewer-') as root:
            binary = Path(root)/'old'; output = Path(root)/'unused'
            for body in (b'', b'ordinary', b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_VIEWER_SELECTION_V1'):
                binary.write_bytes(body)
                with patch('measure_identity.require_unlocked_desktop') as desktop, patch('measure_identity.subprocess.Popen') as launch:
                    with self.assertRaisesRegex(ValueError, 'account_viewer_artifact_required'):
                        run_identity(binary, output, 'account-viewer-selection')
                    desktop.assert_not_called(); launch.assert_not_called()
                    self.assertFalse(output.exists())

    def test_viewer_controlled_receipt_cannot_be_satisfied_by_read_only_or_incomplete_checks(self):
        ordinary={'alert':json.dumps({'scoreChecks':19})}
        controlled={'alert':json.dumps({'viewerWriteChecks':12,'diagnostic':''})}
        self.assertTrue(valid_viewer_receipt(ordinary))
        self.assertTrue(valid_viewer_receipt(controlled,12))
        self.assertFalse(valid_viewer_receipt(ordinary,12))
        self.assertFalse(valid_viewer_receipt(controlled))
        for value in [None,{}, {'alert':'invalid'}, {'alert':'[]'},
            {'alert':json.dumps({'viewerWriteChecks':True,'diagnostic':''})},
            {'alert':json.dumps({'viewerWriteChecks':12,'diagnostic':'failed'})},
            {'alert':json.dumps({'viewerWriteChecks':11,'diagnostic':''})}]:
            self.assertFalse(valid_viewer_receipt(value,12))
        self.assertFalse(valid_viewer_receipt(controlled,True))

    def test_viewer_controlled_checks_refuse_ordinary_binary_before_desktop(self):
        with tempfile.TemporaryDirectory() as root:
            binary=Path(root)/'ordinary';binary.write_bytes(b'M0_SMOKE_START ANIMEWALLPAPER_ACCOUNT_VIEWER_SELECTION_V1 ANIMEWALLPAPER_VIEWER_ACCOUNT_SCORE_V1 ANIMEWALLPAPER_VIEWER_WRITE_AVAILABILITY_V1')
            output=Path(root)/'unused'
            with patch('measure_identity.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'account_viewer_artifact_required'):
                    run_identity(binary,output,'account-viewer-selection',12)
                desktop.assert_not_called()
            self.assertFalse(output.exists())

    def test_locked_and_unlocked_are_distinct(self):
        for output, expected in (("true\n", "locked"), ("false\n", "unlocked")):
            with patch("check_desktop.subprocess.run", return_value=subprocess.CompletedProcess([], 0, output, "")):
                self.assertEqual(desktop_state()["state"], expected)

    def test_unavailable_and_timeout_are_unknown(self):
        for error in (FileNotFoundError(), subprocess.TimeoutExpired([], 5)):
            with patch("check_desktop.subprocess.run", side_effect=error):
                self.assertEqual(desktop_state()["state"], "unknown")

    def test_failure_and_unexpected_response_are_unknown(self):
        for result in (subprocess.CompletedProcess([], 1, "false", ""), subprocess.CompletedProcess([], 0, "unexpected", "")):
            with patch("check_desktop.subprocess.run", return_value=result):
                self.assertEqual(desktop_state()["state"], "unknown")

    def test_visible_measurement_requires_confirmed_unlocked_session(self):
        for state in ("locked", "unknown"):
            with patch("check_desktop.desktop_state", return_value={"state": state}):
                with self.assertRaises(RuntimeError):
                    require_unlocked_desktop()


if __name__ == "__main__":
    unittest.main()
