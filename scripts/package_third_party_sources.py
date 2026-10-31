"""离线整理当前Linux清单的五个MPL源包与已验证glib补丁树；不包含应用自有源码。"""
import argparse
import gzip
import hashlib
import io
import json
import re
from pathlib import Path
import tarfile
import tomllib

from verify_vendor import verify, read_file, original_variant, VARIANT_FILE

ROOT=Path(__file__).resolve().parents[1]
SELECTORS_SHA='8adfa1c298912827b8a28b223b3b874357397ae706e6190acd9bf28cee99114d'
MPL_SHA='3f3d9e0024b1921b067d6f7f88deb4a60cbe7a78e76c64e3f1d7fc3b779b9d04'
NOTICE_SHA='d54c6e13e9e952dac17d209171df8657e3cae93beaddace4906150cdec8d02e9'
MPL_CRATES={'cssparser':'0.37.0','cssparser-macros':'0.7.1','dtoa-short':'0.3.5','option-ext':'0.2.0','selectors':'0.38.0'}


def sha(body):return hashlib.sha256(body).hexdigest()


def safe_name(name):
    if not isinstance(name,str) or not name or len(name)>240 or '\\' in name or '\0' in name \
            or name.startswith('/') or any(part in ('','.','..') for part in name.split('/')):
        raise ValueError('unsafe_source_name')
    return name


def archive_bytes(files):
    if not isinstance(files,dict) or not 1<=len(files)<=256:raise ValueError('source_file_count')
    if any(not isinstance(body,bytes) or len(body)>4*1024*1024 for body in files.values()) or sum(map(len,files.values()))>8*1024*1024:
        raise ValueError('source_byte_budget')
    for name in files:safe_name(name)
    output=io.BytesIO()
    with gzip.GzipFile(fileobj=output,mode='wb',filename='',mtime=0) as compressed:
        with tarfile.open(fileobj=compressed,mode='w',format=tarfile.PAX_FORMAT) as packed:
            for name,body in sorted(files.items()):
                entry=tarfile.TarInfo('third-party-sources/'+name);entry.size=len(body);entry.mode=0o644;entry.mtime=0
                packed.addfile(entry,io.BytesIO(body))
    return output.getvalue()


def registry_sources(project,lock_bytes):
    inventory_path=project/'docs/dependency-licenses.json'
    if inventory_path.resolve(strict=True)!=inventory_path:raise ValueError('source_inventory_link')
    inventory_bytes=read_file(inventory_path,4*1024*1024)
    inventory=json.loads(inventory_bytes)
    if inventory.get('inputs',{}).get('cargo_lock_sha256')!=sha(lock_bytes):raise ValueError('source_inventory_lock_mismatch')
    selected=[item for item in inventory['cargo'] if item['declared_license']=='MPL-2.0']
    declared={item['name']:item['version'] for item in selected}
    if declared!=MPL_CRATES or len(selected)!=len(declared):raise ValueError('source_registry_scope_changed')
    packages=tomllib.loads(lock_bytes.decode())['package'];files={};records={}
    for name,version in sorted(MPL_CRATES.items()):
        matches=[item for item in packages if item['name']==name]
        if len(matches)!=1 or matches[0]['version']!=version or matches[0].get('source')!='registry+https://github.com/rust-lang/crates.io-index' \
                or not re.fullmatch('[0-9a-f]{64}',matches[0].get('checksum','')):
            raise ValueError('source_registry_lock_changed')
        checksum=matches[0]['checksum'];filename=f'{name}-{version}.crate'
        candidates=list((project/'.tools/cargo/registry/cache').glob('*/'+filename))
        if len(candidates)!=1 or candidates[0].resolve(strict=True)!=candidates[0]:raise ValueError('source_registry_cache_ambiguous')
        body=read_file(candidates[0],4*1024*1024)
        if sha(body)!=checksum:raise ValueError('source_registry_archive_changed')
        files[filename]=body
        records[name]={'version':version,'declared_license':'MPL-2.0','crate_sha256':checksum,'source':f'https://crates.io/api/v1/crates/{name}/{version}/download'}
    if read_file(inventory_path,4*1024*1024)!=inventory_bytes:raise ValueError('source_inventory_changed')
    return files,records,sha(inventory_bytes)


