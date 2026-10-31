"""独立数据目录的可见账号／布局／进度冒烟；身份、单图与进度为模拟。"""
import argparse
from contextlib import closing
import hashlib
import json
import mmap
import math
import os
import re
from pathlib import Path
import shutil
import signal
import subprocess
import sqlite3
from check_desktop import require_unlocked_desktop


def run(binary, output, scenario="identity", expected_write_checks=None):
    if expected_write_checks is not None and (scenario not in ('account-samples','account-viewer-selection')
            or type(expected_write_checks) is not int or not 0 <= expected_write_checks <= 100):
        raise ValueError('expected_write_checks_requires_account_scenario')
    if scenario == 'account-viewer-selection' and expected_write_checks == 0:
        raise ValueError('viewer_write_checks_must_be_positive')
    mode, final_stage = {
        "identity": ("identity-check", "identity-complete"),
        "selection-read-states": ("selection-read-states", "selection-read-states-complete"),
        "viewer-favorite-state": ("viewer-favorite-state", "viewer-favorite-state-complete"),
        "viewer-preview-retry": ("viewer-preview-retry", "viewer-preview-retry-complete"),
        "download-submission": ("download-submission", "download-submission-complete"),
        "account-verification": ("account-verification", "account-verification-complete"),
        "account-sync-history": ("account-sync-history", "account-sync-history-complete"),
        "account-viewer-selection": ("account-viewer-selection", "account-viewer-selection-complete"),
        "account-samples": ("account-samples", "account-samples-complete"),
        "layout": ("layout", "layout-complete"),
        "search-actions": ("search-actions", "search-actions-complete"),
        "pagination": ("pagination", "complete"),
        "download-list-states": ("download-list-states", "download-list-states-complete"),
        "saved-search-drafts": ("saved-search-drafts", "saved-drafts-complete"),
        "favorite-list-states": ("favorite-list-states", "favorite-list-states-complete"),
        "account-list-states": ("account-list-states", "account-list-states-complete"),
        "account-previews": ("account-previews", "account-previews-complete"),
        "account-previews-live": ("account-previews-live", "account-previews-live-complete"),
        "history-list-states": ("history-list-states", "history-list-states-complete"),
        "directory-read-order": ("directory-read-order", "directory-read-order-complete"),
        "export-directory-state": ("export-directory-state", "export-directory-state-complete"),
        "import-readback": ("import-readback", "import-readback-complete"),
        "grid-viewer-return": ("grid-viewer-return", "grid-viewer-return-complete"),
        "image-tag-search": ("image-tag-search", "image-tag-search-complete"),
        "saved-post-release": ("saved-post-release", "saved-post-release-complete"),
        "saved-reopen": ("saved-reopen", "complete"),
        "saved-reconcile": ("saved-reconcile", "complete"),
        "composition-input": ("composition-input", "composition-input-complete"),
        "composition-popup": ("composition-popup", "composition-popup-complete"),
        "security-boundary": ("security-boundary", "security-boundary-complete"),
        "query-save-order-success": ("query-save-order-success", "query-save-order-success-complete"),
        "query-save-order-failure": ("query-save-order-failure", "query-save-order-failure-complete"),
        "preview-errors": ("preview-errors", "preview-errors-complete"),
        "download-progress": ("download-progress", "download-progress-complete"),
    }[scenario]
    binary = binary.resolve(strict=True)
    if scenario == 'image-tag-search':
        require_image_tag_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('image-tag-search-'):
            raise ValueError('dedicated_image_tag_output_required')
    if scenario == 'download-submission':
        require_download_submission_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('download-submission-'):
            raise ValueError('dedicated_download_submission_output_required')
    if scenario == 'viewer-preview-retry':
        require_viewer_preview_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('viewer-preview-retry-'):
            raise ValueError('dedicated_viewer_preview_output_required')
    if scenario == 'pagination':
        require_pagination_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('pagination-'):
            raise ValueError('dedicated_pagination_output_required')
    if scenario == 'account-sync-history':
        require_sync_history_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('account-sync-history-'):
            raise ValueError('dedicated_sync_history_output_required')
    if scenario == 'viewer-favorite-state':
        require_viewer_favorite_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('viewer-favorite-state-'):
            raise ValueError('dedicated_viewer_favorite_output_required')
    if scenario == 'selection-read-states':
        require_selection_read_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('selection-read-states-'):
            raise ValueError('dedicated_selection_read_output_required')
    if scenario == 'security-boundary':
        require_security_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('security-boundary-'):
            raise ValueError('dedicated_security_output_required')
    if scenario == "grid-viewer-return":
        require_grid_return_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('grid-viewer-return-'):
            raise ValueError('dedicated_grid_return_output_required')
    if scenario == 'import-readback':
        require_import_readback_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('import-readback-'):
            raise ValueError('dedicated_import_readback_output_required')
    if scenario == 'export-directory-state':
        require_export_directory_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('export-directory-state-'):
            raise ValueError('dedicated_export_directory_output_required')
    if scenario == "directory-read-order":
        require_directory_read_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('directory-read-order-'):
            raise ValueError('dedicated_directory_read_output_required')
    if scenario == "history-list-states":
        require_history_list_artifact(binary)
        runtime = Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent != runtime.resolve() or not output.name.startswith('history-list-states-'):
            raise ValueError('dedicated_history_list_output_required')
    if scenario == "saved-post-release":
        require_saved_release_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('saved-post-release-'):
            raise ValueError('dedicated_saved_release_output_required')
    if scenario == "account-list-states":
        require_account_list_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('account-list-states-'):
            raise ValueError('dedicated_account_list_output_required')
    if scenario == "favorite-list-states":
        require_favorite_list_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('favorite-list-states-'):
            raise ValueError('dedicated_favorite_list_output_required')
    if scenario.startswith("query-save-order-"):
        require_query_save_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('query-save-'):
            raise ValueError('dedicated_query_save_output_required')
    if scenario in ("composition-input", "composition-popup"):
        require_composition_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('composition-input-'):
            raise ValueError('dedicated_composition_output_required')
    if scenario == "saved-search-drafts":
        require_saved_drafts_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('saved-drafts-'):
            raise ValueError('dedicated_saved_drafts_output_required')
    if scenario == "download-list-states":
        require_download_list_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('download-list-states-'):
            raise ValueError('dedicated_download_list_output_required')
    if scenario == "search-actions":
        require_search_actions_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('search-actions-'):
            raise ValueError('dedicated_search_actions_output_required')
    if scenario == "account-viewer-selection":
        require_viewer_artifact(binary, expected_write_checks is not None)
    if scenario == "account-samples":
        require_sample_artifact(binary)
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('account-samples-'):
            raise ValueError('dedicated_samples_output_required')
    if scenario in ('account-previews','account-previews-live'):
        runtime=Path(__file__).resolve().parents[1]/'.tools/runtime'
        if output.resolve().parent!=runtime.resolve() or not output.name.startswith('account-previews-'):
            raise ValueError('dedicated_account_previews_output_required')
        if binary.stat().st_size == 0:
            raise ValueError('account_previews_artifact_required')
        with binary.open('rb') as stream, mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as body:
            marker=b'ANIMEWALLPAPER_ACCOUNT_PREVIEWS_LIVE_V1' if scenario.endswith('-live') else b'ANIMEWALLPAPER_ACCOUNT_PREVIEWS_V1'
            markers=(b'M0_SMOKE_START',marker,b'seed_account_preview_smoke')
            if scenario=='account-previews':markers+=(b'ANIMEWALLPAPER_ACCOUNT_PREVIEW_CAPTURES_V1',b'ANIMEWALLPAPER_ACCOUNT_FOOTER_FOCUS_V1',b'ANIMEWALLPAPER_ACCOUNT_PAGE_POSITION_V1')
            if any(body.find(value)<0 for value in markers):
                raise ValueError('account_previews_artifact_required')
    if scenario=='account-previews':
        import PIL
    desktop = require_unlocked_desktop()
    output.mkdir(parents=True, exist_ok=False)
    output = output.resolve()
    copied = output / "anime-wallpaper-smoke"
    shutil.copy2(binary, copied)
    if scenario == 'image-tag-search':
        require_image_tag_artifact(copied)
    if scenario == 'download-submission':
        require_download_submission_artifact(copied)
    if scenario == 'viewer-preview-retry':
        require_viewer_preview_artifact(copied)
    if scenario == 'pagination':
        require_pagination_artifact(copied)
    if scenario == 'account-sync-history':
        require_sync_history_artifact(copied)
    if scenario == "viewer-favorite-state":
        require_viewer_favorite_artifact(copied)
    if scenario == "selection-read-states":
        require_selection_read_artifact(copied)
    if scenario == "grid-viewer-return":
        require_grid_return_artifact(copied)
    if scenario == "directory-read-order":
        require_directory_read_artifact(copied)
    if scenario == 'export-directory-state':
        require_export_directory_artifact(copied)
    if scenario == 'import-readback':
        require_import_readback_artifact(copied)
    if scenario == "history-list-states":
        require_history_list_artifact(copied)
    if scenario == "saved-post-release":
        require_saved_release_artifact(copied)
    if scenario == "account-list-states":
        require_account_list_artifact(copied)
    if scenario == "favorite-list-states":
        require_favorite_list_artifact(copied)
    if scenario.startswith("query-save-order-"):
        require_query_save_artifact(copied)
    if scenario in ("composition-input", "composition-popup"):
        require_composition_artifact(copied)
    if scenario == "saved-search-drafts":
        require_saved_drafts_artifact(copied)
    if scenario == "download-list-states":
        require_download_list_artifact(copied)
    if scenario == "search-actions":
        require_search_actions_artifact(copied)
    if scenario == "account-viewer-selection":
        require_viewer_artifact(copied, expected_write_checks is not None)
    if scenario == "account-samples":
        require_sample_artifact(copied)
    environment = os.environ.copy()
    environment.update(GDK_BACKEND="x11", WEBKIT_DISABLE_DMABUF_RENDERER="1", ANIMEWALLPAPER_SMOKE=mode)
    for variable, name in [("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache")]:
        directory = output / name
        directory.mkdir()
        environment[variable] = str(directory)
    timed_out = False
    with (output / f"{scenario}.log").open("w+") as log:
        process = subprocess.Popen([str(copied)], env=environment, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            process.wait(timeout=55)
        except subprocess.TimeoutExpired:
            timed_out = True
        finally:
            if process.poll() is None:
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
        log.seek(0)
        captures=[json.loads(line.removeprefix('M2_RENDER_CAPTURE ')) for line in log if line.startswith('M2_RENDER_CAPTURE ')]
    receipt = receipts[0] if len(receipts) == 1 else None
    passed = not timed_out and process.returncode == 0 and receipt is not None and receipt.get("passed") is True and receipt.get("stage") == final_stage
    report = {"desktop": desktop, "binary_sha256": hashlib.sha256(copied.read_bytes()).hexdigest(), "passed": passed, "timed_out": timed_out, "exit_code": process.returncode, "receipt": receipt}
    if scenario == 'download-list-states':
        report['render_captures']=captures
    if scenario == 'image-tag-search' and passed:
        try:
            report['audit']=audit_image_tag(output)
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit']={'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed']=passed=passed and report['audit']['passed']
    if scenario in ('viewer-favorite-state','viewer-preview-retry') and passed:
        try:
            databases = list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases) != 1: raise ValueError('viewer_favorite_database_count_invalid')
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro', uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
                    raise ValueError('viewer_favorite_database_invalid')
                counts = {table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads','local_favorites')}
                if any(counts.values()): raise ValueError('viewer_favorite_unexpected_rows')
                expected = [('yandere', row['id']) for row in json.loads(Path('src-tauri/fixtures/yandere-safe.json').read_text())[:2]]
                if sorted(db.execute('SELECT site,post_id FROM view_history').fetchall()) != sorted(expected):
                    raise ValueError('viewer_favorite_unexpected_history')
            report['audit'] = {'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts,'view_history':expected}
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit'] = {'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed'] = passed = passed and report['audit']['passed']
    if scenario in ('account-previews','account-previews-live'):
        try:
            databases=list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases)!=1:raise ValueError('account_preview_database_count_invalid')
            report['audit']=audit_account_previews(databases[0],live=scenario.endswith('-live'))
            if scenario=='account-previews':report['render_captures']=audit_account_captures(databases[0].parent/'render-validation',captures)
            if scenario.endswith('-live') and not valid_account_preview_live(receipt):raise ValueError('account_preview_live_metrics_invalid')
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit']={'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed']=passed=passed and report['audit']['passed']
    if scenario == 'grid-viewer-return':
        try:
            databases = list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases) != 1: raise ValueError('grid_return_database_count_invalid')
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro', uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
                    raise ValueError('grid_return_database_invalid')
                counts = {table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('view_history','account_mirror','sync_operations','downloads','local_favorites')}
                if counts != {'view_history':2,'account_mirror':0,'sync_operations':0,'downloads':0,'local_favorites':0}:
                    raise ValueError('grid_return_unexpected_rows')
            report['audit'] = {'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts}
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit'] = {'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed'] = passed = passed and report['audit']['passed']
    if scenario == 'import-readback':
        try:
            databases = list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases) != 1: raise ValueError('import_database_count_invalid')
            report['audit'] = audit_import_data(databases[0])
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit'] = {'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed'] = passed = passed and report['audit']['passed']
    if scenario in ('history-list-states', 'directory-read-order', 'security-boundary', 'selection-read-states', 'export-directory-state', 'download-list-states', 'account-sync-history', 'account-viewer-selection'):
        audit_prefix = {'history-list-states':'history_list','directory-read-order':'directory_read','security-boundary':'security_boundary','selection-read-states':'selection_read','export-directory-state':'export_directory','download-list-states':'download_list','account-sync-history':'sync_history','account-viewer-selection':'account_viewer'}[scenario]
        try:
            databases = list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases) != 1: raise ValueError(audit_prefix+'_database_count_invalid')
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro', uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
                    raise ValueError(audit_prefix+'_database_invalid')
                tables = ('search_history','view_history','account_mirror','sync_operations','downloads','local_favorites') if scenario == 'history-list-states' else ('account_mirror','sync_operations','downloads','local_favorites','download_directory_permission')
                if scenario in ('security-boundary', 'selection-read-states'): tables += ('saved_searches','view_history')
                counts = {table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in tables}
                if any(counts.values()): raise ValueError(audit_prefix+'_unexpected_rows')
                if scenario == 'account-viewer-selection' and sorted(db.execute('SELECT site,post_id FROM view_history').fetchall()) != [('yandere',1270235),('yandere',1270237)]:
                    raise ValueError('viewer_score_changed_view_history')
            report['audit'] = {'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts}
            if scenario == 'export-directory-state':
                report['audit']['export'] = audit_empty_export(databases[0].parent, expected_files=2)
            if scenario == 'security-boundary' and passed:
                report['security_observation'] = security_observation(receipt)
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit'] = {'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed'] = passed = passed and report['audit']['passed']
    if scenario == 'account-viewer-selection':
        routes=re.findall(r'^SMOKE_ACCOUNT_SAMPLE_POST (\d+)$',(output/'account-viewer-selection.log').read_text(),flags=re.MULTILINE)
        report['score_route_ids']=[int(value) for value in routes]
        try:
            report['expected_write_checks']=expected_write_checks
            expected_routes=[1270237]*14 if expected_write_checks is None else [1270237,1270237,1270237,1270235,1270237]
            if report['score_route_ids'] != expected_routes or not valid_viewer_receipt(receipt,expected_write_checks):
                raise ValueError('viewer_score_routes_or_receipt_invalid')
        except (ValueError,TypeError):
            report['score_validation_failed']=True;report['passed']=passed=False
    if scenario in ('favorite-list-states','account-list-states','saved-post-release'):
        try:
            databases=list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases)!=1:raise ValueError('favorite_list_database_count_invalid')
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
                    raise ValueError('favorite_list_database_invalid')
                counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads','local_favorites')}
                if counts!={'account_mirror':0,'sync_operations':0,'downloads':0,'local_favorites':24 if scenario=='favorite-list-states' else 0}:
                    raise ValueError('favorite_list_unexpected_write')
                if scenario == 'favorite-list-states' and db.execute('SELECT site,post_id FROM local_favorites ORDER BY site,post_id').fetchall() != [('konachan',99)]+[('yandere',i) for i in range(4,27)]:
                    raise ValueError('favorite_list_mutation_identity_mismatch')
                if scenario == 'favorite-list-states':
                    keys=[('konachan',99)]+[('yandere',i) for i in range(1,27)]
                    expected=[(*key,100,200,'本地列表夹具','safe',5) for key in keys]
                    if db.execute('SELECT site,post_id,width,height,uploader,content_rating,aggregate_score FROM posts ORDER BY site,post_id').fetchall()!=expected:
                        raise ValueError('favorite_list_metadata_changed')
                    if db.execute('SELECT site,post_id,tag FROM post_tags ORDER BY site,post_id').fetchall()!=[(*key,'cat' if key[1]%2 else 'dog') for key in keys]:
                        raise ValueError('favorite_list_tags_changed')
            report['audit']={'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts}
            if scenario == 'favorite-list-states':report['audit'].update(metadata_records_preserved=27,tags_exact=True,favorite_keys_exact=True)
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit']={'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed']=passed=passed and report['audit']['passed']
    if scenario == 'account-samples':
        routes=re.findall(r'^SMOKE_ACCOUNT_SAMPLE_POST (\d+)$',(output/f'{scenario}.log').read_text(),re.M)
        report['sample_route_ids']=[int(value) for value in routes]
        try:
            report['expected_write_checks'] = expected_write_checks
            if not valid_sample_routes(report['sample_route_ids']) or not valid_sample_receipt(receipt, expected_write_checks) or receipt.get('posts')!=10 \
                    or receipt.get('mode')!='offline' or receipt.get('decoded')!=0 or receipt.get('connection')!='sample-observations-synthetic-ipc-no-write':
                raise ValueError('sample_routes_or_receipt_invalid')
            databases=list((output/'data').glob('*/wallpaper.sqlite3'))
            if len(databases)!=1:raise ValueError('sample_database_count_invalid')
            with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as db:
                if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
                    raise ValueError('sample_database_invalid')
                counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads','local_favorites')}
                if any(counts.values()):raise ValueError('sample_unrelated_write')
            report['audit']={'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts}
        except (ValueError,OSError,sqlite3.Error) as error:
            report['audit']={'passed':False,'failure':str(error) if isinstance(error,ValueError) else type(error).__name__}
        report['passed']=passed=passed and report['audit']['passed']
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if passed else 1


def require_viewer_favorite_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('viewer_favorite_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_VIEWER_FAVORITE_STATE_V1', b'rejectWriteReceipt')):
            raise ValueError('viewer_favorite_artifact_required')


def require_export_directory_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('export_directory_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_EXPORT_DIRECTORY_STATE_V1', b'export_directory_smoke_control')):
            raise ValueError('export_directory_artifact_required')


