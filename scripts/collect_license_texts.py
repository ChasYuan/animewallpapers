"""离线归档已核验依赖包附带的许可／声明原文；不推断许可选择或发行合规。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import tempfile
from urllib.parse import quote

MAX_FILE_BYTES = 1024 * 1024
MAX_TOTAL_BYTES = 32 * 1024 * 1024
MAX_VISITED = 200_000
DOCUMENT = re.compile(r'^(licen[cs]es?|copying|notices?|copyright|authors|unlicense|patents|acknowledg[e]?ments|(?:third[-_ ]?party[-_ ]?|3rd[-_ ]?party[-_ ]?)(?:licen[cs]es?|notices?))(?:$|[._\-\s\d])', re.I)
SOURCE_SUFFIXES = {'.js','.ts','.rs','.py','.c','.h','.cc','.cpp','.m','.mm','.exe','.so','.dll','.dylib','.png','.jpg','.jpeg','.svg','.woff','.woff2','.wasm'}


def digest(body):
    return hashlib.sha256(body).hexdigest()


def read_regular(path, limit=MAX_FILE_BYTES):
    """拒绝链接／特殊文件与读取期间替换，不跟随包内的许可文件链接。"""
    before = path.lstat()
    if not stat.S_ISREG(before.st_mode) or not 0 <= before.st_size <= limit:
        raise ValueError('unsafe_or_oversized_file')
    descriptor = os.open(path, os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0))
    with os.fdopen(descriptor, 'rb') as source:
        opened = os.fstat(source.fileno())
        if (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
            raise ValueError('source_changed')
        body = source.read(limit + 1)
        after = os.fstat(source.fileno())
    final = path.lstat()
    identity = lambda value: (value.st_dev, value.st_ino, value.st_size, value.st_mtime_ns)
    if len(body) > limit or len(body) != before.st_size or identity(before) != identity(after) or identity(after) != identity(final):
        raise ValueError('source_changed')
    return body


def package_root(path, allowed):
    path = Path(path)
    allowed = allowed.resolve(strict=True)
    if path.is_symlink() or not path.is_dir() or not path.resolve(strict=True).is_relative_to(allowed):
        raise ValueError('unsafe_package_root')
    # 包自身与包内目录不能借链接转向其他包；共享缓存的祖先由调用者限定。
    return path.resolve(strict=True)


def archived_path(project, relative):
    path=Path(relative)
    if path.is_absolute() or '..' in path.parts or path.parts[:3]!=('docs','licenses','upstream'):
        raise ValueError('unsafe_supplement_path')
    path=project/path
    if any(parent.is_symlink() for parent in path.parents if parent.is_relative_to(project)):
        raise ValueError('unsafe_supplement_path')
    return path


def npm_binding(project, entry, item, directory, sources, lock):
    """锁内完整性＋发布元数据gitHead；原生包允许精确可选依赖主包的显式证据链。"""
    published=entry['published']
    if not isinstance(published,dict) or set(published)!={'metadata','metadata_sha256','parent'}:
        raise ValueError('invalid_npm_provenance')
    read_bytes=0
    def metadata(proof, package, installed):
        nonlocal read_bytes
        body=read_regular(archived_path(project,proof['metadata']));read_bytes+=len(body)
        if digest(body)!=proof['metadata_sha256']:raise ValueError('npm_metadata_changed')
        value=json.loads(body)
        locked=lock.get(package['install_path'],{})
        manifest=read_regular(installed/'package.json');read_bytes+=len(manifest)
        actual=json.loads(manifest)
        if value.get('name')!=package['name'] or value.get('version')!=package['version'] \
                or value.get('license')!=package['declared_license'] or not locked.get('integrity') \
                or value.get('dist',{}).get('integrity')!=locked['integrity'] \
                or value.get('dist',{}).get('tarball')!=locked.get('resolved'):
            raise ValueError('npm_publish_binding_changed')
        return value,actual,locked
    value,actual,_=metadata(published,item,directory)
    parent=published['parent']
    if parent is not None:
        if value.get('gitHead') is not None or not isinstance(parent,dict) or set(parent)!={'name','version','manifest_sha256','metadata','metadata_sha256'}:
            raise ValueError('invalid_npm_parent_binding')
        matches=[(package,path) for package,path,_ in sources if package['ecosystem']=='npm'
                 and (package['name'],package['version'],package['manifest_sha256'])==(parent['name'],parent['version'],parent['manifest_sha256'])]
        if len(matches)!=1 or matches[0][1] is None:raise ValueError('unbound_npm_parent')
        value,parent_actual,parent_lock=metadata(parent,*matches[0])
        if any(source.get('optionalDependencies',{}).get(entry['name'])!=entry['version'] for source in (value,parent_actual,parent_lock)):
            raise ValueError('npm_optional_binding_changed')
    repository=value.get('repository',{})
    url=repository.get('url','') if isinstance(repository,dict) else repository
    normalized=url.removeprefix('git+').removesuffix('.git').removeprefix('https://github.com/')
    if value.get('gitHead')!=entry['commit'] or normalized!=entry['repository'] \
            or (actual.get('repository',{}).get('directory','') if isinstance(actual.get('repository'),dict) else '')!=entry['package_path']:
        raise ValueError('npm_commit_binding_changed')
    return read_bytes,{'metadata':published['metadata'],'metadata_sha256':published['metadata_sha256'],
                       'metadata_source_url':'https://registry.npmjs.org/'+quote(entry['name'],safe='')+'/'+entry['version'],
                       'parent':parent}


def supplements(project, sources, existing_documents, read_budget):
    path = project / 'docs/dependency-license-supplements.json'
    if not path.exists() and not path.is_symlink():
        return None, []
    original = read_regular(path)
    manifest = json.loads(original)
    if set(manifest) != {'schema_version','packages'} or type(manifest['schema_version']) is not int or manifest['schema_version'] not in (1,2) or not isinstance(manifest['packages'],list) or len(manifest['packages']) > 32:
        raise ValueError('invalid_license_supplements')
    results, identities = [], set()
    known = dict(existing_documents)
    unique_bytes = sum(len(body) for body in known.values())
    read_bytes = 0
    npm_lock=None
    for entry in manifest['packages']:
        base={'ecosystem','name','version','manifest_sha256','commit','package_path','repository','documents'}
        if not isinstance(entry,dict) or set(entry) != (base|{'published'} if entry.get('ecosystem')=='npm' else base) or not isinstance(entry['documents'],list):
            raise ValueError('invalid_license_supplement_package')
        key = (entry['ecosystem'],entry['name'],entry['version'],entry['manifest_sha256'])
        matching = [(item,directory) for item,directory,_ in sources if (item['ecosystem'],item['name'],item['version'],item['manifest_sha256']) == key]
        if key in identities or entry['ecosystem'] not in ('cargo','npm') or entry['ecosystem']=='npm' and manifest['schema_version']!=2 or len(matching) != 1 or len(entry['documents']) > 8 or not entry['documents']:
            raise ValueError('unbound_license_supplement')
        identities.add(key)
        item, directory = matching[0]
        if not re.fullmatch('[0-9a-f]{40}',entry['commit']) or not re.fullmatch(r'[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+',entry['repository']):
            raise ValueError('license_vcs_binding_changed')
        provenance={}
        if entry['ecosystem']=='cargo':
            vcs = json.loads(read_regular(directory / '.cargo_vcs_info.json'))
            if vcs['git']['sha1']!=entry['commit'] or vcs.get('path_in_vcs','')!=entry['package_path']:
                raise ValueError('license_vcs_binding_changed')
        else:
            if npm_lock is None:
                lock_body=read_regular(project/'package-lock.json',4*MAX_FILE_BYTES)
                read_bytes+=len(lock_body);npm_lock=json.loads(lock_body)['packages']
            consumed,provenance=npm_binding(project,entry,item,directory,sources,npm_lock);read_bytes+=consumed
            if read_bytes>read_budget:raise ValueError('license_read_budget')
        for document in entry['documents']:
            if not isinstance(document,dict) or set(document) != {'archive_path','sha256','source_path','source_url','source_blob_sha1'}:
                raise ValueError('invalid_license_supplement_document')
            archive = Path(document['archive_path'])
            source = Path(document['source_path'])
            if archive.is_absolute() or '..' in archive.parts or archive.parts[:3] != ('docs','licenses','upstream') or source.is_absolute() or '..' in source.parts or not re.fullmatch(r'[A-Za-z0-9_./-]+',document['source_path']):
                raise ValueError('unsafe_supplement_path')
            url = f"https://github.com/{entry['repository']}/blob/{entry['commit']}/{document['source_path']}"
            if document['source_url'] != url:
                raise ValueError('unbound_supplement_url')
            archive = archived_path(project,document['archive_path'])
            body = read_regular(archive)
            read_bytes += len(body)
            if read_bytes > read_budget:
                raise ValueError('license_read_budget')
            body.decode('utf-8')
            if not body.strip() or digest(body) != document['sha256'] or hashlib.sha1(b'blob '+str(len(body)).encode()+b'\0'+body).hexdigest() != document['source_blob_sha1']:
                raise ValueError('supplement_text_changed')
            sha = digest(body)
            if sha not in known:
                unique_bytes += len(body)
                if unique_bytes > MAX_TOTAL_BYTES:
                    raise ValueError('license_text_budget')
                known[sha] = body
            else:
                body = known[sha]
            results.append((key,{**document,'path':document['archive_path'],'kind':'license','evidence':'upstream-vcs-commit' if entry['ecosystem']=='cargo' else 'upstream-npm-publish','commit':entry['commit'],'bytes':len(body),**provenance},body))
    return digest(original), results


def collect(project, inventory_path, metadata_path):
    project = project.resolve(strict=True)
    inventory_bytes = read_regular(inventory_path, 4 * MAX_FILE_BYTES)
    inventory = json.loads(inventory_bytes)
    metadata_bytes = read_regular(metadata_path, 16 * MAX_FILE_BYTES)
    metadata = json.loads(metadata_bytes)
    inputs = inventory['inputs']
    if digest(metadata_bytes) != inputs['cargo_metadata_sha256'] or digest(read_regular(project / 'src-tauri/Cargo.lock', 4 * MAX_FILE_BYTES)) != inputs['cargo_lock_sha256'] or digest(read_regular(project / 'package-lock.json', 4 * MAX_FILE_BYTES)) != inputs['package_lock_sha256']:
        raise ValueError('inventory_inputs_changed')
    nodes = {node['id']: node for node in metadata['resolve']['nodes']}
    packages = {package['id']: package for package in metadata['packages']}
    root = metadata['resolve']['root']
    if root not in nodes or Path(packages[root]['manifest_path']) != project / 'src-tauri/Cargo.toml':
        raise ValueError('foreign_metadata')
    selected, pending = set(), [root]
    while pending:
        identity = pending.pop()
        if identity in selected:
            continue
        selected.add(identity)
        pending.extend(dependency['pkg'] for dependency in nodes[identity]['deps'])
    cargo = [packages[identity] for identity in selected - {root}]
    expected = sorted((item['name'], item['version'], item['manifest_sha256']) for item in inventory['cargo'])
    sources = []
    actual = []
    for package in sorted(cargo, key=lambda value: (value['name'], value['version'], value['id'])):
        vendor = None
        if package.get('source') is None:
            from verify_vendor import verified_package
            vendor = verified_package(project, package)
            directory = package_root(Path(package['manifest_path']).parent, project / 'src-tauri/vendor')
        else:
            directory = package_root(Path(package['manifest_path']).parent, project / '.tools/cargo/registry/src')
        manifest = read_regular(directory / 'Cargo.toml')
        actual.append((package['name'], package['version'], digest(manifest)))
        sources.append(({'ecosystem':'cargo', 'name':package['name'], 'version':package['version'], 'declared_license':package.get('license'), 'evidence':'installed-package-manifest', 'manifest_sha256':digest(manifest), **({'local_patch': vendor} if vendor else {})}, directory, package.get('license_file')))
    if sorted(actual) != expected:
        raise ValueError('cargo_manifests_changed')
    lock = json.loads(read_regular(project / 'package-lock.json', 4 * MAX_FILE_BYTES))
    actual_npm = []
    for relative, entry in sorted(lock['packages'].items()):
        if not relative:
            continue
        if not relative.startswith('node_modules/') or '..' in Path(relative).parts:
            raise ValueError('unsafe_npm_path')
        directory = project / relative
        manifest_path = directory / 'package.json'
        if manifest_path.exists() or manifest_path.is_symlink():
            directory = package_root(directory, project / 'node_modules')
            manifest_bytes = read_regular(directory / 'package.json')
            manifest = json.loads(manifest_bytes)
            if manifest['version'] != entry['version']:
                raise ValueError('npm_version_changed')
            item = {'ecosystem':'npm', 'name':manifest.get('name',relative.split('node_modules/')[-1]), 'version':entry['version'], 'declared_license':manifest.get('license'), 'evidence':'installed-package-manifest', 'manifest_sha256':digest(manifest_bytes), 'install_path':relative}
        else:
            directory = None
            item = {'ecosystem':'npm', 'name':relative.split('node_modules/')[-1], 'version':entry['version'], 'declared_license':entry.get('license'), 'evidence':'lock-only', 'manifest_sha256':None, 'install_path':relative}
        actual_npm.append((item['name'],item['version'],item['declared_license'],item['evidence'],item['manifest_sha256']))
        sources.append((item,directory,None))
    key = lambda value: (value[0],value[1],value[3],str(value[4]))
    expected_npm = [(p['name'],p['version'],p['declared_license'],p['evidence'],p['manifest_sha256']) for p in inventory['npm']]
    if sorted(actual_npm,key=key) != sorted(expected_npm,key=key):
        raise ValueError('npm_manifests_changed')
    documents, rows = {}, []
    visited = total = read_total = 0
    for item, directory, explicit in sources:
        row = {**item,'documents':[],'issues':[]}
        rows.append(row)
        if directory is None:
            row['status'] = 'not-installed'
            continue
        candidates = set()
        explicit_path = None
        if explicit:
            path = Path(explicit)
            path = path if path.is_absolute() else directory / path
            if '..' in path.parts or not path.is_relative_to(directory):
                raise ValueError('unsafe_license_file')
            explicit_path = path.relative_to(directory).as_posix()
            candidates.add(path)
        for current, dirs, files in os.walk(directory, followlinks=False):
            parent = Path(current)
            dirs[:] = sorted(name for name in dirs if name not in ('.git','.hg','.svn','node_modules','target') and not (parent / name).is_symlink())
            in_licenses = any(DOCUMENT.match(part) for part in parent.relative_to(directory).parts)
            for name in files:
                visited += 1
                if visited > MAX_VISITED:
                    raise ValueError('license_scan_limit')
                if (DOCUMENT.match(name) or in_licenses) and Path(name).suffix.lower() not in SOURCE_SUFFIXES:
                    candidates.add(parent / name)
        if len(candidates) > 128:
            raise ValueError('license_document_limit')
        for path in sorted(candidates):
            relative = path.relative_to(directory).as_posix()
            kind = 'license' if relative == explicit_path or any(re.match(r'^(licen[cs]es?|copying|unlicense)(?:$|[._\-\s\d])',part,re.I) for part in Path(relative).parts) else 'notice'
            try:
                # 所有祖先均须位于原包中，拒绝显式license-file穿过包内链接。
                if not path.resolve(strict=True).is_relative_to(directory) or any(parent.is_symlink() for parent in path.parents if parent != directory and parent.is_relative_to(directory)):
                    raise ValueError('unsafe_license_path')
                body = read_regular(path)
                read_total += len(body)
                body.decode('utf-8')
                if not body.strip():
                    raise ValueError('empty_license_document')
            except (OSError,ValueError,UnicodeError):
                if read_total > 2 * MAX_TOTAL_BYTES:
                    raise ValueError('license_read_budget')
                row['issues'].append({'path':relative,'reason':'unreadable_unsafe_or_non_utf8_document'})
                continue
            if read_total > 2 * MAX_TOTAL_BYTES:
                raise ValueError('license_read_budget')
            sha = digest(body)
            if sha not in documents:
                total += len(body)
                if total > MAX_TOTAL_BYTES:
                    raise ValueError('license_text_budget')
                documents[sha] = body
            row['documents'].append({'path':relative,'kind':kind,'sha256':sha,'bytes':len(body)})
        row['status'] = 'partial' if row['issues'] else 'license-text-collected' if any(d['kind']=='license' for d in row['documents']) else 'notice-only' if row['documents'] else 'text-missing'
    supplement_sha, additional = supplements(project,sources,documents,2 * MAX_TOTAL_BYTES - read_total)
    for key, document, body in additional:
        row = next(item for item in rows if (item['ecosystem'],item['name'],item['version'],item['manifest_sha256']) == key)
        sha = digest(body)
        read_total += len(body)
        if sha not in documents:
            total += len(body)
            documents[sha] = body
        if total > MAX_TOTAL_BYTES or read_total > 2 * MAX_TOTAL_BYTES:
            raise ValueError('license_text_budget')
        row['documents'].append(document)
        if row['status'] in ('text-missing','notice-only'):
            row['status'] = 'upstream-text-collected'
    bundle = bytearray('第三方许可与声明原文（按SHA-256去重；不表示已选择许可或完成发行审视）\n'.encode())
    index = []
    for sha, body in sorted(documents.items()):
        bundle.extend(f'\n===== SHA-256 {sha} | {len(body)} bytes =====\n'.encode())
        index.append({'sha256':sha,'bytes':len(body),'offset':len(bundle)})
        bundle.extend(body)
        bundle.extend(b'\n')
    report = {'schema_version':2,'source_inventory_generated_on':inventory['generated_on'],'source_inventory_sha256':digest(inventory_bytes),'source_supplements_sha256':supplement_sha,'source_inputs':inputs,'bundle':'THIRD_PARTY_LICENSE_TEXTS.txt','bundle_bytes':len(bundle),'bundle_sha256':digest(bundle),'texts':index,'packages':rows,'coverage':{status:sum(row['status']==status for row in rows) for status in ('license-text-collected','upstream-text-collected','partial','notice-only','text-missing','not-installed')},'limits':{'max_file_bytes':MAX_FILE_BYTES,'max_unique_text_bytes':MAX_TOTAL_BYTES,'max_visited_files':MAX_VISITED},'scope':'仅当前Linux Cargo解析闭包与npm锁；上游原文绑定安装包清单、Cargo VCS或npm发布元数据与锁内完整性，以及归档／原Git blob摘要。npm原生包可经精确可选依赖主包绑定发布提交，不证明二进制可复现。未推断声明的全部条款覆盖或选择双重许可；系统库／其他目标、未安装包原文、应用许可与发行审视仍须完成。'}
    return report, bytes(bundle)


def render(report):
    coverage = report['coverage']
    rows = ['# 依赖许可与声明原文归档', '', f"依据{report['source_inventory_generated_on']}的[声明清单](DEPENDENCY_LICENSES.md)与输入锁；[机器索引](dependency-license-texts.json)绑定原清单、包清单与原文字节摘要。", '', f"共{len(report['packages'])}条依赖记录；{coverage['license-text-collected']}条找到本地许可原文，{coverage['upstream-text-collected']}条由匹配包提交的上游补充，{coverage['partial']}条有读取问题，{coverage['notice-only']}条仅有声明，{coverage['text-missing']}条已安装但缺原文，{coverage['not-installed']}条未安装。", '', f"[原文合集]({report['bundle']})按SHA-256去重保留{len(report['texts'])}份原始文本，共{report['bundle_bytes']}字节。机器索引按包记录文件名／来源，offset与bytes指向合集内未经换行转换的原文字节。", '', report['scope'], '', '## 已安装但缺独立原文', '', '| 包 | 版本 | 原声明 |', '| --- | --- | --- |']
    def cell(value):
        return str(value or '未提供').replace('|','\\|').replace('\n',' ')
    for package in report['packages']:
        if package['status'] in ('text-missing','notice-only','partial'):
            rows.append('| '+' | '.join(cell(package[key]) for key in ('name','version','declared_license'))+' |')
    rows += ['', '## 匹配包提交的上游补充', '', '来源保留在[补充清单](dependency-license-supplements.json)。Cargo核对包清单与VCS；npm核对锁内integrity／tarball、发布元数据gitHead，原生包可经已安装主包的精确optionalDependencies绑定。每份原Git blob／归档摘要另验；此链不证明原生二进制可复现，不代替发行审视。', '', '| 包 | 版本 | 对应提交原文 |', '| --- | --- | --- |']
    for package in report['packages']:
        if package['status'] == 'upstream-text-collected':
            links = '、'.join(f"[{document['source_path']}]({document['source_url']})" for document in package['documents'] if document.get('evidence') in ('upstream-vcs-commit','upstream-npm-publish'))
            rows.append(f"| {cell(package['name'])} | {cell(package['version'])} | {links} |")
    rows += ['', '## 缺项调查证据', '', '固定版本的补充调查见[验证索引](validation/README.md)，当前缺项以上表及机器索引为准。不把同名通用SPDX文本或未绑定提交的主包许可冒充该包原文。', '', '## 可复现核对', '', '输入锁或包清单变化时，先重新生成声明清单，再使用同一份Cargo元数据更新本归档。只读核对：', '', '```bash', f"python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/{report['source_inputs']['cargo_metadata_filename']} --check", '```', '', '工具只读取对应已安装包内的许可／声明候选与显式license-file及显式归档证据；不执行依赖代码，不跟随许可链接，不安装缺失平台包。每文件1MiB、唯一原文32MiB、读取64MiB、遍历20万文件上限；超限或输入不一致不发布完整归档。缺项、仅锁证据与系统库／其他平台增量均保留，未将某个SPDX声明当作已取得原文。', '']
    return '\n'.join(rows)


def write_output(path, body):
    if path.is_symlink():
        raise ValueError('unsafe_output_path')
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix='.license-texts-', delete=False) as output:
        temporary = Path(output.name)
        try:
            output.write(body)
            output.flush()
            os.fsync(output.fileno())
            os.replace(temporary,path)
        finally:
            temporary.unlink(missing_ok=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo-metadata',type=Path,required=True)
    parser.add_argument('--check',action='store_true',help='仅核对输入与已归档原文／索引，不写入文件')
    args = parser.parse_args()
    project = Path(__file__).resolve().parent.parent
    report, bundle = collect(project,project/'docs/dependency-licenses.json',args.cargo_metadata)
    index = (json.dumps(report,ensure_ascii=False,indent=2)+'\n').encode()
    outputs = [(project/'docs/THIRD_PARTY_LICENSE_TEXTS.txt',bundle),(project/'docs/dependency-license-texts.json',index),(project/'docs/DEPENDENCY_LICENSE_TEXTS.md',render(report).encode())]
    if args.check:
        if any(path.is_symlink() or not path.is_file() or path.read_bytes()!=body for path,body in outputs):
            raise ValueError('archived_license_texts_changed')
    else:
        if any(path.is_symlink() or path.exists() and not path.is_file() for path,_ in outputs):
            raise ValueError('unsafe_output_path')
        for path, body in outputs:
            write_output(path,body)
    print(json.dumps({'packages':len(report['packages']),'unique_texts':len(report['texts']),'bundle_bytes':len(bundle),'coverage':report['coverage'],'check_only':args.check},ensure_ascii=False))
