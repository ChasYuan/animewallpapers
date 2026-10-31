"""用独立数据目录运行预览保存真实WebView冒烟及重启恢复，不操作日常数据。"""
import argparse
from contextlib import closing, contextmanager
import hashlib
import json
import mmap
import os
from pathlib import Path
import shutil
import re
import signal
import sqlite3
import subprocess
import time
from check_desktop import require_unlocked_desktop

RUNTIME = Path(__file__).resolve().parents[1] / '.tools/runtime'
DOWNLOAD_MARKERS = (b'M0_SMOKE_START', b'get_download_tasks', b'downloads-sample-live')


def require_download_artifact(binary, needs_snapshot=False):
    if not binary.is_file() or not 0 < binary.stat().st_size <= 512 * 1024 * 1024:
        raise ValueError('download_smoke_artifact_required')
    markers = DOWNLOAD_MARKERS + ((b'ANIMEWALLPAPER_SNAPSHOT_BASELINE_V1',) if needs_snapshot else ())
    # debug测试程序可大于300MiB；仅映射扫描，不把整份程序读进Python堆。
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in markers):
            raise ValueError('download_smoke_artifact_required')
        return hashlib.sha256(body).hexdigest()


def audit_directory(output, permission_revoked=False):
    """只读核对本批固定目录；不按数据库中的自由路径打开文件。"""
    root = output.resolve() / "data"
    selected = root / "directory-selection-smoke"
    databases = list(root.glob("*/wallpaper.sqlite3"))
    if len(databases) != 1 or databases[0].is_symlink() or selected.is_symlink():
        raise ValueError("unexpected_directory_fixture")
    with closing(sqlite3.connect(databases[0].as_uri() + "?mode=ro", uri=True)) as connection:
        if connection.execute("PRAGMA quick_check").fetchone() != ("ok",) or connection.execute("PRAGMA foreign_key_check").fetchall():
            raise ValueError("invalid_directory_database")
        tasks = connection.execute("SELECT site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification FROM downloads").fetchall()
        if len(tasks) != 1:
            raise ValueError("unexpected_directory_task_count")
        site, post, variant, destination, state, expected, committed, digest, pending = tasks[0]
        expected_path = selected / f"{site}-{post}-{variant}.jpg"
        if site != "yandere" or variant != "sample" or state != "completed" or pending or destination != str(expected_path) or not 0 < expected <= 8 * 1024 * 1024 or committed != expected:
            raise ValueError("unexpected_directory_task")
        files = list(selected.iterdir())
        if files != [expected_path] or expected_path.is_symlink() or expected_path.stat().st_size != expected:
            raise ValueError("unexpected_directory_file")
        if hashlib.sha256(expected_path.read_bytes()).hexdigest() != digest:
            raise ValueError("invalid_directory_digest")
        if list(root.glob("*/saved-previews/*.jpg")):
            raise ValueError("unexpected_default_save")
        if permission_revoked and connection.execute("SELECT count(*) FROM download_directory_permission").fetchone() != (0,):
            raise ValueError('unexpected_persisted_directory')
    return {"passed": True, "database_integrity": "ok", "task_count": 1, "variant": variant,
            "bytes": expected, "sha256": digest, "state": state, "needs_verification": bool(pending),
            "external_destination_matches": True, "default_directory_untouched": True,
            "temporary_files_remaining": 0}