def require_import_readback_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('import_readback_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_IMPORT_READBACK_V1', b'import_smoke_control', b'loseReceipt')):
            raise ValueError('import_readback_artifact_required')


def audit_import_data(database):
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall() != [('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('import_database_invalid')
        posts = db.execute('SELECT site,post_id,width,height,uploader,content_rating,aggregate_score FROM posts ORDER BY site,post_id').fetchall()
        keys = [('konachan',910001),('yandere',910001),('yandere',910002)]
        expected = [(*key,1920,1080,'导入回执测试','safe',10) for key in keys]
        if posts != expected or db.execute('SELECT site,post_id FROM local_favorites ORDER BY site,post_id').fetchall() != keys:
            raise ValueError('import_records_changed')
        if db.execute('SELECT site,post_id,tag FROM post_tags ORDER BY site,post_id').fetchall() != [(*key,'import_probe') for key in keys]:
            raise ValueError('import_tags_changed')
        counts = {table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads','download_directory_permission','view_history','saved_searches')}
        if any(counts.values()): raise ValueError('import_unrelated_records_changed')
        history=db.execute('SELECT spec FROM search_history').fetchall()
        expected_search={'site':'yandere','rating':'all','page':1,'limit':24,'tags':[],'excludedTags':[],'width':None,'height':None,'aspectRatio':None,'aggregateScore':None,'sort':'latest','direction':'desc','discovery':{'kind':'latest'}}
        if len(history)!=1 or json.loads(history[0][0]) != expected_search: raise ValueError('import_startup_search_changed')
    return {'passed':True,'integrity':'ok','foreign_key_errors':0,'favorites':3,'metadata_exact':True,'cross_site_separate':True,'unrelated_counts':counts,'startup_search_preserved':True}


def audit_empty_export(root, expected_files=1):
    folder = root/'collection-exports'
    external = root/'export-directory-fixture'
    if folder.is_symlink() or not folder.is_dir() or external.is_symlink() or not external.is_dir() or list(external.iterdir()):
        raise ValueError('export_directory_scope_invalid')
    files = list(folder.iterdir())
    if type(expected_files) is not int or not 1 <= expected_files <= 2 or len(files) != expected_files: raise ValueError('export_directory_file_count')
    bodies=[]
    for path in files:
        if path.is_symlink() or not path.is_file() or not path.name.startswith('local-favorites-v1-') or path.suffix != '.json' or not 0 < path.stat().st_size <= 1024:
            raise ValueError('export_directory_file_invalid')
        body = path.read_bytes()
        value = json.loads(body)
        if not isinstance(value,dict) or type(value.get('version')) is not int or value != {'format':'anime-wallpaper.local-favorites','version':1,'items':[]} or path.stat().st_mode & 0o777 != 0o600:
            raise ValueError('export_directory_contents_invalid')
        bodies.append(body)
    if len(set(bodies)) != 1: raise ValueError('export_directory_contents_changed')
    return {'files':expected_files,'items':0,'bytes_per_file':len(bodies[0]),'sha256':hashlib.sha256(bodies[0]).hexdigest(),'directory':'collection-exports','external_directory_empty':True}


def require_sync_history_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('sync_history_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1', b'ANIMEWALLPAPER_SYNC_HISTORY_SCOPE_MISMATCH_V1', b'ANIMEWALLPAPER_SYNC_INSPECTION_SCOPE_V1', b'ANIMEWALLPAPER_SYNC_CANCEL_UNKNOWN_V1', b'ANIMEWALLPAPER_SYNC_PAGE_FOCUS_V1', b'ANIMEWALLPAPER_SYNC_INTEGER_V1', b'configure_sync_history_smoke')):
            raise ValueError('sync_history_artifact_required')


def require_selection_read_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('selection_read_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_SELECTION_READ_STATES_V1', b'fail_selection_read_smoke')):
            raise ValueError('selection_read_artifact_required')


def require_saved_release_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('saved_release_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_SAVED_POST_RELEASE_V1', b'release_saved_post', b'saved_request_smoke_current')):
            raise ValueError('saved_release_artifact_required')


