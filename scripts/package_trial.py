"""打包当前本机普通Release与许可说明；不包含运行数据，不发布或覆盖旧产物。"""
import argparse
import hashlib
import json
import mmap
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tarfile
import tempfile
from package_third_party_sources import prepare as prepare_sources
from collect_system_runtime import validate_snapshot
from package_system_license_texts import prepare as prepare_system_licenses

MAX_DOCUMENT_BYTES = 4 * 1024 * 1024
MAX_DOCUMENT_TOTAL_BYTES = 16 * 1024 * 1024

ROOT=Path(__file__).resolve().parents[1]
LICENSES=('docs/THIRD_PARTY_NOTICES.md','docs/THIRD_PARTY_LICENSE_TEXTS.txt',
          'docs/DEPENDENCY_LICENSES.md','docs/DEPENDENCY_LICENSE_TEXTS.md',
          'docs/dependency-license-texts.json','docs/dependency-licenses.json',
          'docs/dependency-license-supplements.json',
          'docs/licenses/upstream/selectors-0.38.0-lib.rs.txt',
          'docs/licenses/upstream/mozilla-MPL-2.0.txt',
          'backend/icons/LICENSE.moebooru')
DOCUMENTS=LICENSES+('docs/APPLICATION_LICENSE.md','docs/PRIVACY.md','docs/UPGRADE_RECOVERY.md','CHANGELOG.md')
LEGACY_LAUNCHER='''#!/usr/bin/env bash
set -euo pipefail
trial_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
(
  cd "$trial_root"
  sha256sum --check --status binary.sha256
) || { echo '程序摘要不匹配，请保留数据并重新取得试用包。' >&2; exit 1; }
umask 077
trial_data="$trial_root/runtime"
mkdir -p -- "$trial_data/data" "$trial_data/config" "$trial_data/cache"
exec 9>"$trial_data/run.lock"
if ! flock -n 9; then
  echo '本试用已在运行，请返回已有窗口。' >&2
  exit 1
fi
export XDG_DATA_HOME="$trial_data/data"
export XDG_CONFIG_HOME="$trial_data/config"
export XDG_CACHE_HOME="$trial_data/cache"
export GDK_BACKEND=x11
export WEBKIT_DISABLE_DMABUF_RENDERER=1
exec "$trial_root/animewallpapers"
'''
DESKTOP_ENVIRONMENT='''# 系统处理器使用启动前的桌面配置，应用本身继续隔离。
for desktop_key in XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME GDK_BACKEND WEBKIT_DISABLE_DMABUF_RENDERER; do
  desktop_backup="ANIMEWALLPAPER_DESKTOP_$desktop_key"
  if [[ -v $desktop_key ]]; then
    export "$desktop_backup=${!desktop_key}"
  else
    unset "$desktop_backup"
  fi
done
export ANIMEWALLPAPER_DESKTOP_ENV_V1=1
'''
LAUNCHER=LEGACY_LAUNCHER.replace('export XDG_DATA_HOME=',DESKTOP_ENVIRONMENT+'export XDG_DATA_HOME=',1)


def sha(path):
    with path.open('rb') as stream:return hashlib.file_digest(stream,'sha256').hexdigest()


