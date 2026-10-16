"""独立XDG、JPEG／PNG任务与真实系统默认应用交接；只处理本批图片和进程。"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import struct
import subprocess
import time
import zlib
from check_desktop import require_unlocked_desktop


def digest(body):
    return hashlib.sha256(body).hexdigest()


def png():
    def chunk(kind, body):
        return struct.pack('!I',len(body))+kind+body+struct.pack('!I',zlib.crc32(kind+body))
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!2I5B',32,24,8,2,0,0,0))+chunk(b'IDAT',zlib.compress((b'\0'+b'\x70\xb0\xe0'*32)*24))+chunk(b'IEND',b'')


def prepare(output, reference):
    output.mkdir(parents=True,exist_ok=False,mode=0o700)
    for name in ['data','config','cache']:(output/name).mkdir(mode=0o700)
    app=json.loads(Path('src-tauri/tauri.conf.json').read_text())['identifier']
    data=output/'data'/app;data.mkdir(mode=0o700)
    directory=data/'saved-previews';directory.mkdir(mode=0o700)
    body=(reference/'reference.jpg').read_bytes()
    manifest=json.loads((reference/'checkpoint/manifest.json').read_text())
    binding=manifest['binding'];width,height=binding['dimensions']
    if not 0<len(body)<=8*1024*1024 or digest(body)!=binding['sha256'] or binding['format']!='jpeg':
        raise ValueError('reference_invalid')
    fixtures=[('jpeg','preview',1,'jpg',body,width,height),('png','original',2,'png',png(),32,24)]
    with closing(sqlite3.connect(data/'wallpaper.sqlite3')) as connection:
        # 仅全新测试库，使用实际迁移；不读取或修改日常库。
        migrations=sorted(Path('src-tauri/migrations').glob('*.sql'))
        for index,path in enumerate(migrations,1):
            if int(path.name.split('-')[0])!=index:raise ValueError('migration_gap')
            connection.executescript(path.read_text())
            connection.execute(f'PRAGMA user_version={index}')
        for image_format,variant,post,extension,body,width,height in fixtures:
            target=directory/f'yandere-{post}-{variant}.{extension}'
            with target.open('xb') as saved:saved.write(body)
            connection.execute("INSERT INTO downloads(site,post_id,destination,state,committed_bytes,expected_bytes,sha256,width,height,needs_verification,variant,format) VALUES('yandere',?,?,'completed',?,?,?,?,?,1,?,?)",(post,str(target),len(body),len(body),digest(body),width,height,variant,image_format))
        connection.commit()
    return data,fixtures


def viewer_pids():
    result=subprocess.run(['pgrep','-x','gwenview'],capture_output=True,text=True,check=False)
    if result.returncode not in (0,1):raise ValueError('viewer_inventory_failed')
    return {int(value) for value in result.stdout.split()}


def matches_batch_viewer(executable,arguments,environment,output,target):
    return executable.name=='gwenview' and (str(target).encode() in arguments or b'XDG_DATA_HOME='+str(output/'data').encode() in environment)


def observe_viewers(previous, output, target):
    found=[]
    for pid in viewer_pids()-previous:
        try:
            process=Path('/proc')/str(pid)
            executable=(process/'exe').resolve(strict=True)
            arguments=(process/'cmdline').read_bytes().split(b'\0')
            environment=(process/'environ').read_bytes().split(b'\0')
            owned=matches_batch_viewer(executable,arguments,environment,output,target)
            start_ticks=(process/'stat').read_text().rsplit(')',1)[1].split()[19]
            found.append({'pid':pid,'owned':owned,'exact_file_argument':str(target).encode() in arguments,'start_ticks':start_ticks})
        except (OSError,ValueError,IndexError):continue
    return found


def audit(data, fixtures):
    with closing(sqlite3.connect((data/'wallpaper.sqlite3').as_uri()+'?mode=ro',uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or connection.execute('PRAGMA foreign_key_check').fetchall():raise ValueError('database_invalid')
        rows=connection.execute('SELECT task_id,site,post_id,variant,destination,format,state,needs_verification,sha256,committed_bytes,expected_bytes,width,height,revision FROM downloads ORDER BY task_id').fetchall()
    if len(rows)!=2:raise ValueError('task_count')
    targets=[]
    for index,(row,(image_format,variant,post,extension,body,width,height)) in enumerate(zip(rows,fixtures),1):
        target=data/'saved-previews'/f'yandere-{post}-{variant}.{extension}'
        expected=(index,'yandere',post,variant,str(target),image_format,'completed',0,digest(body),len(body),len(body),width,height)
        if row[:13]!=expected or target.is_symlink() or not target.is_file() or target.stat().st_nlink!=1 or target.stat().st_size!=len(body) or target.read_bytes()!=body:raise ValueError('file_or_task_changed')
        targets.append(target)
    if list((data/'saved-previews').glob('.*.part')):raise ValueError('unexpected_partial')
    if set((data/'saved-previews').iterdir())!=set(targets):raise ValueError('unexpected_download_file')
    return {'task_count':2,'files_unchanged':True,'database_integrity':'ok','revisions':[row[13] for row in rows]}


def run(binary,output,reference,formats):
    desktop=require_unlocked_desktop();output=output.resolve();reference=reference.resolve()
    data,fixtures=prepare(output,reference)
    copied=output/'anime-wallpaper-smoke';shutil.copy2(binary,copied)
    report={'schema_version':1,'desktop':desktop,'binary_sha256':digest(copied.read_bytes()),'phases':[],'passed':False}
    environment=os.environ.copy();environment.update(GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1',XDG_DATA_HOME=str(output/'data'),XDG_CONFIG_HOME=str(output/'config'),XDG_CACHE_HOME=str(output/'cache'))
    for image_format in formats:
        require_unlocked_desktop();previous=viewer_pids()
        # 已有默认应用可能复用用户窗口；留待专门验收，不主动修改或关闭。
        if previous:raise ValueError('existing_viewer_blocks_isolated_validation')
        phase='download-open-system-'+image_format;environment['ANIMEWALLPAPER_SMOKE']=phase
        fixture=next(row for row in fixtures if row[0]==image_format)
        target=data/'saved-previews'/f'yandere-{fixture[2]}-{fixture[1]}.{fixture[3]}'
        viewers=[];timed_out=False
        with (output/(phase+'.log')).open('w+') as log:
            process=subprocess.Popen([str(copied)],env=environment,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
            try:
                until=time.monotonic()+75
                seen={}
                while process.poll() is None and time.monotonic()<until:
                    for viewer in observe_viewers(previous,output,target):seen[(viewer['pid'],viewer['start_ticks'])]=viewer
                    time.sleep(.1)
                viewers=list(seen.values())
                if process.poll() is None:timed_out=True
            finally:
                try:os.killpg(process.pid,signal.SIGTERM)
                except ProcessLookupError:pass
                try:process.wait(timeout=5)
                except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
            log.seek(0);rows=[json.loads(line.removeprefix('M0_SMOKE ')) for line in log if line.startswith('M0_SMOKE ')]
        # 只向归属证据匹配本批的新增viewer发信号；不关闭已存在或未知归属进程。
        for viewer in viewers:
            current=next((item for item in observe_viewers(previous,output,target) if (item['pid'],item['start_ticks'])==(viewer['pid'],viewer['start_ticks'])),None)
            if viewer['owned'] and current and current['owned']:
                try:os.kill(viewer['pid'],signal.SIGTERM)
                except ProcessLookupError:pass
        until=time.monotonic()+5
        while any(viewer['pid'] in viewer_pids() for viewer in viewers if viewer['owned']) and time.monotonic()<until:time.sleep(.1)
        cleaned=all(viewer['pid'] not in viewer_pids() for viewer in viewers if viewer['owned'])
        passed=not timed_out and process.returncode==0 and len(rows)==1 and rows[0].get('passed') is True and rows[0].get('stage')==phase+'-complete' and bool(viewers) and all(viewer['owned'] and viewer['exact_file_argument'] for viewer in viewers) and cleaned
        report['phases'].append({'format':image_format,'passed':passed,'receipt':rows[0] if len(rows)==1 else None,'exit_code':process.returncode,'timed_out':timed_out,'viewers':viewers,'owned_viewers_closed':cleaned,'audit':audit(data,fixtures)})
        if not passed:break
    report['passed']=len(report['phases'])==len(formats) and all(phase['passed'] for phase in report['phases'])
    report['limits']=['真实默认应用进程与精确文件参数，非正文呈现／实体输入验收。','PNG为合成夹具；JPEG为本批已有Safe参考，不发源站请求。','仅当前Linux／KDE与Gwenview关联，不代表其他默认应用或平台。']
    (output/'summary.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'passed':report['passed'],'phases':[(phase['format'],phase['passed']) for phase in report['phases']]},ensure_ascii=False))
    return 0 if report['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--reference',type=Path,required=True)
    parser.add_argument('--format',choices=['jpeg','png','both'],default='both')
    args=parser.parse_args();raise SystemExit(run(args.binary,args.output,args.reference,['png','jpeg'] if args.format=='both' else [args.format]))