def security_observation(receipt):
    try:
        value = json.loads(receipt['alert'])
        if receipt['posts'] != 5 or receipt['mode'] != 'offline' \
                or receipt['connection'] != 'actual-loopback-remote-acl-denial-main-positive-control' \
                or not isinstance(value, dict) or set(value) != {'previewResult','protocolDenials','localControl','remoteIpc','settingsDelta'} \
                or value['previewResult'] != 'error' or value['localControl'] is not True \
                or value['remoteIpc'] != 'deniedByAcl' or type(value['protocolDenials']) is not int \
                or not 0 <= value['protocolDenials'] <= 8 or type(value['settingsDelta']) is not int or value['settingsDelta'] != 2:
            raise ValueError('security_observation_invalid')
    except (KeyError, TypeError, json.JSONDecodeError):
        raise ValueError('security_observation_invalid') from None
    return value


def require_security_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('security_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_REMOTE_IPC_BOUNDARY_V1', b'start_remote_ipc_probe', b'remote_ipc_probe_state', b'close_remote_ipc_probe', b'security-boundary-preview-protocol-denial', b'security-boundary-same-window-control')):
            raise ValueError('security_artifact_required')


def require_account_list_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('account_list_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1', b'ANIMEWALLPAPER_ACCOUNT_PAGE_READ_TRANSITION_V1', b'ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1', b'ANIMEWALLPAPER_ACCOUNT_INITIAL_STATUS_V1', b'ANIMEWALLPAPER_ACCOUNT_SCOPE_MISMATCH_V1', b'ANIMEWALLPAPER_ACCOUNT_SCAN_SEEN_V1', b'ANIMEWALLPAPER_ACCOUNT_FORM_COMPOSITION_V1', b'ANIMEWALLPAPER_ACCOUNT_LIST_RESULT_FOCUS_V1', b'configure_verification_smoke', b'configure_account_transition_smoke', b'account-transition-status-unknown')):
            raise ValueError('account_list_artifact_required')