def collect(project):
    project=project.resolve(strict=True)
    lock_bytes=read_file(project/'src-tauri/Cargo.lock',4*1024*1024)
    records=[p for p in tomllib.loads(lock_bytes.decode())['package'] if p['name']=='selectors']
    if len(records)!=1 or (records[0]['version'],records[0].get('checksum'),records[0].get('source')) != ('0.38.0',SELECTORS_SHA,'registry+https://github.com/rust-lang/crates.io-index'):
        raise ValueError('selectors_lock_changed')
    registry_files,registry,inventory_sha=registry_sources(project,lock_bytes)
    vendor=verify(project)
    parent=project/'src-tauri/vendor'
    provenance_bytes=read_file(parent/'glib-provenance.json',64*1024)
    provenance=json.loads(provenance_bytes)
    files={**registry_files,'glib-provenance.json':provenance_bytes,
           'GLIB_PATCH_NOTES.md':read_file(parent/'README.md'),
           'SELECTORS_MPL-2.0.txt':read_file(project/'docs/licenses/upstream/mozilla-MPL-2.0.txt',128*1024),
           'SELECTORS_SOURCE_NOTICE.txt':read_file(project/'docs/licenses/upstream/selectors-0.38.0-lib.rs.txt',128*1024)}
    if sha(files['SELECTORS_MPL-2.0.txt'])!=MPL_SHA or sha(files['SELECTORS_SOURCE_NOTICE.txt'])!=NOTICE_SHA:
        raise ValueError('selectors_notices_changed')
    for name,expected in provenance['original_files'].items():
        safe_name(name)
        body=read_file(parent/'glib'/name)
        if sha(original_variant(body) if name==VARIANT_FILE else body)!=expected:raise ValueError('glib_capture_changed')
        files['glib-0.18.5/'+name]=body
    if verify(project)!=vendor or read_file(project/'src-tauri/Cargo.lock',4*1024*1024)!=lock_bytes:raise ValueError('source_inputs_changed')
    files['README.txt']=('第三方源码离线补充\n\n'
        '五个.crate是当前Linux清单声明MPL-2.0的cssparser、cssparser-macros、dtoa-short、option-ext、selectors的原始crates.io源包。\n'
        '每份源包与Cargo.lock版本／checksum及当前依赖清单绑定，保留原字节，未抽取或执行。\n'
        'glib-0.18.5/为当前项目内已核验的补丁树；原MIT/COPYRIGHT、来源和两行回移说明保留。\n'
        'SELECTORS_SOURCE_NOTICE.txt为匹配源码的原声明，MPL正文另附，不冒充源包内独立LICENSE。\n'
        '本补充仅覆盖上述五个源包、glib补丁树及相关声明；应用自有代码、其他依赖和系统库不在范围内。\n'
        'SOURCES.json绑定Cargo锁与每份原文字节摘要；普通文件权限统一0644，不代表完整二进制可复现或发行审视完成。\n'
        '此工具不联网、不修改源缓存或vendor、不发布、不改变应用自身保留版权的决定。\n').encode()
    manifest={'schema_version':2,'cargo_lock_sha256':sha(lock_bytes),'inventory_sha256':inventory_sha,'registry_sources':registry,'selectors':registry['selectors'],
              'glib':vendor,'files':{name:{'bytes':len(body),'sha256':sha(body)} for name,body in sorted(files.items())},
              'scope':'Five MPL-2.0 source archives declared by the current Linux inventory, verified patched glib tree and existing notices; no application source, other dependencies, system libraries, network, publication or complete license determination.'}
    return files,manifest


def prepare(project=ROOT):
    files,manifest=collect(project)
    encoded=(json.dumps(manifest,ensure_ascii=False,indent=2,sort_keys=True)+'\n').encode()
    packed=archive_bytes({**files,'SOURCES.json':encoded})
    report={'schema_version':2,'sources':manifest,'archive':{'file':'third-party-sources.tar.gz','bytes':len(packed),'sha256':sha(packed)},'payload_files':len(files)+1,'packager_sha256':sha(read_file(Path(__file__)))}
    return packed,report


def package(output,project=ROOT):
    project=project.resolve(strict=True);output=output.absolute()
    parent=project/'.tools/runtime'
    if output.parent!=parent or parent.resolve(strict=True)!=parent or not output.name.startswith('third-party-sources-') or output.exists() or output.is_symlink():
        raise ValueError('new_source_output_required')
    safe_name(output.name)
    packed,report=prepare(project)
    output.mkdir(mode=0o700)
    with (output/'third-party-sources.tar.gz').open('xb') as target:target.write(packed)
    with (output/'manifest.json').open('x') as target:json.dump(report,target,ensure_ascii=False,indent=2);target.write('\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
    report=package(args.output);print(json.dumps({'archive':report['archive'],'files':report['payload_files']},ensure_ascii=False))
