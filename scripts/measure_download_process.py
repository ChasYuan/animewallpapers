"""实际子进程部分写盘／文件提交／发布未清理后的KDE恢复，使用合成JPEG与独立XDG。"""
import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
from check_desktop import require_unlocked_desktop


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def row(database):
    with closing(sqlite3.connect(database.as_uri()+'?mode=ro', uri=True)) as connection:
        if connection.execute('PRAGMA quick_check').fetchall() != [('ok',)] or connection.execute('PRAGMA foreign_key_check').fetchall():
            raise ValueError('crash_database_integrity')
        rows=connection.execute('SELECT task_id,state,expected_bytes,committed_bytes,sha256,needs_verification,error_code,revision FROM downloads').fetchall()
    if len(rows)!=1:
        raise ValueError('crash_task_count')
    return rows[0]


def run(binary, fixture_binary, output):
    desktop=require_unlocked_desktop()
    output=output.resolve();output.mkdir(parents=True,exist_ok=False,mode=0o700)
    app=json.loads(Path('src-tauri/tauri.conf.json').read_text())['identifier']
    copied=output/'anime-wallpaper-smoke';shutil.copy2(binary,copied)
    fixture=output/'file-writer-test';shutil.copy2(fixture_binary,fixture)
    report={'schema_version':1,'desktop':desktop,'binary_sha256':sha(copied),'fixture_binary_sha256':sha(fixture),'passed':False,'cases':[], 'limits':['本批32×24合成JPEG，经过真正FileTransaction专用写盘线程；没有源站传输、账号或日常数据。','子进程std::process::exit绕过Rust析构，published点为cfg(test)专属钩子；不是断电、SIGKILL或所有平台验收。','可见DOM自动操作，不替代实体输入或图片呈现／性能预算。']}
    for mode in ['partial','committed','published']:
        base=output/('animewallpaper-download-process-'+mode);base.mkdir(mode=0o700)
        for name in ['data','cache','config']:(base/name).mkdir(mode=0o700)
        data=base/'data'/app;data.mkdir(mode=0o700)
        environment=os.environ.copy();environment.update(ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH=str(data),ANIMEWALLPAPER_TEST_DOWNLOAD_CRASH_MODE=mode)
        seeded=subprocess.run([str(fixture),'--exact','downloads::crash_tests::crash_writer_child','--nocapture'],env=environment,capture_output=True,text=True,timeout=15)
        (base/'fixture.log').write_text(seeded.stdout+seeded.stderr)
        receipts=[json.loads(line.removeprefix('DOWNLOAD_CRASH_FIXTURE ')) for line in seeded.stderr.splitlines() if line.startswith('DOWNLOAD_CRASH_FIXTURE ')]
        case={'mode':mode,'fixture_exit_code':seeded.returncode,'fixture_receipt':receipts[0] if len(receipts)==1 else None,'phases':[],'passed':False}
        report['cases'].append(case)
        if seeded.returncode!=(86 if mode=='published' else 0) or len(receipts)!=1:break
        receipt=receipts[0];body=data/'crash-fixture.jpg';database=data/'wallpaper.sqlite3';directory=data/'saved-previews'
        target=directory/'yandere-1-preview.jpg';partial=directory/'.download-task-1.part'
        before=row(database)
        expected=body.stat().st_size
        valid=receipt['mode']==mode and receipt['taskId']==1 and receipt['expectedBytes']==expected and receipt['sha256']==sha(body) and before[0]==1 and before[1]=='transferring' and before[2]==expected and before[3]==0 and before[4]==sha(body)
        if mode=='partial':valid=valid and not target.exists() and partial.read_bytes()==body.read_bytes()[:expected//2] and receipt['writtenBytes']==expected//2
        else:valid=valid and target.is_file() and sha(target)==sha(body)
        if mode=='published':valid=valid and partial.is_file() and (target.stat().st_dev,target.stat().st_ino)==(partial.stat().st_dev,partial.stat().st_ino) and target.stat().st_nlink==2
        if mode=='committed':valid=valid and not partial.exists()
        case['before_gui']={'valid':valid,'state':before[1],'expected_bytes':expected,'partial_bytes':partial.stat().st_size if partial.exists() else None,'target_exists':target.exists(),'target_links':target.stat().st_nlink if target.exists() else None}
        if not valid:break
        other=directory/'.download-task-999.part';other.write_bytes(b'other-task-preserve')
        note=directory/'user-note.txt';note.write_bytes(b'user-file-preserve')
        protected={path:sha(path) for path in [body,other,note]}
        environment=os.environ.copy();environment.update(GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1',XDG_DATA_HOME=str(base/'data'),XDG_CONFIG_HOME=str(base/'config'),XDG_CACHE_HOME=str(base/'cache'))
        for reopen in [False,True]:
            require_unlocked_desktop()
            phase='download-process-'+mode+('-reopen' if reopen else '')
            environment['ANIMEWALLPAPER_SMOKE']=phase;timed_out=False
            with (base/(phase+'.log')).open('w+') as log:
                process=subprocess.Popen([str(copied)],env=environment,stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
                try:
                    process.wait(timeout=75)
                except subprocess.TimeoutExpired:
                    timed_out=True
                finally:
                    try:os.killpg(process.pid,signal.SIGTERM)
                    except ProcessLookupError:pass
                    try:process.wait(timeout=5)
                    except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
                log.seek(0);rows=[json.loads(line.removeprefix('M0_SMOKE ')) for line in log if line.startswith('M0_SMOKE ')]
            found=row(database)
            file_ok=not target.exists() if mode=='partial' else target.is_file() and sha(target)==receipt['sha256'] and target.stat().st_nlink==1
            state_ok=found[0]==1 and found[1]==('paused' if mode=='partial' else 'completed') and not found[5] and (mode!='partial' or found[6]=='file_missing') and found[2]==expected and found[4]==receipt['sha256']
            kept=all(path.is_file() and sha(path)==digest for path,digest in protected.items())
            passed=not timed_out and process.returncode==0 and len(rows)==1 and rows[0].get('passed') is True and rows[0].get('stage')==phase+'-complete' and file_ok and state_ok and kept and not partial.exists()
            case['phases'].append({'phase':phase,'passed':passed,'exit_code':process.returncode,'timed_out':timed_out,'receipt':rows[0] if len(rows)==1 else None,'state':found[1],'revision':found[7],'originals_preserved':kept,'file_valid':file_ok,'owned_partial_removed':not partial.exists()})
            if not passed:break
        case['passed']=len(case['phases'])==2 and all(phase['passed'] for phase in case['phases'])
        if not case['passed']:break
    report['passed']=len(report['cases'])==3 and all(case['passed'] for case in report['cases'])
    (output/'summary.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'passed':report['passed'],'cases':[(case['mode'],case['passed']) for case in report['cases']]},ensure_ascii=False))
    return 0 if report['passed'] else 1


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--fixture-binary',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();raise SystemExit(run(args.binary,args.fixture_binary,args.output))