def require_favorite_list_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('favorite_list_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_FAVORITE_LIST_STATES_V1', b'ANIMEWALLPAPER_FAVORITE_LIST_MUTATION_V1', b'ANIMEWALLPAPER_FAVORITE_LIST_UNKNOWN_V1', b'ANIMEWALLPAPER_LOCAL_PAGE_FOCUS_V1', b'ANIMEWALLPAPER_FAVORITE_FORM_COMPOSITION_V1', b'ANIMEWALLPAPER_FAVORITE_MUTATION_FOCUS_V1', b'favorite_mutation_smoke_stats', b'favorite_list_smoke_control')):
            raise ValueError('favorite_list_artifact_required')


def require_grid_return_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('grid_return_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_GRID_VIEWER_RETURN_V2', b'resize_layout_smoke')):
            raise ValueError('grid_return_artifact_required')


def require_directory_read_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('directory_read_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_DIRECTORY_READ_ORDER_V2', b'directory_read_smoke_control')):
            raise ValueError('directory_read_artifact_required')


def require_history_list_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('history_list_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_HISTORY_LIST_STATES_V1', b'ANIMEWALLPAPER_HISTORY_CLEAR_NOTICE_V1', b'ANIMEWALLPAPER_HISTORY_CLEAR_UNKNOWN_V1', b'ANIMEWALLPAPER_LOCAL_PAGE_FOCUS_V1', b'ANIMEWALLPAPER_HISTORY_CLEAR_FOCUS_V1', b'history_list_smoke_control')):
            raise ValueError('history_list_artifact_required')


