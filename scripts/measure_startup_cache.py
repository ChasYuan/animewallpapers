"""仅本项目专属合成文件的页缓存驻留／非驻留对照，不清系统缓存或接触日常库。"""
import argparse
import ctypes
import hashlib
import json
import mmap
import math
import os
from pathlib import Path
import shutil
import statistics
import stat
import subprocess
import sys

MAX_BYTES=64*1024*1024
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def residency(fd):
    size=os.fstat(fd).st_size;page=os.sysconf('SC_PAGE_SIZE')
    if not 0<size<=MAX_BYTES or size%page:raise ValueError('cache_file_size_or_alignment')
    view=mmap.mmap(fd,size,access=mmap.ACCESS_COPY)
    try:
        anchor=ctypes.c_char.from_buffer(view);address=ctypes.addressof(anchor);del anchor
        flags=(ctypes.c_ubyte*((size+page-1)//page))()
        libc=ctypes.CDLL(None,use_errno=True);libc.mincore.argtypes=[ctypes.c_void_p,ctypes.c_size_t,ctypes.POINTER(ctypes.c_ubyte)];libc.mincore.restype=ctypes.c_int
        if libc.mincore(ctypes.c_void_p(address),size,flags)!=0:raise OSError(ctypes.get_errno(),'mincore_failed')
        resident=sum(value&1 for value in flags)
        return {'pages':len(flags),'resident_pages':resident,'resident_fraction':resident/len(flags),'bytes':size,'page_size':page}
    finally:view.close()
def proof_satisfies(mode,value):
    if mode not in ('warm','file-cache-nonresident') or type(value.get('pages')) is not int or value['pages']<=0 or type(value.get('resident_pages')) is not int or not 0<=value['resident_pages']<=value['pages']:return False
    ratio=value['resident_pages']/value['pages']
    if type(value.get('resident_fraction')) not in (int,float) or value['resident_fraction']!=ratio:return False
    return ratio>=.99 if mode=='warm' else ratio<=.01
def prepare_cache(path,root,mode):
    path=path.absolute();root=root.resolve(strict=True)
    if path.is_symlink() or path.resolve(strict=True)!=path or path.parent.parent!=root:raise ValueError('cache_fixture_path_scope')
    fd=os.open(path,os.O_RDWR|os.O_NOFOLLOW|os.O_CLOEXEC)
    try:
        before=os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or before.st_nlink!=1 or before.st_uid!=os.getuid() or not 0<before.st_size<=MAX_BYTES:raise ValueError('cache_fixture_ownership_or_budget')
        os.fsync(fd)
        if mode=='warm':
            while os.read(fd,1024*1024):pass
        elif mode=='file-cache-nonresident':os.posix_fadvise(fd,0,before.st_size,os.POSIX_FADV_DONTNEED)
        else:raise ValueError('cache_mode_invalid')
        observed=residency(fd);after=path.stat()
        if (before.st_dev,before.st_ino,before.st_size,before.st_mtime_ns)!=(after.st_dev,after.st_ino,after.st_size,after.st_mtime_ns):raise ValueError('cache_fixture_changed')
        if not proof_satisfies(mode,observed):raise ValueError('cache_precondition_not_met')
        return observed
    finally:os.close(fd)
def validate_receipt(value,mib,operation,source_sha):
    if operation not in ('prepare','open'):raise ValueError('cache_probe_operation_invalid')
    keys={'passed','payloadMiB','sourceBytes','openMs','settingsSafe','payloadBytesPreserved','integrity','sidecarAndTemporaryResidue','sourceSha256'}
    if not isinstance(value,dict) or set(value)!=keys or value['passed'] is not True or type(value['payloadMiB']) is not int or value['payloadMiB']!=mib or value['payloadBytesPreserved'] is not True or value['settingsSafe'] is not True or value['integrity']!='ok' or value['sidecarAndTemporaryResidue'] is not False or type(value['sourceBytes']) is not int or not 0<value['sourceBytes']<=MAX_BYTES or value['sourceSha256']!=source_sha:raise ValueError('cache_probe_receipt_invalid')
    elapsed=value['openMs']
    if operation=='prepare':valid=elapsed is None
    else:valid=type(elapsed) in (int,float) and math.isfinite(elapsed) and 0<=elapsed<=20000
    if not valid:raise ValueError('cache_probe_timing_invalid')
    return value
def command(binary,root,mib,operation):
    result=subprocess.run([str(binary),operation,str(root),str(mib)],env={**os.environ,'TMPDIR':str(root/'temp')},capture_output=True,text=True,timeout=20,check=False)
    if result.returncode or len(result.stdout)>8192 or result.stderr:raise ValueError('cache_probe_process_failed')
    value=validate_receipt(json.loads(result.stdout),mib,operation,sha(Path('src-tauri/examples/startup_cache_probe.rs')))
    if list((root/'temp').iterdir()):raise ValueError('cache_preflight_temporary_residue')
    return value
def run(binary,output,scales):
    if sys.platform!='linux' or not hasattr(os,'posix_fadvise'):raise ValueError('linux_file_advice_required')
    if any(os.environ.get(key) for key in ('LD_PRELOAD','LD_LIBRARY_PATH')):raise ValueError('loader_override_present')
    runtime=Path('.tools/runtime').resolve(strict=True);output=output.resolve();binary=binary.resolve(strict=True)
    if output.parent!=runtime or not output.name.startswith('startup-cache-') or output.exists():raise ValueError('fresh_cache_fixture_root_required')
    if not scales or len(set(scales))!=len(scales) or any(type(value) is not int or value not in (1,32,61) for value in scales):raise ValueError('cache_scales_invalid')
    output.mkdir(mode=0o700);(output/'temp').mkdir(mode=0o700);fixed=output/'startup-cache-probe';shutil.copy2(binary,fixed)
    report={'passed':False,'binary_sha256':sha(fixed),'source_sha256':{},'kernel':os.uname().release,'machine':os.uname().machine,'cases':[],
            'scope':'Fixed Release Database::open including private preflight, same deterministic incompressible SQLite source per size; mincore pre-open snapshot only, not physical cold disk/GUI startup, no frozen budget.'}
    for name in ('src-tauri/examples/startup_cache_probe.rs','scripts/measure_startup_cache.py','src-tauri/src/storage.rs','src-tauri/src/storage/startup.rs','src-tauri/src/storage/mirror.rs','src-tauri/src/storage/sync_queue.rs','src-tauri/src/storage/download_tasks.rs','src-tauri/Cargo.lock'):
        source=Path(name)
        target=output/'sources'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(source,target);report['source_sha256'][name]=sha(target)
    try:
        for mib in scales:
            prepared=command(fixed,output,mib,'prepare');path=output/f'payload-{mib}MiB/database.sqlite3';fingerprint=sha(path);before=path.stat()
            identity=(before.st_dev,before.st_ino,before.st_size,before.st_mtime_ns)
            case={'payload_mib':mib,'source_bytes':path.stat().st_size,'allocated_bytes':path.stat().st_blocks*512,'sha256':fingerprint,'samples':[]};report['cases'].append(case)
            for pair in range(3):
                for mode in (('warm','file-cache-nonresident') if pair%2==0 else ('file-cache-nonresident','warm')):
                    proof=prepare_cache(path,output,mode)
                    result=command(fixed,output,mib,'open')
                    after=path.stat()
                    if result['sourceBytes']!=prepared['sourceBytes'] or sha(path)!=fingerprint or list(path.parent.iterdir())!=[path] or (after.st_dev,after.st_ino,after.st_size,after.st_mtime_ns)!=identity:raise ValueError('cache_source_or_sidecars_changed')
                    case['samples'].append({'pair':pair,'mode':mode,'pre_open_residency':proof,'probe':result})
            case['median_open_ms']={mode:statistics.median(row['probe']['openMs'] for row in case['samples'] if row['mode']==mode) for mode in ('warm','file-cache-nonresident')}
            case['max_open_ms']=max(row['probe']['openMs'] for row in case['samples']);case['within_candidate_1s']=case['max_open_ms']<1000
        report['passed']=True
    except (ValueError,OSError,subprocess.SubprocessError) as error:report['error']={'type':type(error).__name__,'reason':str(error)}
    report['source_unchanged']=all(sha(Path(name))==value for name,value in report['source_sha256'].items());report['passed']=report['passed'] and report['source_unchanged']
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n');return report
if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/examples/startup_cache_probe'));parser.add_argument('--output',type=Path,required=True);parser.add_argument('--scales',default='1')
    args=parser.parse_args();report=run(args.binary,args.output,[int(value) for value in args.scales.split(',')]);print(json.dumps(report,ensure_ascii=False,indent=2));raise SystemExit(0 if report['passed'] else 1)