def audit_retry(output, variant, image_format='jpeg', external_directory=False):
    """只核验本批应用目录与两条既有记录，不按自由路径读取文件。"""
    root = output.resolve() / "data"
    if image_format not in ('jpeg','png') or image_format=='png' and variant!='original':
        raise ValueError("unexpected_retry_format")
    databases = list(root.glob("*/wallpaper.sqlite3"))
    if len(databases) != 1 or databases[0].is_symlink() or databases[0].parent.is_symlink():
        raise ValueError("unexpected_retry_database")
    with closing(sqlite3.connect(databases[0].as_uri() + "?mode=ro", uri=True)) as connection:
        if connection.execute("PRAGMA quick_check").fetchone() != ("ok",) or connection.execute("PRAGMA foreign_key_check").fetchall():
            raise ValueError("invalid_retry_database")
        format_column = 'format' if any(row[1]=='format' for row in connection.execute('PRAGMA table_info(downloads)')) else "'jpeg'"
        tasks = connection.execute(f"SELECT task_id,site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification,{format_column} FROM downloads ORDER BY task_id").fetchall()
    if len(tasks) != 2 or tasks[0][0] >= tasks[1][0] or tasks[0][1:5] != tasks[1][1:5]:
        raise ValueError("unexpected_retry_records")
    directory = root / 'directory-selection-smoke' if external_directory else databases[0].parent / "saved-previews"
    site, post, found_variant, destination = tasks[0][1:5]
    extension = 'png' if image_format=='png' else 'jpg'
    expected_path = directory / f"yandere-{post}-{variant}.{extension}"
    if site != "yandere" or found_variant != variant or variant not in ("preview", "sample", "jpeg", "original") or not isinstance(post, int) or post <= 0 or destination != str(expected_path):
        raise ValueError("unexpected_retry_identity")
    if directory.is_symlink() or expected_path.is_symlink() or not expected_path.is_file() or list(directory.glob("*.jpg"))+list(directory.glob("*.png")) != [expected_path] or list(directory.glob("*.part")) or list(directory.glob(".*.part")):
        raise ValueError("unexpected_retry_files")
    size = expected_path.stat().st_size
    if not 0 < size <= (16 if variant=='original' and image_format=='jpeg' else 8) * 1024 * 1024:
        raise ValueError("invalid_retry_length")
    digest = hashlib.sha256(expected_path.read_bytes()).hexdigest()
    for task in tasks:
        if task[5:] != ("completed", size, size, digest, 0,image_format):
            raise ValueError("unverified_retry_receipt")
    return {"passed": True, "database_integrity": "ok", "task_count": 2, "variant": variant, "format":image_format,
            "bytes": size, "sha256": digest, "original_record_preserved": True,
            "original_destination_preserved": True, "repeated_request_created_no_third_task": True,
            "temporary_files_remaining": 0}


@contextmanager
def isolated_readonly_directory(output, active):
    if not active:
        yield None
        return
    # output刚由本批exclusive创建；不接受数据库路径，不接触其他目录。
    directory = output.resolve() / 'data' / 'directory-selection-smoke'
    directory.mkdir(exist_ok=False)
    (directory/'user-sentinel').write_bytes(b'animewallpaper-permission-keep')
    original_mode = directory.stat().st_mode & 0o777
    directory.chmod(0o555)
    try:
        yield original_mode
    finally:
        directory.chmod(original_mode)


def audit_permission_failure(output, original_mode):
    root = output.resolve()/'data'
    directory = root/'directory-selection-smoke'
    databases = list(root.glob('*/wallpaper.sqlite3'))
    if len(databases)!=1 or databases[0].is_symlink() or directory.is_symlink() or directory.stat().st_mode & 0o777 != original_mode:
        raise ValueError('invalid_permission_fixture')
    with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as connection:
        tasks=connection.execute('SELECT site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,needs_verification,error_code FROM downloads').fetchall()
        if len(tasks)!=1:
            raise ValueError('unexpected_permission_task_count')
        site,post,variant,path,state,expected,committed,digest,pending,error=tasks[0]
        if site!='yandere' or variant!='sample' or not isinstance(post,int) or post<=0 or path!=str(directory/f'yandere-{post}-sample.jpg') or state!='paused' or error!='download_permission' or committed!=0 or not pending or not 0<expected<=8*1024*1024 or not isinstance(digest,str) or len(digest)!=64:
            raise ValueError('unexpected_permission_failure')
    if sorted(file.name for file in directory.iterdir())!=['user-sentinel'] or (directory/'user-sentinel').read_bytes()!=b'animewallpaper-permission-keep':
        raise ValueError('permission_file_changed')
    return {'passed':True,'error_code':'download_permission','state':'paused','needs_verification':True,'committed_bytes':0,'no_image_or_partial':True,'user_file_preserved':True,'original_mode':oct(original_mode),'permissions_restored':True}