def require_viewer_artifact(binary, controlled=False):
    if binary.stat().st_size == 0:
        raise ValueError('account_viewer_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        markers=(b'M0_SMOKE_START', b'ANIMEWALLPAPER_VIEWER_ACCOUNT_WRITE_V1', b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1', b'configure_account_vote_smoke') if controlled else (b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_VIEWER_SELECTION_V1', b'ANIMEWALLPAPER_VIEWER_ACCOUNT_SCORE_V1', b'ANIMEWALLPAPER_VIEWER_WRITE_AVAILABILITY_V1')
        if any(body.find(marker) < 0 for marker in markers):
            raise ValueError('account_viewer_artifact_required')


def require_sample_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('account_samples_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_SAMPLES_V1', b'ANIMEWALLPAPER_ACCOUNT_PAGINATION_V2', b'ANIMEWALLPAPER_ACCOUNT_CONTINUATION_V2', b'ANIMEWALLPAPER_ACCOUNT_CONTINUOUS_V1', b'ANIMEWALLPAPER_ACCOUNT_CONTINUOUS_CAPACITY_V1', b'ANIMEWALLPAPER_UNVOTED_PROBE_V1', b'probe_account_pagination', b'probe_account_unvoted')):
            raise ValueError('account_samples_artifact_required')


