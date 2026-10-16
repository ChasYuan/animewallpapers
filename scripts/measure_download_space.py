"""只在私有用户/挂载/网络namespace的小tmpfs验证实际空间／只读故障；不触及宿主挂载。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys

TEST='downloads::manager::space_tests::real_tmpfs_full_pauses_and_explicit_retry_survives_restart'
PRESSURES=('bytes','inodes','midwrite','readonly')
MIDWRITE_PROTOCOL='ANIMEWALLPAPER_TMPFS_MIDWRITE_V1'
READONLY_PROTOCOL='ANIMEWALLPAPER_TMPFS_READONLY_V1'


def readonly_proof(receipt):
    proof=receipt.get('readonly')
    if not isinstance(proof,dict) or proof.get('protocol')!=READONLY_PROTOCOL:return False
    fields=('errno','filesystem_bytes','available_bytes_at_failure','free_inodes_at_failure')
    return all(type(proof.get(key)) is int for key in fields) \
        and proof['errno']==30 and proof['filesystem_bytes']==receipt.get('filesystem_bytes') \
        and 4096<proof['available_bytes_at_failure']<proof['filesystem_bytes']<=512*1024 \
        and proof['free_inodes_at_failure']>0 \
        and all(proof.get(key) is True for key in ('target_identity_preserved','read_only_probe_failed','read_write_restored'))


def midwrite_proof(receipt):
    proof=receipt.get('midwrite')
    if not isinstance(proof,dict) or proof.get('protocol')!=MIDWRITE_PROTOCOL:return False
    fields=('first_chunk_written_bytes','partial_file_bytes','filesystem_bytes',
            'available_before_pressure','available_bytes_at_failure','free_inodes_at_failure','filled_bytes','errno')
    return all(type(proof.get(key)) is int for key in fields) \
        and proof['first_chunk_written_bytes']==proof['partial_file_bytes']==65536 \
        and proof['filesystem_bytes']==receipt.get('filesystem_bytes') \
        and 0<proof['filesystem_bytes']<=512*1024 \
        and 65536<=proof['available_before_pressure']<proof['filesystem_bytes'] \
        and proof['available_bytes_at_failure']==0 and proof['errno']==28 \
        and 0<proof['filled_bytes']<proof['filesystem_bytes'] \
        and type(receipt.get('body_bytes')) is int and 65536<receipt['body_bytes']<proof['filesystem_bytes']


def require_test_binary(binary,pressure='bytes'):
    with binary.open('rb') as source:
        import mmap
        if not os.fstat(source.fileno()).st_size:raise ValueError('dedicated_test_binary_required')
        with mmap.mmap(source.fileno(),0,access=mmap.ACCESS_READ) as data:
            if data.find(TEST.encode())<0:raise ValueError('dedicated_test_binary_required')
            if pressure=='midwrite' and data.find(MIDWRITE_PROTOCOL.encode())<0:
                raise ValueError('midwrite_test_binary_required')
            if pressure=='readonly' and data.find(READONLY_PROTOCOL.encode())<0:
                raise ValueError('readonly_test_binary_required')


def namespace_proof(recorded,current,uid_map,euid):
    fields=uid_map.split()
    if type(euid) is not int or euid!=0 or len(fields)!=3 or fields[0]!='0' or fields[2]!='1' \
            or not fields[1].isdigit() or set(recorded)!={'mnt','net'} or set(current)!={'mnt','net'} \
            or any(not isinstance(current[name],str) or not isinstance(recorded[name],str) or current[name]==recorded[name] for name in recorded):
        raise ValueError('private_namespace_required')


def child(root,binary,pressure='bytes'):
    if pressure not in PRESSURES:raise ValueError('unsupported_space_pressure')
    root=root.resolve(strict=True);target=root/'enospc-target'
    if not root.name.startswith('download-space-') or target.is_symlink() or not target.is_dir() or any(target.iterdir()):
        raise ValueError('fresh_private_target_required')
    recorded={name:(root/('host-'+name+'-namespace')).read_text() for name in ('mnt','net')}
    current={name:os.readlink('/proc/self/ns/'+name) for name in ('mnt','net')}
    namespace_proof(recorded,current,Path('/proc/self/uid_map').read_text(),os.geteuid())
    require_test_binary(binary,pressure)
    subprocess.run(['mount','--make-rprivate','/'],check=True)
    mounted=False
    try:
        mount_options='size=256k,nr_inodes='+('16' if pressure=='inodes' else '128')+',mode=0700'
        subprocess.run(['mount','-t','tmpfs','-o',mount_options,'tmpfs',str(target)],check=True)
        mounted=True
        env=os.environ.copy();env['ANIMEWALLPAPER_TEST_SPACE_ROOT']=str(root)
        env['ANIMEWALLPAPER_TEST_SPACE_PRESSURE']=pressure
        return subprocess.run([str(binary),TEST,'--exact','--ignored','--nocapture'],env=env,check=False).returncode
    finally:
        if mounted:subprocess.run(['umount',str(target)],check=True)


def run(binary,output,pressure='bytes'):
    if pressure not in PRESSURES:raise ValueError('unsupported_space_pressure')
    binary=binary.resolve(strict=True)
    require_test_binary(binary,pressure)
    # 同样参数先短验可用性；未获得隔离能力时不创建文件系统或填充文件。
    subprocess.run(['unshare','--user','--map-root-user','--mount','--net','/usr/bin/true'],check=True,timeout=5)
    output=output.resolve()
    if not output.name.startswith('download-space-'):raise ValueError('dedicated_output_name_required')
    output.mkdir(parents=True,exist_ok=False,mode=0o700)
    target=output/'enospc-target';target.mkdir(mode=0o700)
    identity=(target.stat().st_dev,target.stat().st_ino)
    fixed=output/'test-lib';shutil.copy2(binary,fixed)
    require_test_binary(fixed,pressure)
    sampler=output/'sampler.py';shutil.copy2(Path(__file__),sampler)
    sources={};source_root=output/'source';source_root.mkdir()
    for name in ('src-tauri/src/downloads/manager/space_tests.rs','src-tauri/src/downloads/manager.rs',
                 'src-tauri/src/downloads.rs','src-tauri/src/downloads/directory.rs',
                 'src-tauri/src/resources.rs','src-tauri/src/storage/download_tasks.rs',
                 'src-tauri/src/storage.rs','src-tauri/src/storage/lifecycle.rs','src-tauri/src/downloads/manager/recovery.rs'):
        target_source=source_root/name;target_source.parent.mkdir(parents=True,exist_ok=True)
        shutil.copy2(name,target_source);sources[name]=hashlib.sha256(target_source.read_bytes()).hexdigest()
    namespaces={name:os.readlink('/proc/self/ns/'+name) for name in ('mnt','net')}
    for name,value in namespaces.items():(output/('host-'+name+'-namespace')).write_text(value)
    with (output/'kernel-test.log').open('w') as log:
        process=subprocess.Popen(['unshare','--user','--map-root-user','--mount','--net',sys.executable,str(sampler),'--child',
            '--test-binary',str(fixed),'--output',str(output),'--pressure',pressure],stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        timed_out=False
        try:
            try:process.wait(timeout=30)
            except subprocess.TimeoutExpired:timed_out=True
        finally:
            try:os.killpg(process.pid,signal.SIGTERM)
            except ProcessLookupError:pass
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
    namespace_unchanged=all(os.readlink('/proc/self/ns/'+name)==value for name,value in namespaces.items())
    target_unchanged=(target.stat().st_dev,target.stat().st_ino)==identity and not any(target.iterdir())
    receipt_path=output/'receipt.json'
    receipt=json.loads(receipt_path.read_text()) if receipt_path.is_file() else None
    checks=('failure_paused_as_permission' if pressure=='readonly' else 'failure_paused_as_space','no_automatic_retry','partial_files_removed','missing_checked_before_explicit_retry',
            'restart_verified','user_file_preserved','cache_clear_preserved_file')
    passed=not timed_out and process.returncode==0 and namespace_unchanged and target_unchanged \
        and isinstance(receipt,dict) and receipt.get('passed') is True and receipt.get('errno')==(30 if pressure=='readonly' else 28) \
        and receipt.get('filesystem')=='private-tmpfs' and 0<receipt.get('filesystem_bytes',0)<=512*1024 \
        and receipt.get('pressure')==pressure \
        and (pressure!='midwrite' or midwrite_proof(receipt)) \
        and (pressure!='readonly' or readonly_proof(receipt)) \
        and all(receipt.get(key) is True for key in checks)
    report=dict(schema_version=1,passed=passed,exit_code=process.returncode,timed_out=timed_out,
        private_user_mount_network_namespaces=True,host_namespaces_unchanged=namespace_unchanged,
        host_target_identity_and_empty_contents_preserved=target_unchanged,
        test_binary_sha256=hashlib.sha256(fixed.read_bytes()).hexdigest(),sampler_sha256=hashlib.sha256(sampler.read_bytes()).hexdigest(),
        source_sha256=sources,
        pressure=pressure,receipt=receipt,scope='real kernel ENOSPC or initial EROFS on 256KiB private tmpfs; synthetic cached JPEG and same-process actor restart; no GUI, network streaming, quota, mid-write read-only remount, fsync failure, physical full disk or power failure')
    (output/'summary.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--test-binary',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--pressure',choices=PRESSURES,default='bytes')
    parser.add_argument('--child',action='store_true',help=argparse.SUPPRESS)
    args=parser.parse_args()
    if args.child:raise SystemExit(child(args.output,args.test_binary,args.pressure))
    result=run(args.test_binary,args.output,args.pressure)
    print(json.dumps({key:result[key] for key in ('passed','exit_code','timed_out','host_namespaces_unchanged','host_target_identity_and_empty_contents_preserved')}))
    raise SystemExit(0 if result['passed'] else 1)
