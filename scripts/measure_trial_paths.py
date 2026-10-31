"""在全新Unicode／空格路径核对普通CLI，移除显示／D-Bus地址环境变量，不启动GUI或业务存储。"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

from measure_trial_upgrade import bundle_files, copy_program
from package_trial import ROOT, require_release, sha


def tree_state(root):
    state={}
    for path in sorted([root,*root.rglob('*')]):
        if path.is_symlink():raise ValueError('unexpected_trial_data_link')
        value=path.stat()
        state[str(path.relative_to(root))]={'device':value.st_dev,'inode':value.st_ino,'mode':value.st_mode,
            'mtime_ns':value.st_mtime_ns,'sha256':sha(path) if path.is_file() else None}
    return state


def probe(binary,version,digest,cwd,environment):
    result=subprocess.run([str(binary),'--build-info'],cwd=cwd,env=environment,stdin=subprocess.DEVNULL,
                          check=True,capture_output=True,text=True,timeout=10)
    if len(result.stdout)>4096 or len(result.stderr)>8192:raise ValueError('trial_cli_output_budget')
    identity=json.loads(result.stdout)
    if not isinstance(identity,dict) or set(identity)!={'protocol','version','sha256','bytes'} \
            or identity['protocol']!='ANIMEWALLPAPER_BUILD_INFO_V1' or identity['version']!=version \
            or type(identity['bytes']) is not int or identity['bytes']!=binary.stat().st_size \
            or identity['sha256']!=digest or sha(binary)!=digest:
        raise ValueError('trial_cli_identity_mismatch')
    return {'identity':identity,'stderr_bytes':len(result.stderr.encode())}


def run(candidate,output):
    project=ROOT.resolve(strict=True);trials=project/'.tools/trials';runtime=project/'.tools/runtime'
    candidate=candidate.absolute();output=output.absolute()
    if trials.resolve(strict=True)!=trials or candidate.parent!=trials or candidate.resolve(strict=True)!=candidate:
        raise ValueError('owned_trial_package_required')
    if runtime.resolve(strict=True)!=runtime or output.parent!=runtime or not output.name.startswith('trial-path-') \
            or output.exists() or output.is_symlink():raise ValueError('new_trial_path_output_required')
    files=bundle_files(candidate);require_release(candidate/'animewallpapers')
    manifest=json.loads((candidate/'manifest.json').read_text());version=manifest.get('version')
    if not isinstance(version,str) or not version.strip():raise ValueError('trial_cli_version_missing')
    output.mkdir(mode=0o700)
    install=output/'本机 试用 $目录';install.mkdir(mode=0o700);copy_program(candidate,install,files)
    if bundle_files(install)!=files:raise ValueError('trial_path_copy_changed')
    other=output/'另一个 工作目录';other.mkdir(mode=0o700)
    renamed=output/'命名 #副本';renamed.mkdir(mode=0o700);renamed_binary=renamed/'程序 本体'
    shutil.copy2(install/'animewallpapers',renamed_binary)
    # 故意无效的本轮数据：CLI应在任何存储／恢复尝试之前返回。
    private=install/'runtime';data=private/'数据 data';config=private/'配置 config';cache=private/'缓存 cache'
    for path in (data,config,cache):path.mkdir(mode=0o700,parents=True)
    database=data/'io.github.ChasYuan.animewallpaper/wallpaper.sqlite3';database.parent.mkdir()
    database.write_bytes(b'not a database: preserve this private CLI fixture\n')
    (config/'keep').write_bytes(b'configuration sentinel\r\n');(cache/'keep').write_bytes(b'cache sentinel\r\n')
    before=tree_state(private)
    environment=dict(os.environ)
    for key in ('DISPLAY','WAYLAND_DISPLAY','DBUS_SESSION_BUS_ADDRESS','ANIMEWALLPAPER_SMOKE'):environment.pop(key,None)
    environment.update(XDG_DATA_HOME=str(data),XDG_CONFIG_HOME=str(config),XDG_CACHE_HOME=str(cache))
    report={'passed':False,'scope':__doc__,'source_binary_sha256':files['animewallpapers'],'probes':[],
            'native_gui':'not run; CLI/path success is not native startup, launcher, download or upgrade acceptance'}
    try:
        for label,binary in [('original',candidate/'animewallpapers'),('unicode_install',install/'animewallpapers'),('renamed_copy',renamed_binary)]:
            receipt=probe(binary,version,files['animewallpapers'],other,environment)
            if tree_state(private)!=before:raise ValueError('trial_cli_business_data_changed')
            report['probes'].append({'path_case':label,**receipt,'private_data_preserved':True})
        if bundle_files(candidate)!=files or bundle_files(install)!=files:raise ValueError('trial_source_or_copy_changed')
        report.update(passed=True,source_and_copy_materials_preserved=True,private_data_preserved=True,
                      display_and_dbus_environment_removed=True,files=len(files))
    except (ValueError,OSError,subprocess.SubprocessError) as error:
        report['failure']=str(error) if isinstance(error,ValueError) else type(error).__name__
    (output/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--candidate',type=Path,required=True);parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();result=run(args.candidate,args.output)
    print(json.dumps(result,ensure_ascii=False,indent=2));raise SystemExit(0 if result['passed'] else 1)