def require_release(binary, *, require_current=True):
    with binary.open('rb') as stream,mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as data:
        if data[:5]!=b'\x7fELF\x02' or int.from_bytes(data[18:20],'little')!=62:
            raise ValueError('本包仅支持已构建的Linux x86_64普通Release')
        if any(data.find(marker)>=0 for marker in (b'M0_SMOKE_START',b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1',b'__ANIMEWALLPAPER_PREVIEW_QUEUE__',b'SMOKE_DOWNLOAD_ROUTE_',b'ANIMEWALLPAPER_DOWNLOAD_PREFERENCE_UI_V1')):
            raise ValueError('拒绝打包诊断产物')
        required=(b'get_download_preference',b'save_download_preference',b'save_post_original')
        if require_current:required=required+(b'probe_account_post',b'get_running_build',b'ANIMEWALLPAPER_BUILD_INFO_V1','查询保存代次无效'.encode())
        if any(data.find(marker)<0 for marker in required):
            raise ValueError('缺少本次功能，拒绝使用旧产物')


def release_information():
    result=subprocess.run(['node',str(ROOT/'scripts/release-info.mjs')],cwd=ROOT,
                          check=True,capture_output=True,text=True)
    info=json.loads(result.stdout)
    if not isinstance(info,dict) or set(info)!={'version','name','identifier'} \
            or any(not isinstance(value,str) or not value.strip() for value in info.values()):
        raise ValueError('版本来源不可读，未打包')
    return info


def running_build_information(binary,version):
    with tempfile.TemporaryDirectory(prefix='animewallpaper-build-probe-') as temporary:
        environment=dict(os.environ)
        paths=[Path(temporary)/name for name in ('data','config','cache')]
        environment.update({key:str(path) for key,path in zip(('XDG_DATA_HOME','XDG_CONFIG_HOME','XDG_CACHE_HOME'),paths)})
        result=subprocess.run([str(binary),'--build-info'],check=True,capture_output=True,text=True,timeout=10,env=environment)
        if any(path.exists() for path in paths):
            raise ValueError('程序标识探测意外启动业务数据，未打包')
    if not isinstance(result.stdout,str) or len(result.stdout)>4096:
        raise ValueError('运行程序标识超出响应上限，未打包')
    try:
        identity=json.loads(result.stdout)
    except (ValueError,TypeError) as error:
        raise ValueError('运行程序标识不可读，未打包') from error
    if not isinstance(identity,dict) or set(identity)!={'protocol','version','sha256','bytes'} \
            or identity['protocol']!='ANIMEWALLPAPER_BUILD_INFO_V1' or identity['version']!=version \
            or type(identity['bytes']) is not int or not 0<identity['bytes']<=256*1024*1024 \
            or identity['bytes']!=binary.stat().st_size or identity['sha256']!=sha(binary):
        raise ValueError('运行程序版本／摘要与当前材料不一致，未打包')
    return identity


def read_document(root, relative, limit):
    directory = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for component in relative.parts[:-1]:
            child = os.open(component, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory)
            os.close(directory); directory = child
        descriptor = os.open(relative.name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
        with os.fdopen(descriptor, 'rb') as source:
            before = os.fstat(source.fileno())
            if not stat.S_ISREG(before.st_mode) or not 0 <= before.st_size <= limit:
                raise ValueError('unsafe_document_type_or_size')
            body = source.read(limit + 1)
            after = os.fstat(source.fileno())
        final = os.stat(relative.name, dir_fd=directory, follow_symlinks=False)
        identity = lambda value: (value.st_dev, value.st_ino, value.st_size, value.st_mtime_ns)
        if len(body) != before.st_size or identity(before) != identity(after) or identity(after) != identity(final):
            raise ValueError('document_changed_during_read')
        return body
    finally:
        os.close(directory)


def document_materials(root, relatives):
    """只读取仓库内普通文件，保存同一批原文字节，不跟随父目录链接。"""
    materials = {}
    total = 0
    for relative in relatives:
        path = Path(relative)
        if path.is_absolute() or '..' in path.parts or '\\' in relative or relative != path.as_posix() or relative in materials:
            raise ValueError('交付说明或许可材料缺失或不安全，未打包')
        source = root/path
        if any(parent.is_symlink() for parent in (source, *source.parents) if parent.is_relative_to(root)):
            raise ValueError('交付说明或许可材料缺失或不安全，未打包')
        try:
            body = read_document(root, path, min(MAX_DOCUMENT_BYTES, MAX_DOCUMENT_TOTAL_BYTES-total))
        except (OSError, ValueError) as error:
            raise ValueError('交付说明或许可材料缺失、变化或超限，未打包') from error
        if not body.strip():
            raise ValueError('交付说明或许可材料缺失或为空，未打包')
        total += len(body)
        materials[relative] = body
    license_index = 'docs/dependency-license-texts.json'
    if license_index in materials:
        try:
            index = json.loads(materials[license_index])
            expected = {'docs/THIRD_PARTY_LICENSE_TEXTS.txt':index['bundle_sha256'],
                        'docs/dependency-licenses.json':index['source_inventory_sha256'],
                        'docs/dependency-license-supplements.json':index['source_supplements_sha256']}
            if any(hashlib.sha256(materials[name]).hexdigest() != digest for name, digest in expected.items()):
                raise ValueError('license_material_digest_mismatch')
        except (KeyError, TypeError, ValueError) as error:
            raise ValueError('许可材料索引与原文不一致，未打包') from error
    return materials


def source_materials(project,documents):
    inventory_body = documents.get('docs/dependency-licenses.json')
    if inventory_body is None:
        raise ValueError('源码补充缺少对应许可材料')
    inventory = json.loads(inventory_body)
    if not any(item.get('declared_license') == 'MPL-2.0' or item.get('local_patch') for item in inventory['cargo']):
        lock_digest = hashlib.sha256((project / 'backend/Cargo.lock').read_bytes()).hexdigest()
        if inventory['inputs']['cargo_lock_sha256'] != lock_digest:
            raise ValueError('源码补充与Cargo锁不一致')
        report = {'schema_version': 2, 'cargo_lock_sha256': lock_digest,
                  'inventory_sha256': hashlib.sha256(inventory_body).hexdigest(),
                  'scope': '当前清单没有MPL-2.0源包或本地补丁依赖；旧包源码补充独立保留。'}
        return {'third-party-sources.json': (json.dumps(report, ensure_ascii=False, indent=2) + '\n').encode()}
    required={'inventory_sha256':'docs/dependency-licenses.json',
              'SELECTORS_MPL-2.0.txt':'docs/licenses/upstream/mozilla-MPL-2.0.txt',
              'SELECTORS_SOURCE_NOTICE.txt':'docs/licenses/upstream/selectors-0.38.0-lib.rs.txt'}
    if any(path not in documents for path in required.values()):raise ValueError('源码补充缺少对应许可材料')
    packed,report=prepare_sources(project)
    source=report['sources']
    if source.get('schema_version')!=2 or source.get('inventory_sha256')!=hashlib.sha256(documents[required['inventory_sha256']]).hexdigest():
        raise ValueError('源码补充与许可清单不一致')
    for name,path in required.items():
        if name!='inventory_sha256' and source['files'][name]['sha256']!=hashlib.sha256(documents[path]).hexdigest():
            raise ValueError('源码补充与许可声明不一致')
    return {'third-party-sources.tar.gz':packed,'third-party-sources.json':(json.dumps(report,ensure_ascii=False,indent=2)+'\n').encode()}


def runtime_material(root, path, binary_sha):
    relative=path.absolute().relative_to(root.resolve(strict=True))
    if '..' in relative.parts or relative.parts[:2]!=('.tools','runtime') or not relative.name.startswith('system-runtime-') or relative.suffix!='.json':
        raise ValueError('dedicated_runtime_evidence_required')
    body=read_document(root,relative,MAX_DOCUMENT_BYTES)
    try:value=json.loads(body)
    except (ValueError,UnicodeDecodeError,RecursionError):raise ValueError('runtime_snapshot_contract') from None
    binding=validate_snapshot(value,binary_sha,sha(Path(__file__).with_name('collect_system_runtime.py')))
    return body,{'file':'system-runtime.json','sha256':hashlib.sha256(body).hexdigest(),**binding}


def system_license_materials(project,binary,snapshot,runtime_body,binary_sha):
    """从同一已核对快照生成原件，不接受自由路径的旧归档或错配回执。"""
    packed,report=prepare_system_licenses(binary,snapshot,project)
    try:
        manifest=report['manifest'];archive=report['archive'];summary=manifest['summary']
        if type(report.get('schema_version')) is not int or report['schema_version']!=2 \
                or type(manifest.get('schema_version')) is not int or manifest['schema_version']!=2 \
                or manifest['binary_sha256']!=binary_sha or manifest['runtime_snapshot_sha256']!=hashlib.sha256(runtime_body).hexdigest() \
                or manifest['collector_sha256']!=sha(Path(__file__).with_name('collect_system_runtime.py')) \
                or archive!={'file':'system-license-texts.tar.gz','bytes':len(packed),'sha256':hashlib.sha256(packed).hexdigest()}:
            raise ValueError('system_license_material_binding')
        binding={'schema_version':2,'file':'system-license-texts.tar.gz','report':'system-license-texts.json',**archive,
                 'binary_sha256':binary_sha,'runtime_snapshot_sha256':manifest['runtime_snapshot_sha256'],
                 'packages':summary['packages'],'package_license_files':summary['package_license_files'],
                 'unique_license_texts':summary['unique_license_texts'],
                 'packages_without_listed_license_file':summary['packages_without_listed_license_file'],
                 'complete_license_review':False}
    except (KeyError,TypeError,ValueError) as error:
        raise ValueError('运行库许可原件与程序／快照不一致，未打包') from error
    return {'system-license-texts.tar.gz':packed,'system-license-texts.json':(json.dumps(report,ensure_ascii=False,indent=2)+'\n').encode()},binding


def package(binary,output,date,system_runtime=None,include_system_licenses=False,local_release=False):
    binary=binary.resolve(strict=True);output=output.absolute()
    parent=ROOT.resolve(strict=True)/'.tools/trials'
    if not re.fullmatch(r'20\d{2}-\d{2}-\d{2}',date):raise ValueError('日期格式无效')
    if parent.resolve(strict=True)!=parent or output.parent!=parent or not re.fullmatch(r'animewallpapers-[a-z0-9-]{1,90}',output.name):
        raise ValueError('仅创建本项目.tools/trials中的新试用目录')
    archive=output.parent/(output.name+'.tar.gz')
    if output.exists() or output.is_symlink() or archive.exists() or archive.is_symlink():raise ValueError('试用目录或压缩包已存在，不覆盖')
    if type(include_system_licenses) is not bool or include_system_licenses and system_runtime is None:
        raise ValueError('许可原件补充必须同时提供绑定当前程序的运行库快照')
    info=release_information()
    if type(local_release) is not bool or local_release and not re.fullmatch(r'[1-9]\d*\.\d+\.\d+',info['version']):
        raise ValueError('本机正式包须使用无预发行后缀的正式版本号')
    materials = document_materials(ROOT, DOCUMENTS)
    require_release(binary)
    running_build=running_build_information(binary,info['version'])
    runtime_body=runtime_binding=None
    if system_runtime is not None:
        runtime_body,runtime_binding=runtime_material(ROOT,system_runtime,running_build['sha256'])
    license_materials={};license_binding=None
    if include_system_licenses:
        license_materials,license_binding=system_license_materials(ROOT,binary,system_runtime,runtime_body,running_build['sha256'])
    dependencies=subprocess.run(['ldd',str(binary)],check=True,capture_output=True,text=True).stdout
    if 'not found' in dependencies:raise ValueError('本机运行库缺失，未打包')
    sources=source_materials(ROOT,materials)
    output.mkdir(mode=0o700)
    target=output/'animewallpapers';shutil.copy2(binary,target);target.chmod(0o755)
    copied=target.stat()
    try:
        require_release(target)
        if running_build_information(target,info['version'])!=running_build:
            raise ValueError('复制后的运行程序标识变化，未完成打包')
    except BaseException:
        try:current=target.lstat()
        except FileNotFoundError:current=None
        if current is not None and not target.is_symlink() and (current.st_dev,current.st_ino)==(copied.st_dev,copied.st_ino):target.unlink()
        try:output.rmdir()
        except OSError:pass  # 新增未知材料时保留，不扩大清理。
        raise
    (output/'run.sh').write_text(LAUNCHER);(output/'run.sh').chmod(0o755)
    (output/'binary.sha256').write_text(sha(target)+'  animewallpapers\n')
    (output/'README.txt').write_text(f'''animewallpapers {'本机个人自用正式版' if local_release else '本机功能阶段试用'}（{info['version']}；{date}）

运行：bash run.sh。可在其他目录使用脚本的绝对路径。
仅当前 CachyOS / KDE / Wayland / x86_64，复用本机GTK3 / WebKitGTK运行库。
这是普通原生Release快照，不是AppImage，不承诺跨发行版或Mac兼容。
启动器只对子进程使用现有Xwayland / NVIDIA兼容变量，不修改系统配置。
帮助中可查看版本、隐私与升级恢复指引；最新阶段能力与限制见本说明。
CHANGELOG.md包含候选改动与既有版本记录；本包适用边界以本说明为准。
帮助中的程序标识，或 ./animewallpapers --build-info 返回的完整SHA-256，
可与manifest.json的running_build及animewallpapers摘要核对，区分同版本阶段包。
docs/PRIVACY.md和docs/UPGRADE_RECOVERY.md随包提供，不需要联网读取。
应用自有代码暂不公开授权、保留版权，决定见docs/APPLICATION_LICENSE.md；
第三方代码、依赖与图标仍适用各自许可证。
third-party-sources.tar.gz和third-party-sources.json随包提供当前Linux清单中
五个MPL源包、已核验glib补丁树和对应声明；不含应用自有源码或其他依赖／系统库。
清单绑定锁文件、原始源包和补丁文件摘要；此补充不代表完整发行审视或二进制可复现。
{'system-runtime.json记录这份程序对应的本机链接库、包版本、许可声明和已有许可文件摘要；本身不包含系统库二进制或原文，不代表完整系统许可审视、动态插件覆盖或跨发行版兼容。' if runtime_binding else '本包未附运行库结构化盘点；runtime-libraries.txt只记录打包时本机链接解析，不代表完整许可或兼容验收。'}
{'system-license-texts.tar.gz及system-license-texts.json补充同一快照已列且经本机再次核对的许可原件，保留缺项；不包含系统库二进制，不代表完整许可或源码提供审视完成。' if license_binding else ''}
核心指引正文可离线阅读；说明中的源码追溯链接须在仓库中查看，本包不含完整源码／验证报告。

数据保存在本文件夹runtime内，重启保留；此包不包含任何既有数据或凭据。
更新程序时保留完整runtime目录（含SQLite旁文件）。不要用旧版本打开新库。
若要继续仓库现有试用数据，可使用仓库scripts/run-trial.sh；本包有独立数据。

启动默认离线。选择yande.re，点“浏览源站图片”明确进入实时读取；
也可在设置切换源站实时读取，连接用自动API优先。重启仍默认离线。
可试搜索/补全/筛选/分页、UTC日/周/月上传图片当前总分排行与翻页、主题/密度、保存搜索/首页、
本地收藏/本页缩略图/导入导出、查询/图片历史、明确高清查看、下载与恢复。
下载记录可选择/明确记住目录，并设置默认快捷保存版本；详情按钮或Ctrl/⌘+S
使用已选预览/Sample/JPEG/原文件，不可用时不自动回退。首次仍为预览。
JPEG原文件保存最多16MiB，Sample/专用JPEG/原PNG最多8MiB；查看另有限额。
支持下载核验/取消/缺失后的明确重试，以及确认清理历史并保留图片。
设置中的数据库快照可附加有界已完成图片备份，创建/核验/打开独立恢复副本，
并明确审阅下次启动的数据选择。请保存原数据与快照，恢复不覆盖原目录。

{'本机个人自用版适用范围：' if local_release else '完整首版尚未验收：'}yande.re可选内存会话/有限镜像，普通详情可明确审阅并确认
0↔3评分/收藏切换；评分1/2不支持，未确定状态先核验，不自动重发。
只读评分不是修改审阅；详情点击“第2步：选择目标并审阅”，核对前后评分后
输入同一图片ID并确认才会发送。普通确认入队后停止、回基准暂停及退出重启保留
已有证据；POST具体传输阶段未直接观测。本机单账号个人自用接受真实第二账号
隔离及已连接会话源站认证失效仍未实测的限制，现有隔离/撤权保护保留。
Konachan、跨发行版AppImage/GNOME和Mac后移，壁纸暂缓。WebView资源增长、
完整恢复与最终跨平台验收仍有缺口；性能后续渐进优化，不把本包视作预算达标。
许可材料随docs目录附带，已有缺项保留；当前个人自用，许可/公开分发专项后移，
不阻挡本机试用。本包不是对外发行包，公开分发须另行决定并恢复相应审视。
完整能力与已知限制以仓库TODO和docs/TRIAL.md为准。
''')
    (output/'runtime-libraries.txt').write_text(dependencies)
    if runtime_body is not None:(output/'system-runtime.json').write_bytes(runtime_body)
    for relative, body in {**materials,**sources,**license_materials}.items():
        destination=output/relative;destination.parent.mkdir(parents=True,exist_ok=True)
        destination.write_bytes(body)
    files={str(path.relative_to(output)):sha(path) for path in sorted(output.rglob('*')) if path.is_file()}
    manifest={'date':date,'version':info['version'],'product_name':info['name'],'application_id':info['identifier'],
              'packager_sha256':sha(Path(__file__)),'scope':'local-cachyos-kde-x86_64-personal-release' if local_release else 'local-cachyos-kde-x86_64-stage-trial',
              'source_revision':subprocess.run(['git','rev-parse','HEAD'],cwd=ROOT,check=True,capture_output=True,text=True).stdout.strip(),
              'source_has_local_changes':bool(subprocess.run(['git','status','--porcelain'],cwd=ROOT,check=True,capture_output=True,text=True).stdout),
              'database_schema':19,'running_build':running_build,'files':files,'not_public_release':True}
    if runtime_binding is not None:manifest['system_runtime']=runtime_binding
    if license_binding is not None:manifest['system_license_texts']=license_binding
    (output/'manifest.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
    subprocess.run(['bash','-n',str(output/'run.sh')],check=True)
    with tarfile.open(archive,'x:gz') as bundle:
        for path in sorted(output.rglob('*')):
            if path.is_symlink():raise ValueError('试用文件不允许符号链接')
            if path.is_file():bundle.add(path,arcname=output.name+'/'+str(path.relative_to(output)),recursive=False)
    result={'directory':str(output),'archive':str(archive),'archive_sha256':sha(archive),'archive_bytes':archive.stat().st_size,'binary_sha256':sha(target),'files':len(files)+1}
    print(json.dumps(result,ensure_ascii=False,indent=2));return result


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=ROOT/'.tools/target/release/anime-wallpaper')
    parser.add_argument('--output',type=Path,required=True);parser.add_argument('--date',required=True)
    parser.add_argument('--system-runtime',type=Path,help='可选：本项目.tools/runtime中新采集且绑定同一普通程序的system-runtime-*.json')
    parser.add_argument('--include-system-license-texts',action='store_true',help='配合--system-runtime，仅从当前同版包原件生成可选许可补充；缺项仍保留')
    parser.add_argument('--local-release',action='store_true',help='标记已按本机个人自用范围验收的正式包；不表示公开发行或跨平台验收')
    args=parser.parse_args();package(args.binary,args.output,args.date,args.system_runtime,args.include_system_license_texts,args.local_release)