def audit_image_tag(output):
    databases=list((output/'data').glob('*/wallpaper.sqlite3'))
    if len(databases)!=1:raise ValueError('image_tag_database_count_invalid')
    with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('image_tag_database_invalid')
        counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads')}
        favorites=db.execute('SELECT site,post_id FROM local_favorites ORDER BY site,post_id').fetchall()
        history=db.execute('SELECT site,post_id FROM view_history ORDER BY site,post_id').fetchall()
        if any(counts.values()) or favorites!=[('yandere',1270237)] or history!=favorites:
            raise ValueError('image_tag_unexpected_write')
        return {'passed':True,'counts':counts,'favorites':favorites,'history':history}


def require_image_tag_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('image_tag_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_IMAGE_TAG_SEARCH_V1', b'ANIMEWALLPAPER_VARIANT_CAPABILITY_V1', b'list_smoke_state')):
            raise ValueError('image_tag_artifact_required')


def require_search_actions_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('search_actions_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_SEARCH_ACTIONS_V1', b'ANIMEWALLPAPER_MAIN_LIST_FOCUS_V1', b'ANIMEWALLPAPER_MAIN_LIST_PENDING_FOCUS_V1', b'ANIMEWALLPAPER_FILTER_FORM_COMPOSITION_V1', b'ANIMEWALLPAPER_APPLY_SEARCH_FOCUS_V1', b'list_smoke_state')):
            raise ValueError('search_actions_artifact_required')


