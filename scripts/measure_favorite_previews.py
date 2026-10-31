"""全新XDG中验证按需收藏缩略图、分页取消、窄窗和重启，不访问源站。"""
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

APP='io.github.ChasYuan.animewallpaper'
SOURCES=('scripts/measure_favorite_previews.py','scripts/webview-favorite-previews.js','scripts/webview-favorite-previews-live.js','src-tauri/src/lib.rs','src-tauri/src/resources.rs','src-tauri/src/resources/favorites.rs','src-tauri/src/providers/lookup.rs','src-tauri/src/storage.rs','src-tauri/src/storage/favorites.rs','src-tauri/src/storage/ipc_integer.rs','src-tauri/src/core.rs','src-tauri/Cargo.lock','src/App.svelte','src/lib/LocalFavorites.svelte','src/lib/favorite-previews.ts','src/lib/Preview.svelte','src/lib/text.ts','src/app.css')
def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def audit(output,live=False):
    root=output/'data'/APP
    with closing(sqlite3.connect((root/'wallpaper.sqlite3').as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('thumbnail_database_invalid')
        keys=db.execute('SELECT site,post_id FROM local_favorites').fetchall()
        expected={('yandere',id) for id in [1270237,*range(1,26)]}|{('konachan',1270237)}
        if live:expected={('yandere',1270237)}
        if len(keys)!=len(expected) or set(keys)!=expected:raise ValueError('thumbnail_favorites_changed')
        rows=db.execute('SELECT width,height,aggregate_score,uploader FROM posts').fetchall()
        if len(rows)!=len(expected) or any(row!=(100,200,5,'收藏缩略图夹具') for row in rows):raise ValueError('thumbnail_metadata_changed')
        if any(db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,) for table in ('account_mirror','sync_operations','downloads','view_history')):raise ValueError('thumbnail_business_write')
    return {'passed':True,'favorites':len(expected),'post_metadata':len(expected),'cross_site_identity_preserved':not live,'remote_metadata_not_written':True,'no_account_sync_download_or_view_history':True,'integrity':'ok'}
def run(binary,output,live=False):
    runtime=Path('.tools/runtime').resolve(strict=True);output=output.resolve();binary=binary.resolve(strict=True)
    if output.parent!=runtime or not output.name.startswith('favorite-previews-'):raise ValueError('dedicated_preview_fixture_required')
    body=binary.read_bytes()
    if b'M0_SMOKE_START' not in body or b'__FAVORITE_PREVIEW_MODE__' not in body:raise ValueError('thumbnail_smoke_binary_required')
    if live and b'favorite-single-safe-live-api-cdn-preview' not in body:raise ValueError('thumbnail_live_smoke_binary_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    result={'passed':False,'desktop':desktop,'binary_sha256':digest(fixed),'source_sha256':{},'phases':[]}
    for name in SOURCES:
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);result['source_sha256'][name]=digest(target)
    env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
        (output/name).mkdir(mode=0o700);env[key]=str(output/name)
    try:
        for mode in (('favorite-thumbnails-live',) if live else ('favorite-thumbnails','favorite-thumbnails-restore')):
            phase=launch(fixed,output,env,mode);result['phases'].append(phase)
            if not phase['passed']:raise ValueError('thumbnail_gui_phase_failed')
            result['audit']=audit(output,live)
        result['passed']=True
    except (ValueError,OSError,sqlite3.Error) as error:result['error']={'type':type(error).__name__,'reason':str(error)}
    result['source_unchanged']=all(digest(Path(name))==sha for name,sha in result['source_sha256'].items());result['passed']=result['passed'] and result['source_unchanged']
    (output/'report.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n');return result
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));p.add_argument('--output',type=Path,required=True);p.add_argument('--live',action='store_true')
    args=p.parse_args();result=run(args.binary,args.output,args.live);print(json.dumps(result,ensure_ascii=False,indent=2));raise SystemExit(0 if result['passed'] else 1)
