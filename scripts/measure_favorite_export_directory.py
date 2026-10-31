"""专属XDG验证收藏导出原生目录选择、取消、默认恢复和重启；不操作日常数据。"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
from check_desktop import require_unlocked_desktop
from measure_recovery_selection import launch

APP = 'io.github.ChasYuan.animewallpaper'


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def exports(output):
    result = {}
    for folder in (output/'data'/APP/'collection-exports', output/'data/favorite-export-selection-smoke'):
        if folder.exists():
            if folder.is_symlink(): raise ValueError('linked_export_directory')
            for path in folder.iterdir():
                if path.name == 'keep-user-data.json': continue
                if path.is_symlink() or not path.is_file() or not path.name.startswith('local-favorites-v1-') or path.suffix != '.json':
                    raise ValueError('uncommitted_export_residue')
                body = path.read_bytes()
                if not 0 < len(body) <= 16*1024*1024: raise ValueError('export_size')
                value = json.loads(body)
                if set(value) != {'format','version','items'} or value['format'] != 'anime-wallpaper.local-favorites' or type(value['version']) is not int or value['version'] != 1 or len(value['items']) != 31:
                    raise ValueError('export_structure')
                keys = {(item['site'],item['postId']) for item in value['items']}
                if keys != {('yandere',index) for index in range(1,31)} | {('konachan',30)}:
                    raise ValueError('export_scope')
                if any(set(item) != {'site','postId','width','height','uploader','contentRating','aggregateScore','tags'} for item in value['items']):
                    raise ValueError('export_private_fields')
                if sum(item['contentRating']=='unknown' for item in value['items']) != 15:
                    raise ValueError('hidden_rating_omitted')
                if os.name == 'posix' and path.stat().st_mode & 0o777 != 0o600: raise ValueError('export_permissions')
                result[str(path.relative_to(output))] = digest(path)
    if len(set(result.values())) > 1: raise ValueError('changed_export_bytes')
    return result


def run(binary, output):
    runtime = Path('.tools/runtime').resolve(strict=True)
    output = output.resolve()
    if output.parent != runtime or not output.name.startswith('favorite-export-directory-'):
        raise ValueError('dedicated_export_fixture_required')
    binary = binary.resolve(strict=True)
    body = binary.read_bytes()
    if b'M0_SMOKE_START' not in body or b'favorites-export-directory-save' not in body:
        raise ValueError('export_smoke_binary_required')
    desktop = require_unlocked_desktop()
    output.mkdir(exist_ok=False, mode=0o700)
    fixed = output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    result = {'passed':False,'desktop':desktop,'binary_sha256':digest(fixed),'phases':[],'source_sha256':{}}
    names = ('scripts/measure_favorite_export_directory.py','scripts/webview-favorite-export-directory.js','src-tauri/src/favorite_export.rs','src-tauri/src/lib.rs','src-tauri/src/platform.rs','src-tauri/src/storage.rs','src-tauri/src/storage/export.rs','src-tauri/src/storage/export_file.rs','src-tauri/src/downloads/directory.rs','src/lib/LocalFavorites.svelte','src/lib/contracts.ts','src/lib/text.ts','src-tauri/Cargo.lock')
    for name in names:
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);result['source_sha256'][name]=digest(target)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    selected=output/'data/favorite-export-selection-smoke';selected.mkdir(mode=0o750);selected.chmod(0o750)
    sentinel=selected/'keep-user-data.json';sentinel.write_bytes(b'keep user data')
    try:
        previous={}
        for mode,count in [('save',3),('cancel',3),('restore',4)]:
            phase=launch(fixed,output,env,'favorites-export-directory-'+mode)
            result['phases'].append(phase)
            if not phase['passed']: raise ValueError('export_gui_phase_failed')
            current=exports(output)
            if len(current)!=count or any(current.get(name)!=sha for name,sha in previous.items()): raise ValueError('previous_export_changed')
            if sentinel.read_bytes()!=b'keep user data' or selected.stat().st_mode & 0o777 != 0o750: raise ValueError('user_data_or_directory_permissions_changed')
            previous=current
        database=output/'data'/APP/'wallpaper.sqlite3'
        with closing(sqlite3.connect(database.as_uri()+'?mode=ro',uri=True)) as db:
            if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall(): raise ValueError('export_database_invalid')
            if db.execute('SELECT count(*) FROM local_favorites').fetchone()!=(31,) or any(db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,) for table in ('account_mirror','sync_operations','downloads')): raise ValueError('export_business_changed')
        result['audit']={'passed':True,'exports':previous,'files':4,'external_files':2,'default_files':2,'items_per_file':31,'unknown_per_file':15,'original_files_and_sentinel_preserved':True,'private_files_and_existing_directory_mode_preserved':True,'database_integrity':'ok','no_account_sync_or_download_records':True}
        result['passed']=True
    except (OSError,ValueError,sqlite3.Error) as error:
        result['error']={'type':type(error).__name__,'reason':str(error)}
    result['source_unchanged']=all(digest(Path(name))==sha for name,sha in result['source_sha256'].items())
    result['passed']=result['passed'] and result['source_unchanged']
    (output/'report.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
    return result


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();report=run(args.binary,args.output);print(json.dumps(report,ensure_ascii=False,indent=2));raise SystemExit(0 if report['passed'] else 1)
