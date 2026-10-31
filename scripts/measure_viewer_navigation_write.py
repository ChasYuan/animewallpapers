"""新XDG验证详情页本地写入期间的导航／失败／关闭顺序，支持保留修复前反例。"""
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
SOURCES=('scripts/measure_viewer_navigation_write.py','scripts/webview-viewer-navigation-write.js','src-tauri/src/lib.rs','src/lib/ImageViewer.svelte','src/lib/text.ts','src-tauri/fixtures/yandere-safe.json')
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def audit(root,mode,red=False):
    ids=[item['id'] for item in json.loads(Path('src-tauri/fixtures/yandere-safe.json').read_text())]
    with closing(sqlite3.connect((root/'data'/APP/'wallpaper.sqlite3').as_uri()+'?mode=ro',uri=True)) as db:
        if db.execute('PRAGMA quick_check').fetchone()!=('ok',) or db.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('navigation_database_invalid')
        expected=({ids[0]} if mode.endswith('success') else set()) if red else set(ids[:2] if mode.endswith('success') else ids[:1])
        favorite_rows=db.execute('SELECT site,post_id FROM local_favorites').fetchall()
        history_rows=db.execute('SELECT site,post_id FROM view_history').fetchall()
        expected_history=set(ids[:2] if red or mode.endswith('success') else ids[:1])
        if len(favorite_rows)!=len(expected) or set(favorite_rows)!={('yandere',id) for id in expected} or len(history_rows)!=len(expected_history) or set(history_rows)!={('yandere',id) for id in expected_history}:raise ValueError('navigation_wrong_write_or_history')
        if any(db.execute('SELECT count(*) FROM '+table).fetchone()!=(0,) for table in ('account_mirror','sync_operations','downloads')):raise ValueError('navigation_unrelated_write')
    return {'passed':True,'favorites':sorted(expected),'view_history':sorted(expected_history),'queued_close_did_not_visit_third':ids[2] not in expected_history,'unrelated_business_unchanged':True}
def run(binary,output,red=False):
    runtime=Path('.tools/runtime').resolve(strict=True);binary=binary.resolve(strict=True);output=output.resolve()
    if output.parent!=runtime or not output.name.startswith('viewer-navigation-write-'):raise ValueError('dedicated_navigation_fixture_required')
    body=binary.read_bytes()
    if b'M0_SMOKE_START' not in body or Path('scripts/webview-viewer-navigation-write.js').read_bytes() not in body:raise ValueError('matching_navigation_smoke_binary_required')
    desktop=require_unlocked_desktop();output.mkdir(mode=0o700,exist_ok=False)
    fixed=output/'anime-wallpaper-smoke';shutil.copy2(binary,fixed)
    result={'passed':False,'expected_red':red,'desktop':desktop,'binary_sha256':sha(fixed),'source_sha256':{},'phases':[]}
    for name in SOURCES:
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(name,target);result['source_sha256'][name]=sha(target)
    try:
        for mode in ('viewer-navigation-write-success','viewer-navigation-write-failure'):
            root=output/('success' if mode.endswith('success') else 'failure');root.mkdir(mode=0o700)
            env=dict(os.environ,GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
            for key,name in [('XDG_DATA_HOME','data'),('XDG_CONFIG_HOME','config'),('XDG_CACHE_HOME','cache')]:
                (root/name).mkdir(mode=0o700);env[key]=str(root/name)
            phase=launch(fixed,root,env,mode)
            if red:
                suffix='navigation_early' if mode.endswith('success') else 'navigation_lost_failure'
                phase['red_reproduced']=phase['exit_code']==1 and phase['receipt'] and phase['receipt'].get('passed') is False and phase['receipt'].get('stage')==mode+'-pending-'+suffix
            result['phases'].append(phase)
            if not (phase.get('red_reproduced') if red else phase['passed']):raise ValueError('navigation_expected_result_missing')
            phase['audit']=audit(root,mode,red)
        result['passed']=True
    except (OSError,ValueError,sqlite3.Error) as error:result['error']={'type':type(error).__name__,'reason':str(error)}
    result['source_unchanged']=all(sha(Path(name))==value for name,value in result['source_sha256'].items());result['passed']=result['passed'] and result['source_unchanged']
    (output/'report.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n');return result
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'));p.add_argument('--output',type=Path,required=True);p.add_argument('--expect-red',action='store_true')
    args=p.parse_args();r=run(args.binary,args.output,args.expect_red);print(json.dumps(r,ensure_ascii=False,indent=2));raise SystemExit(0 if r['passed'] else 1)