@contextmanager
def isolated_missing_external_source(output, active):
    if not active:
        yield
        return
    directory = output.resolve()/'data'/'directory-selection-smoke'
    files=list(directory.glob('*-sample.jpg'))
    if directory.is_symlink() or len(files)!=1 or files[0].is_symlink():
        raise ValueError('unexpected_external_source_fixture')
    source=files[0]
    moved=directory/'.external-source-preserved'
    # 先建立不覆盖的归属链接；只移去本批源路径，finally原样恢复。
    os.link(source,moved)
    source.unlink()
    try:
        yield
    finally:
        os.link(moved,source)
        moved.unlink()


def audit_external_backup(output):
    root=output.resolve()/'data'
    selected=root/'directory-selection-smoke'
    databases=list(root.glob('*/wallpaper.sqlite3'))
    if len(databases)!=1 or databases[0].is_symlink() or selected.is_symlink():
        raise ValueError('invalid_external_backup_fixture')
    with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchone()!=('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('invalid_external_backup_database')
        if connection.execute('SELECT count(*) FROM download_directory_permission').fetchone()!=(0,):
            raise ValueError('external_permission_not_revoked')
        current=connection.execute('SELECT site,post_id,variant,destination,state,error_code FROM downloads').fetchall()
        if len(current)!=1 or current[0][4:]!=('paused','file_missing'):
            raise ValueError('unexpected_external_current_task')
    snapshots=databases[0].parent/'database-snapshots'
    manifests=list(snapshots.glob('snapshot-*/receipt.json'))
    if len(manifests)!=2 or list(snapshots.glob('.rehearsal-*')):
        raise ValueError('unexpected_external_snapshots')
    records=[]
    for receipt_path in manifests:
        folder=receipt_path.parent
        database=folder/'database.sqlite3'
        manifest=json.loads(receipt_path.read_text())
        if folder.is_symlink() or receipt_path.is_symlink() or database.is_symlink() or manifest['id']!=folder.name or manifest['bytes']!=database.stat().st_size or manifest['sha256']!=hashlib.sha256(database.read_bytes()).hexdigest():
            raise ValueError('external_snapshot_changed')
        with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as connection:
            if connection.execute('PRAGMA quick_check').fetchone()!=('ok',) or connection.execute('PRAGMA foreign_key_check').fetchall() or connection.execute('PRAGMA user_version').fetchone()!=(manifest['schemaVersion'],):
                raise ValueError('invalid_external_snapshot')
            tasks=connection.execute('SELECT task_id,site,post_id,variant,destination,state,expected_bytes,committed_bytes,sha256,width,height,needs_verification FROM downloads').fetchall()
            permissions=connection.execute('SELECT identity FROM download_directory_permission').fetchall()
            if len(tasks)!=1 or len(permissions)!=1:
                raise ValueError('external_snapshot_record_changed')
        record=tasks[0];task,site,post,variant,destination,state,expected,committed,digest,width,height,pending=record
        identity=json.loads(permissions[0][0])
        if site!='yandere' or variant!='sample' or state!='completed' or pending or not isinstance(post,int) or post<=0 or destination!=str(selected/f'yandere-{post}-sample.jpg') or not 0<expected<=8*1024*1024 or committed!=expected or identity['path']!=str(selected) or identity['device']!=selected.stat().st_dev or identity['inode']!=selected.stat().st_ino:
            raise ValueError('unexpected_external_snapshot_record')
        if current[0][:4]!=(site,post,variant,destination):
            raise ValueError('external_current_identity_changed')
        source=selected/f'yandere-{post}-sample.jpg'
        if source.is_symlink() or source.stat().st_size!=expected or hashlib.sha256(source.read_bytes()).hexdigest()!=digest:
            raise ValueError('external_source_not_restored')
        records.append((manifest,record,folder))
    records.sort(key=lambda item:(item[0]['createdAt'],item[0]['id']))
    if records[0][1]!=records[1][1]:
        raise ValueError('external_snapshot_identities_changed')
    manifest,record,folder=records[0]
    backup=folder/'preview-backup'
    receipt_path=backup/'receipt.json'
    receipt=json.loads(receipt_path.read_text())
    expected_entry={'taskId':record[0],'bytes':record[6],'sha256':record[8],'width':record[9],'height':record[10]}
    image=backup/f'task-{record[0]}.jpg'
    if backup.is_symlink() or receipt_path.is_symlink() or image.is_symlink() or receipt['formatVersion']!=1 or receipt['id']!=manifest['id'] or receipt['databaseSha256']!=manifest['sha256'] or receipt['omittedCount']!=0 or receipt['entries']!=[expected_entry] or image.stat().st_size!=record[6] or hashlib.sha256(image.read_bytes()).hexdigest()!=record[8]:
        raise ValueError('external_backup_corrupt')
    if sorted(file.name for file in backup.iterdir())!=['receipt.json',image.name] or (records[1][2]/'preview-backup').exists() or list(selected.glob('.*')) or list(root.glob('*/saved-previews/*.jpg')):
        raise ValueError('unexpected_external_backup_residue')
    return {'passed':True,'snapshot_count':2,'backup_count':1,'included_count':1,'bytes':record[6],'sha256':record[8],'original_source_restored':True,'source_snapshot_permissions_preserved':True,'current_permission_revoked':True,'ungranted_backup_not_published':True,'rehearsal_temporary_copies_removed':True,'no_default_directory_images':True}


def run(binary, output, recovery_faults=False, sample=False, directory_mode=False, jpeg=False, retry=False, post_id=None, original=False, original_format='jpeg', remember_directory=False, directory_permissions=False, external_backup=False, viewer_sample=False, recovery_profile=False, detail_save=False):
    if detail_save and (post_id is None or not (original or jpeg) or viewer_sample or recovery_profile):
        raise ValueError('详情按钮保存专项须指定JPEG／原文件和公开图片ID')
    if recovery_profile and (any((recovery_faults,sample,directory_mode,jpeg,retry,original,remember_directory,directory_permissions,external_backup,viewer_sample)) or post_id is not None):
        raise ValueError('持久恢复副本专项须独立运行')
    if viewer_sample and (any((recovery_faults,sample,directory_mode,jpeg,retry,original,remember_directory,directory_permissions,external_backup)) or post_id is not None):
        raise ValueError('高清查看专项须单独运行，不保存文件')
    if external_backup and (not directory_mode or remember_directory or directory_permissions or recovery_faults or retry):
        raise ValueError('外部备份专项须单独配合--directory')
    if directory_permissions and (not directory_mode or remember_directory or recovery_faults or retry):
        raise ValueError('目录权限专项须单独配合--directory，不与其他故障／记住专项组合')
    if remember_directory and not directory_mode:
        raise ValueError('持久授权专项须配合本批目录选择')
    if jpeg and (sample or directory_mode): raise ValueError('JPEG／Sample／目录专项分别运行')
    if original and (jpeg or sample or directory_mode): raise ValueError('原始JPEG／其他变体／目录专项分别运行')
    if original_format not in ('jpeg','png') or original_format!='jpeg' and not original:
        raise ValueError('原文件格式仅支持JPEG／PNG原文件专项')
    if directory_mode and recovery_faults:
        raise ValueError("目录选择批次与损坏／缺失批次分别运行")
    if retry and (not recovery_faults or directory_mode):
        raise ValueError("重试专项须与本批应用目录损坏／缺失阶段配套")
    if post_id is not None and (not (jpeg or original) or not isinstance(post_id, int) or not 0 < post_id <= 9_007_199_254_740_991):
        raise ValueError("固定公开样本仅用于JPEG隔离准备，图片ID须为正安全整数")
    binary = binary.resolve(strict=True)
    needs_snapshot = external_backup or recovery_profile
    binary_sha = require_download_artifact(binary, needs_snapshot)
    output = output.absolute()
    if output.parent != RUNTIME or RUNTIME.resolve(strict=True) != RUNTIME or output.exists() or output.is_symlink() \
            or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]{0,127}', output.name):
        raise ValueError('new_dedicated_download_output_required')
    desktop = require_unlocked_desktop()
    output.mkdir(mode=0o700, exist_ok=False)
    copied = output.resolve() / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    if require_download_artifact(copied, needs_snapshot) != binary_sha or require_download_artifact(binary, needs_snapshot) != binary_sha:
        raise ValueError('download_smoke_binary_changed')
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1")
    environment.pop("ANIMEWALLPAPER_SMOKE_DOWNLOAD_POST_ID", None)
    environment['ANIMEWALLPAPER_SMOKE_DOWNLOAD_DETAIL_SAVE']='1' if detail_save else '0'
    if post_id is not None:
        environment["ANIMEWALLPAPER_SMOKE_DOWNLOAD_POST_ID"] = str(post_id)
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output.resolve() / name
        directory.mkdir()
        environment[variable] = str(directory)
    variant="original" if original else "jpeg" if jpeg else "sample" if sample or directory_mode or recovery_profile else "preview"
    image_format = original_format if original else 'jpeg'
    extension = 'png' if image_format=='png' else 'jpg'
    report = {"desktop": desktop, "binary_sha256": binary_sha, "phases": [], "passed": False,"variant":variant,"format":image_format}
    if post_id is not None:
        report["initial_setup"] = {"post_id": post_id, "method": "fresh Safe API lookup seeds isolated local favorite; visible favorite reopen, decoded preview and detail save button; synthetic DOM input" if detail_save else "fresh Safe API lookup + save command; retry uses visible UI; initial detail save button not exercised"}
    prefix="downloads" if variant=='preview' else f"downloads-{variant}"
    if original and original_format=='png': prefix+='-png'
    phases = [prefix+"-live", prefix+"-restore"] + ([prefix+"-damaged", prefix+"-missing"] if recovery_faults else [])
    if retry:
        phases += [prefix+"-retry", prefix+"-retry-restore"]
    if directory_mode:
        phases = ["downloads-directory-cancel", "downloads-directory-save", "downloads-directory-restore"]
        report["directory_input"] = "GTK FileChooserNative programmatic response; not physical user input"
        if remember_directory:
            phases = ["downloads-directory-remember-" + phase for phase in ("cancel", "save", "restore", "forget", "revoked")]
            report["remembered_directory"] = "explicit visible button; same Linux device/inode on restart; revoke before next restart"
        if directory_permissions:
            phases = ['downloads-permission-fail', 'downloads-permission-restore', 'downloads-sample-retry', 'downloads-sample-retry-restore', 'downloads-permission-revoke']
            report['directory_permissions'] = 'only this new fixture chmod 0555; restored in finally before restart; not actual ENOSPC/quota/read-only mount'
        if external_backup:
            phases = ['downloads-directory-remember-save','snapshots-external-create','snapshots-external-restore','snapshots-external-denied']
            report['external_backup'] = 'fresh real Sample; approved descriptor; temporary source absence restored in finally; subsequent ungranted backup rejected'
    fault_file = None
    if viewer_sample:
        phases=['viewer-sample-live']
        report['purpose']='explicit Sample render, bounded frame probe and process-tree sampling; not a performance budget'
    if recovery_profile:
        phases=['recovery-profile-live','recovery-profile-restore','recovery-profile-launch','recovery-profile-relaunch']
        report['purpose']='real Sample backup, persistent recovered profile creation and restart discovery/verification; original data preserved'
    for phase in phases:
        if phase.endswith("-damaged"):
            files = list((output.resolve() / "data").glob(f"**/saved-previews/*-{variant}.{extension}"))
            if len(files) != 1 or files[0].is_symlink() or files[0].parent.is_symlink():
                raise RuntimeError("隔离测量必须恰有一个受控预览，拒绝覆盖其他文件")
            fault_file = files[0]
            original = fault_file.read_bytes()
            with fault_file.with_suffix(".recovery-original").open("xb") as backup:
                backup.write(original)
            fault_file.write_bytes(bytes(len(original)))
        elif phase.endswith("-missing"):
            evidence = fault_file.with_suffix(".damaged-evidence")
            if evidence.exists(): raise RuntimeError("已有诊断文件，拒绝覆盖")
            fault_file.rename(evidence)  # 保存损坏证据，模拟原路径缺失，不删除图片。
        require_unlocked_desktop()
        environment["ANIMEWALLPAPER_SMOKE"] = phase
        timed_out = False
        samples=[]
        with isolated_readonly_directory(output, phase=='downloads-permission-fail') as prior_permission_mode, isolated_missing_external_source(output,phase=='snapshots-external-restore'), (output / (phase + ".log")).open("w+") as log:
            process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                if viewer_sample or detail_save:
                    from measure_performance import sample_tree
                    known=set();started=time.monotonic()
                    while process.poll() is None:
                        tree,pss=sample_tree(process.pid,known)
                        samples.append({'elapsed_ms':(time.monotonic()-started)*1000,'processes':len(tree),'rss_sum_bytes':sum(stat['rss_bytes'] for stat in tree.values()),'pss_sum_bytes':pss})
                        if time.monotonic()-started>150:
                            timed_out=True;break
                        time.sleep(.2)
                else:
                    process.wait(timeout=150)
            except subprocess.TimeoutExpired:
                timed_out = True
            finally:
                try:
                    os.killpg(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait()
            log.seek(0)
            receipts = [json.loads(line.removeprefix("M0_SMOKE ")) for line in log if line.startswith("M0_SMOKE ")]
        receipt = receipts[0] if len(receipts) == 1 else None
        count = receipt.get("posts", -1) if receipt else -1
        valid_count = count == 0 if phase.endswith("-cancel") else 0 < count <= 24
        passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == phase + "-complete" and valid_count
        if phase=='downloads-permission-fail' and passed:
            try:
                report['failure_audit'] = audit_permission_failure(output, prior_permission_mode)
            except (OSError, ValueError, sqlite3.Error):
                report['failure_audit'] = {'passed':False,'reason':'permission_failure_audit_failed'}
                passed=False
        report["phases"].append({"phase": phase, "passed": passed, "exit_code": process.returncode, "timed_out": timed_out, "receipt": receipt})
        if detail_save:
            trace=phase+'-resources.json';(output/trace).write_text(json.dumps(samples,indent=2)+'\n')
            report['phases'][-1]['resources']={'samples':len(samples),'pss_missing':sum(sample['pss_sum_bytes'] is None for sample in samples),
                'peak_pss_sum_bytes':max((sample['pss_sum_bytes'] for sample in samples if sample['pss_sum_bytes'] is not None),default=None),'trace':trace}
        if viewer_sample:
            report['resources']={'samples':samples,'peak_pss_sum_bytes':max((sample['pss_sum_bytes'] for sample in samples if sample['pss_sum_bytes'] is not None),default=None),'peak_rss_sum_bytes':max((sample['rss_sum_bytes'] for sample in samples),default=0)}
        if not passed:
            break
    report["passed"] = len(report["phases"]) == len(phases) and all(phase["passed"] for phase in report["phases"])
    if directory_mode and not directory_permissions and report["passed"]:
        try:
            # 外部备份最后保留源文件，当前任务可能因临时缺失尚未手动复核。
            if not external_backup:
                report["file_audit"] = audit_directory(output, remember_directory)
            if remember_directory:
                report["file_audit"]["remembered_permission_revoked"] = True
        except (OSError, ValueError, sqlite3.Error):
            report["file_audit"] = {"passed": False, "reason": "directory_fixture_audit_failed"}
            report["passed"] = False
    if retry and report["passed"]:
        try:
            report["file_audit"] = audit_retry(output, variant,image_format)
        except (OSError, ValueError, sqlite3.Error):
            report["file_audit"] = {"passed": False, "reason": "retry_fixture_audit_failed"}
            report["passed"] = False
    if directory_permissions and report['passed']:
        try:
            report['file_audit'] = audit_retry(output, 'sample', external_directory=True)
            directory = output.resolve()/'data'/'directory-selection-smoke'
            if (directory/'user-sentinel').read_bytes() != b'animewallpaper-permission-keep':
                raise ValueError('permission_user_file_changed')
            if list((output.resolve()/'data').glob('*/saved-previews/*.jpg')):
                raise ValueError('unexpected_default_save')
            databases = list((output.resolve()/'data').glob('*/wallpaper.sqlite3'))
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as connection:
                if connection.execute('SELECT count(*) FROM download_directory_permission').fetchone() != (0,):
                    raise ValueError('permission_not_revoked')
            report['file_audit'].update(user_file_preserved=True, original_permissions_restored=True, permission_revoked=True, default_directory_untouched=True)
        except (OSError, ValueError, sqlite3.Error):
            report['file_audit'] = {'passed':False, 'reason':'permission_fixture_audit_failed'}
            report['passed'] = False
    if external_backup and report['passed']:
        try:
            report['file_audit']=audit_external_backup(output)
        except (OSError,ValueError,KeyError,TypeError,sqlite3.Error):
            report['file_audit']={'passed':False,'reason':'external_backup_audit_failed'}
            report['passed']=False
    if recovery_profile and report['passed']:
        from recovery_profile_validation import audit_recovery_profiles
        try:
            report['file_audit']=audit_recovery_profiles(output,opened=True)
        except (OSError,ValueError,KeyError,TypeError,sqlite3.Error):
            report['file_audit']={'passed':False,'reason':'recovery_profile_audit_failed'}
            report['passed']=False
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新项目.tools/runtime直属批次目录，保留日志与独立测试数据")
    parser.add_argument("--recovery-faults", action="store_true", help="仅在本次隔离预览上模拟损坏／缺失并保留证据")
    parser.add_argument("--sample", action="store_true", help="验证已核验的高清Sample保存／重启；仍只写本次隔离目录")
    parser.add_argument('--jpeg',action='store_true',help='验证专用JPEG版本保存／重启／可选隔离故障；不开放原文件回退')
    parser.add_argument("--directory", action="store_true", help="合成GTK选择／取消响应，验证Sample自选目录保存及重启重新授权；不等于实体输入")
    parser.add_argument("--remember-directory", action="store_true", help="配合--directory，验证明确记住、重启恢复、撤销及再次重启；不操作日常授权")
    parser.add_argument("--directory-permissions", action="store_true", help="配合--directory，只把本批新目录临时改为0555，验证失败／恢复／明确重试；不改变其他目录")
    parser.add_argument("--external-backup", action="store_true", help="配合--directory，真实Sample保存后验证已授权外部目录快照／源路径缺失时隔离恢复／撤权拒绝")
    parser.add_argument("--recovery-profile", action="store_true", help="独立真实Sample备份／持久恢复副本创建与重启核验，不替换当前库")
    parser.add_argument("--viewer-sample", action="store_true", help="独立验证真实Sample显示／返回预览／取消与进程树短程采样，不保存文件")
    parser.add_argument("--retry", action="store_true", help="在本批缺失后通过UI明确重试，核验新旧记录／不覆盖及再次重启；须配合--recovery-faults")
    parser.add_argument("--post-id", type=int, help="JPEG专项以已知公开图片ID准备首条记录，当前Safe API重新读取；初始保存命令不算详情按钮验收")
    parser.add_argument("--original", action="store_true", help="验证已核验的有界JPEG／PNG原文件保存／恢复，不含更大文件")
    parser.add_argument('--detail-save',action='store_true',help='配合固定公开ID，从本批本地收藏重开并点击实际详情保存按钮；采集各阶段进程树资源，非实体输入')
    parser.add_argument("--original-format", choices=('jpeg','png'),default='jpeg',help='仅原文件专项：按格式选择样本和核验原件扩展名')
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output, args.recovery_faults,args.sample,args.directory,args.jpeg,args.retry,args.post_id,args.original,args.original_format,args.remember_directory,args.directory_permissions,args.external_backup,args.viewer_sample,args.recovery_profile,args.detail_save))
