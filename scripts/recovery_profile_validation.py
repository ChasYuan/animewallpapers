"""仅审计本批独立XDG的持久恢复副本，不接受数据库给出的自由路径。"""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3


def inside(path,root):
    if not path.resolve(strict=True).is_relative_to(root.resolve(strict=True)) or any(parent.is_symlink() for parent in [path,*path.parents] if parent.is_relative_to(root)):
        raise ValueError('linked_profile_fixture')
    return path


def audit_recovery_profiles(output,opened=False):
    root=output.resolve()/'data'
    databases=list(root.glob('*/wallpaper.sqlite3'))
    if len(databases)!=1: raise ValueError('unexpected_profile_database')
    source=inside(databases[0],root);app=source.parent.name
    folders=list((source.parent/'recovery-profiles').iterdir())
    if len(folders)!=1: raise ValueError('unexpected_profile_count')
    outer=inside(folders[0],root)
    if not re.fullmatch(r'recovered-\d{1,16}-\d{1,20}',outer.name): raise ValueError('invalid_profile_identity')
    manifest=json.loads(inside(outer/'receipt.json',root).read_text())
    if manifest['id']!=outer.name or manifest['appIdentifier']!=app or not re.fullmatch(r'snapshot-\d{1,16}-\d{1,20}',manifest['sourceId']) or manifest['restoredCount']!=1 or manifest['omittedCount']!=0 or manifest['sessionsRevoked'] is not True or manifest['workPaused'] is not True:
        raise ValueError('invalid_profile_manifest')
    copied=inside(outer/'data'/app/'wallpaper.sqlite3',root)
    if not 0<copied.stat().st_size<=64*1024*1024 or not opened and (copied.stat().st_size!=manifest['databaseBytes'] or hashlib.sha256(copied.read_bytes()).hexdigest()!=manifest['databaseSha256']):
        raise ValueError('changed_profile_database')
    snapshot=inside(source.parent/'database-snapshots'/manifest['sourceId']/'database.sqlite3',root)
    receipt=json.loads(inside(snapshot.parent/'receipt.json',root).read_text())
    if hashlib.sha256(snapshot.read_bytes()).hexdigest()!=manifest['sourceSha256'] or receipt['sha256']!=manifest['sourceSha256']:
        raise ValueError('changed_source_snapshot')
    def database(path):
        connection=sqlite3.connect(path.as_uri()+'?mode=ro',uri=True)
        if connection.execute('PRAGMA quick_check').fetchone()!=('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall():
            connection.close();raise ValueError('invalid_profile_integrity')
        return connection
    with closing(database(source)) as original,closing(database(copied)) as restored:
        rows=original.execute('SELECT task_id,site,post_id,variant,destination,state,expected_bytes,sha256 FROM downloads').fetchall()
        copies=restored.execute('SELECT task_id,site,post_id,variant,destination,state,expected_bytes,sha256 FROM downloads').fetchall()
        if len(rows)!=1 or len(copies)!=1: raise ValueError('unexpected_profile_tasks')
        row,copy=rows[0],copies[0]
        if row[:4]!=copy[:4] or row[5:]!=copy[5:] or row[1]!='yandere' or row[3]!='sample' or row[5]!='completed' or not 0<row[6]<=8*1024*1024:
            raise ValueError('changed_profile_task')
        filename=f'yandere-{row[2]}-sample.jpg'
        original_image=inside(source.parent/'saved-previews'/filename,root)
        copy_image=inside(copied.parent/'saved-previews'/filename,root)
        if row[4]!=str(original_image) or copy[4]!=str(copy_image) or original_image.stat().st_size!=row[6] or copy_image.stat().st_size!=row[6] or hashlib.sha256(original_image.read_bytes()).hexdigest()!=row[7] or hashlib.sha256(copy_image.read_bytes()).hexdigest()!=row[7] or manifest['imageBytes']!=row[6]:
            raise ValueError('invalid_profile_image')
        if (original_image.stat().st_dev,original_image.stat().st_ino)==(copy_image.stat().st_dev,copy_image.stat().st_ino) or copy_image.stat().st_nlink!=1:
            raise ValueError('profile_image_not_independent')
        summary={'localFavorites':'local_favorites','searchHistory':'search_history','viewHistory':'view_history','savedSearches':'saved_searches','mirrorRecords':'account_mirror','syncRecords':'sync_operations','downloadRecords':'downloads'}
        counts={key:restored.execute('SELECT count(*) FROM '+table).fetchone()[0] for key,table in summary.items()}
        if any(counts[key] < manifest['summary'][key] for key in counts) or not opened and counts!=manifest['summary'] or restored.execute('SELECT count(*) FROM download_directory_permission').fetchone()!=(0,): raise ValueError('invalid_profile_business_state')
        if restored.execute('SELECT count(*) FROM account_read_sessions WHERE remote_user_id IS NOT NULL').fetchone()!=(0,) or restored.execute("SELECT count(*) FROM downloads WHERE state IN ('pending','transferring')").fetchone()!=(0,): raise ValueError('active_profile_work')
    sidecars=list(copied.parent.glob('wallpaper.sqlite3-*'))
    if list(outer.glob('*.pending')) or not opened and sidecars: raise ValueError('profile_temporary_residue')
    for path in sidecars:
        inside(path,root)
        if path.name not in ('wallpaper.sqlite3-wal','wallpaper.sqlite3-shm') or not path.is_file() or path.stat().st_size>64*1024*1024: raise ValueError('invalid_runtime_sqlite_sidecar')
    if os.name=='posix':
        if any((path.stat().st_mode & 0o777)!=0o700 for path in [outer,outer/'data',outer/'cache',outer/'config',copied.parent,copy_image.parent]) or any((path.stat().st_mode & 0o777)!=0o600 for path in [copied,copy_image,outer/'receipt.json']): raise ValueError('profile_permissions')
    if opened:
        inside(outer/'activation.receipt',root)
        for name in ('launch-smoke.log','relaunch-smoke.log'):
            lines=inside(outer/name,root).read_text().splitlines()
            reports=[json.loads(line.removeprefix('M0_SMOKE ')) for line in lines if line.startswith('M0_SMOKE ')]
            if len(reports)!=1 or reports[0].get('passed') is not True or reports[0].get('stage')!='recovery-profile-opened-complete' or reports[0].get('connection')!='recovered-profile-actual-application-startup': raise ValueError('unconfirmed_profile_application_startup')
    sqlite_files={path.name:{'bytes':path.stat().st_size,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()} for path in [copied,*sidecars]}
    return {'passed':True,'source_snapshot_sha256':manifest['sourceSha256'],'creation_database_sha256':manifest['databaseSha256'],'current_sqlite_files':sqlite_files,'image_sha256':row[7],'image_bytes':row[6],'summary':counts,'original_image_preserved':True,'independent_image_copy':True,'source_snapshot_preserved':True,'sessions_and_permissions_revoked':True,'no_unfinished_active_downloads':True,'private_permissions':os.name=='posix','temporary_residue':0,'application_opened_twice':opened,'sqlite_wal_preserved':True,'sqlite_file_hash_scope':'Individual file hashes after logical SQLite integrity checks; after application use WAL/SHM remain database state and are not deleted or presented as a single-file backup.'}