def require_download_submission_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('download_submission_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_DOWNLOAD_SUBMISSION_V1', b'ANIMEWALLPAPER_VIEWER_DOWNLOAD_RECORDS_V1', b'ANIMEWALLPAPER_VIEWER_PREFERENCE_RETURN_V1', b'configure_download_submission_smoke')):
            raise ValueError('download_submission_artifact_required')


def require_viewer_preview_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('viewer_preview_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_VIEWER_PREVIEW_RETRY_V1', b'configure_viewer_preview_smoke')):
            raise ValueError('viewer_preview_artifact_required')


def require_pagination_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('pagination_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_MAIN_PAGE_FOCUS_V1', b'pagination_fixture')):
            raise ValueError('pagination_artifact_required')


def require_download_list_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('download_list_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_DOWNLOAD_LIST_STATES_V1', b'ANIMEWALLPAPER_DOWNLOAD_POLL_FOCUS_V1', b'ANIMEWALLPAPER_DOWNLOAD_LONG_ENTRY_FOCUS_V1', b'ANIMEWALLPAPER_DOWNLOAD_PREVIOUS_PAGE_V1', b'ANIMEWALLPAPER_DOWNLOAD_ITEM_PRESENTATION_V1', b'ANIMEWALLPAPER_DOWNLOAD_ITEM_CAPTURE_V1', b'ANIMEWALLPAPER_DOWNLOAD_LANDING_POLL_V1', b'ANIMEWALLPAPER_DOWNLOAD_PATH_WHITESPACE_V1', b'ANIMEWALLPAPER_DOWNLOAD_INTEGER_V1', b'download_list_smoke_control')):
            raise ValueError('download_list_artifact_required')


def require_saved_drafts_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('saved_drafts_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_SAVED_DRAFTS_V1', b'ANIMEWALLPAPER_SAVED_WRITE_UNKNOWN_V1', b'ANIMEWALLPAPER_SAVED_FORM_COMPOSITION_V1', b'ANIMEWALLPAPER_SAVED_RESULT_FOCUS_V1', b'saved_drafts_smoke_state')):
            raise ValueError('saved_drafts_artifact_required')


def require_composition_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('composition_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_COMPOSITION_INPUT_V1', b'ANIMEWALLPAPER_TAG_POPUP_BOUNDS_V1', b'composition-popup-complete', b'input_smoke_state')):
            raise ValueError('composition_artifact_required')


def require_query_save_artifact(binary):
    if binary.stat().st_size == 0:
        raise ValueError('query_save_artifact_required')
    with binary.open('rb') as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as body:
        if any(body.find(marker) < 0 for marker in (b'M0_SMOKE_START', b'ANIMEWALLPAPER_QUERY_SAVE_ORDER_V1', b'query_save_smoke_state')):
            raise ValueError('query_save_artifact_required')


def audit_account_captures(root,captures):
    expected={'account-wide-light','account-wide-dark','account-narrow-light','account-narrow-dark'}
    if not isinstance(captures,list) or len(captures)!=4 or not all(isinstance(row,dict) and isinstance(row.get('capture'),str) for row in captures) or {row['capture'] for row in captures}!=expected:
        raise ValueError('account_capture_names_invalid')
    result=[]
    for row in captures:
        if set(row)!={'capture','width','height','bytes','sha256','geometry'} or any(type(row[key]) is not int or not 0<row[key]<=4096 for key in ('width','height')):
            raise ValueError('account_capture_receipt_invalid')
        path=root/(row['capture']+'.png')
        if root.is_symlink() or path.is_symlink() or not path.is_file() or not 0<path.stat().st_size<=64*1024*1024:
            raise ValueError('account_capture_file_invalid')
        body=path.read_bytes()
        if type(row['bytes']) is not int or row['bytes']!=len(body) or hashlib.sha256(body).hexdigest()!=row['sha256']:
            raise ValueError('account_capture_changed')
        from PIL import Image
        with Image.open(path) as image:
            if image.format!='PNG' or image.mode!='RGB' or image.size!=(row['width'],row['height']):raise ValueError('account_capture_image_invalid')
            image.load()
        box=row['geometry']
        if not isinstance(box,dict) or any(type(box.get(key)) not in (float,int) or not math.isfinite(box[key]) for key in ('viewportWidth','viewportHeight','dpr')) or not .5<=box['dpr']<=4 or abs(row['width']-box['viewportWidth']*box['dpr'])>2 or abs(row['height']-box['viewportHeight']*box['dpr'])>2:
            raise ValueError('account_capture_scale_invalid')
        result.append(row)
    sizes={row['capture']:row['width'] for row in result}
    if len({row['sha256'] for row in result})!=4 or any(sizes['account-wide-'+theme]<=sizes['account-narrow-'+theme] for theme in ('light','dark')):
        raise ValueError('account_capture_variants_not_observed')
    import PIL
    return {'passed':True,'pillow':PIL.__version__,'files':result,'scope':'Own visible WebKit composition only, not physical display capture.'}


def audit_account_previews(database,live=False):
    ids=[1270237] if live else list(range(973,1001))
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or db.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('account_preview_database_invalid')
        counts={table:db.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('account_mirror','sync_operations','downloads','local_favorites')}
        if counts!={'account_mirror':len(ids),'sync_operations':0,'downloads':0,'local_favorites':0}:
            raise ValueError('account_preview_unexpected_write')
        if db.execute("SELECT post_id,my_vote,favorite,needs_verification FROM account_mirror WHERE site='yandere' AND remote_user_id=101 ORDER BY post_id").fetchall()!=[(i,3,1,0) for i in ids]:
            raise ValueError('account_preview_mirror_changed')
        snapshots=db.execute('SELECT snapshot,snapshot_rating FROM account_mirror ORDER BY post_id').fetchall()
        expected=[{'site':'yandere','postId':i,'width':800,'height':600,'uploader':'合成缩略图','contentRating':'safe','aggregateScore':10,'tags':[]} for i in ids]
        if [json.loads(row[0]) for row in snapshots]!=expected or any(row[1]!='safe' for row in snapshots) or db.execute('SELECT count(*) FROM posts').fetchone()[0]!=0:
            raise ValueError('account_preview_metadata_changed')
    return {'passed':True,'integrity':'ok','foreign_key_errors':0,'business_counts':counts,'mirror_identity_votes_favorites_and_metadata_unchanged':True}


def valid_account_preview_live(receipt):
    value=receipt.get('accountPreview') if isinstance(receipt,dict) else None
    return (isinstance(value,dict) and set(value)=={'networkAttempts','networkBytes','width','height'}
        and all(type(v) is int for v in value.values()) and value['networkAttempts']==1
        and 0<value['networkBytes']<=512*1024 and 0<value['width']<=65536 and 0<value['height']<=65536
        and type(receipt.get('decoded')) is int and receipt.get('decoded')==1 and receipt.get('connection')=='synthetic-account-single-safe-real-anonymous-api-cdn')


def valid_sample_routes(routes):
    return routes == [1000,665115,1001,1270384,42,665115,665115,1270384,665115,1270384]


def valid_viewer_receipt(receipt,expected_write_checks=None):
    if not isinstance(receipt,dict) or not isinstance(receipt.get('alert'),str):return False
    try:value=json.loads(receipt['alert'])
    except ValueError:return False
    if expected_write_checks is None:return value=={'scoreChecks':19}
    return type(expected_write_checks) is int and 1<=expected_write_checks<=100 and isinstance(value,dict) \
        and type(value.get('viewerWriteChecks')) is int and value=={'viewerWriteChecks':expected_write_checks,'diagnostic':''}


def valid_sample_receipt(receipt, expected_write_checks=None):
    if not isinstance(receipt,dict) or not isinstance(receipt.get('alert'),str) or len(receipt['alert'])>1024:
        return False
    try:value=json.loads(receipt['alert'])
    except ValueError:return False
    return (expected_write_checks is None or isinstance(value,dict) and type(value.get('writeChecks')) is int and value['writeChecks']==expected_write_checks) and value in ({'unvotedChecks':8,'continuousChecks':9},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':0},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':10},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':13},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':14},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':15},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':17},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':18},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':20},
                     {'unvotedChecks':8,'continuousChecks':9,'writeChecks':22})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，不能指向用户数据目录")
    parser.add_argument('--expect-write-checks', type=int, help='账号样本／详情必须完成指定数量的合成写回交互，未启用写回UI不能通过')
    parser.add_argument("--scenario", choices=("image-tag-search", "account-previews-live", "account-previews", "import-readback", "export-directory-state", "viewer-favorite-state", "viewer-preview-retry", "download-submission", "selection-read-states", "identity", "account-verification", "account-sync-history", "account-viewer-selection", "account-samples", "layout", "search-actions", "pagination", "saved-reopen", "saved-reconcile", "saved-post-release", "account-list-states", "history-list-states", "directory-read-order", "grid-viewer-return", "favorite-list-states", "download-list-states", "saved-search-drafts", "composition-input", "composition-popup", "security-boundary", "query-save-order-success", "query-save-order-failure", "preview-errors", "download-progress"), default="identity")
    args = parser.parse_args()
    raise SystemExit(run(args.binary, args.output, args.scenario, args.expect_write_checks))
