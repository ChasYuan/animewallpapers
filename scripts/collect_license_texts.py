"""离线归档已核验依赖包附带的许可／声明原文；不推断许可选择或发行合规。"""
import argparse
import base64
from datetime import datetime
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
    descriptor = os.open(
        path,
        os.O_RDONLY
        | getattr(os, 'O_BINARY', 0)
        | getattr(os, 'O_NOFOLLOW', 0)
        | getattr(os, 'O_NONBLOCK', 0),
    )
    with os.fdopen(descriptor, 'rb') as source:
        opened = os.fstat(source.fileno())
        if opened.st_ino and (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
            raise ValueError('source_changed')
        body = source.read(limit + 1)
        after = os.fstat(source.fileno())
    final = path.lstat()
    identity = lambda value: (
        (value.st_dev, value.st_ino, value.st_size, value.st_mtime_ns)
        if value.st_ino
        else (value.st_size, value.st_mtime_ns)
    )
    same = (
        identity(before) == identity(after) == identity(final)
        if before.st_ino and after.st_ino and final.st_ino
        else (before.st_size, before.st_mtime_ns) == (after.st_size, after.st_mtime_ns) == (final.st_size, final.st_mtime_ns)
    )
    if len(body) > limit or len(body) != before.st_size or not same:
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
    proof_keys={'metadata','metadata_sha256','parent'}
    if not isinstance(published,dict) or set(published) not in (proof_keys,proof_keys|{'reviewed_provenance'}):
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
    reviewed=published.get('reviewed_provenance')
    if reviewed is not None:
        if parent is not None or value.get('gitHead') is not None:
            raise ValueError('ambiguous_npm_provenance')
        consumed=reviewed_npm_provenance(project,reviewed,entry,item,lock[item['install_path']])
        read_bytes+=consumed
    if (reviewed is None and value.get('gitHead')!=entry['commit']) or normalized!=entry['repository'] \
            or (actual.get('repository',{}).get('directory','') if isinstance(actual.get('repository'),dict) else '')!=entry['package_path']:
        raise ValueError('npm_commit_binding_changed')
    return read_bytes,{'metadata':published['metadata'],'metadata_sha256':published['metadata_sha256'],
                       'metadata_source_url':'https://registry.npmjs.org/'+quote(entry['name'],safe='')+'/'+entry['version'],
                       'parent':parent,**({'reviewed_provenance':reviewed} if reviewed is not None else {})}


def reviewed_npm_provenance(project, proof, entry, item, locked):
    """绑定人工审阅的密码学验证回执；离线归档检查不宣称重新验签或刷新TUF。"""
    if not isinstance(proof,dict) or set(proof)!={'attestations','attestations_sha256','verification','verification_sha256'}:
        raise ValueError('invalid_reviewed_provenance')
    raw=read_regular(archived_path(project,proof['attestations']))
    verified=read_regular(archived_path(project,proof['verification']))
    if digest(raw)!=proof['attestations_sha256'] or digest(verified)!=proof['verification_sha256']:
        raise ValueError('reviewed_provenance_changed')
    report=json.loads(verified)
    repository='https://github.com/'+entry['repository']
    identity=repository+'/.github/workflows/publish-to-npm.yml@refs/heads/main'
    try:
        date=datetime.fromisoformat(report['verified_at'].replace('Z','+00:00'))
    except (ValueError,KeyError,AttributeError) as error:
        raise ValueError('invalid_provenance_verification_time') from error
    if report.get('schema_version')!=1 or type(report.get('schema_version')) is not int or date.tzinfo is None \
            or report.get('provenance_and_publish_verified') is not True \
            or (report.get('name'),report.get('version'),report.get('integrity'),report.get('repository'),report.get('commit')) \
               != (item['name'],item['version'],locked['integrity'],repository,entry['commit']) \
            or report.get('certificate_identity')!=identity \
            or report.get('certificate_issuer')!='https://token.actions.githubusercontent.com' \
            or report.get('attestations_sha256')!=digest(raw) \
            or report.get('lock_sha256')!=digest(read_regular(project/'package-lock.json',4*MAX_FILE_BYTES)) \
            or report.get('verifier_script_sha256')!=digest(read_regular(project/'scripts/verify_npm_provenance.mjs')) \
            or any(type(report.get(key)) is not int or report[key]!=1 for key in ('ctlog_threshold','tlog_threshold')):
        raise ValueError('unbound_provenance_verification')
    entries=json.loads(raw).get('attestations')
    types={'https://slsa.dev/provenance/v1','https://github.com/npm/attestation/tree/main/specs/publish/v0.1'}
    if not isinstance(entries,list) or len(entries)!=2 or {entry.get('predicateType') for entry in entries}!=types:
        raise ValueError('invalid_reviewed_attestations')
    for attestation in entries:
        envelope=attestation['bundle']['dsseEnvelope']
        statement=json.loads(base64.b64decode(envelope['payload'],validate=True))
        subject=statement.get('subject')
        integrity=locked['integrity']
        if not integrity.startswith('sha512-') or envelope.get('payloadType')!='application/vnd.in-toto+json' \
                or statement.get('predicateType')!=attestation['predicateType'] or not isinstance(subject,list) or len(subject)!=1 \
                or subject[0].get('name')!=f"pkg:npm/{item['name'].replace('@','%40')}@{item['version']}" \
                or subject[0].get('digest',{}).get('sha512')!=base64.b64decode(integrity[7:],validate=True).hex():
            raise ValueError('unbound_reviewed_subject')
        if attestation['predicateType']=='https://slsa.dev/provenance/v1':
            definition=statement['predicate']['buildDefinition']
            if definition['externalParameters']['workflow']!={'repository':repository,'path':'.github/workflows/publish-to-npm.yml','ref':'refs/heads/main'} \
                    or definition['resolvedDependencies']!=[{'uri':f'git+{repository}@refs/heads/main','digest':{'gitCommit':entry['commit']}}]:
                raise ValueError('unbound_reviewed_source')
        elif statement['predicate']!={'name':item['name'],'version':item['version'],'registry':'https://registry.npmjs.org'}:
            raise ValueError('unbound_reviewed_publish')
    return len(raw)+len(verified)


def referenced_mpl(project, entry, item, directory, document):
    """离线核对源码明确引用的官方MPL全文；不把它当作仓库内许可文件。"""
    reference = document['reference']
    fields = {'archive_path','source_path','source_url','sha256','source_blob_sha1','license_url'}
    if entry['ecosystem'] != 'cargo' or item['declared_license'] != 'MPL-2.0' \
            or not isinstance(reference, dict) or set(reference) != fields \
            or reference['license_url'] != 'https://mozilla.org/MPL/2.0/' \
            or document['source_url'] != 'https://www.mozilla.org/media/MPL/2.0/index.txt' \
            or document['source_path'] != 'MPL-2.0.txt':
        raise ValueError('unbound_official_license_reference')
    source = Path(reference['source_path'])
    prefix = Path(entry['package_path']).parts
    if source.is_absolute() or '..' in source.parts or source.parts[:len(prefix)] != prefix \
            or not re.fullmatch(r'[A-Za-z0-9_./-]+', reference['source_path']) \
            or reference['source_url'] != f"https://github.com/{entry['repository']}/blob/{entry['commit']}/{reference['source_path']}":
        raise ValueError('unsafe_license_reference_path')
    relative = Path(*source.parts[len(prefix):])
    local = directory / relative
    if any(parent.is_symlink() for parent in local.parents if parent.is_relative_to(directory)):
        raise ValueError('unsafe_license_reference_path')
    notice = read_regular(local)
    archived = read_regular(archived_path(project, reference['archive_path']))
    if notice != archived or digest(notice) != reference['sha256'] \
            or hashlib.sha1(b'blob '+str(len(notice)).encode()+b'\0'+notice).hexdigest() != reference['source_blob_sha1'] \
            or reference['license_url'].encode() not in notice[:4096] \
            or b'This Source Code Form is subject to the terms of the Mozilla Public' not in notice[:4096]:
        raise ValueError('license_reference_changed')
    return len(notice) + len(archived)


def supplements(project, sources, existing_documents, read_budget):
    path = project / 'docs/dependency-license-supplements.json'
    if not path.exists() and not path.is_symlink():
        return None, []
    original = read_regular(path)
    manifest = json.loads(original)
    if set(manifest) != {'schema_version','packages'} or type(manifest['schema_version']) is not int or manifest['schema_version'] not in (1,2,3,4) or not isinstance(manifest['packages'],list) or len(manifest['packages']) > 32:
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
        if key in identities or entry['ecosystem'] not in ('cargo','npm') or entry['ecosystem']=='npm' and manifest['schema_version'] not in (2,3,4) or len(matching) != 1 or len(entry['documents']) > 8 or not entry['documents']:
            raise ValueError('unbound_license_supplement')
        if 'reviewed_provenance' in entry.get('published',{}) and manifest['schema_version'] not in (3,4):
            raise ValueError('invalid_reviewed_provenance_schema')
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
            referenced = isinstance(document, dict) and 'reference' in document
            fields = {'archive_path','sha256','source_path','source_url'} | ({'reference'} if referenced else {'source_blob_sha1'})
            if not isinstance(document,dict) or set(document) != fields or referenced and manifest['schema_version'] != 4:
                raise ValueError('invalid_license_supplement_document')
            archive = Path(document['archive_path'])
            source = Path(document['source_path'])
            if archive.is_absolute() or '..' in archive.parts or archive.parts[:3] != ('docs','licenses','upstream') or source.is_absolute() or '..' in source.parts or not re.fullmatch(r'[A-Za-z0-9_./-]+',document['source_path']):
                raise ValueError('unsafe_supplement_path')
            url = f"https://github.com/{entry['repository']}/blob/{entry['commit']}/{document['source_path']}"
            if referenced:
                read_bytes += referenced_mpl(project, entry, item, directory, document)
            elif document['source_url'] != url:
                raise ValueError('unbound_supplement_url')
            archive = archived_path(project,document['archive_path'])
            body = read_regular(archive)
            read_bytes += len(body)
            if read_bytes > read_budget:
                raise ValueError('license_read_budget')
            body.decode('utf-8')
            if not body.strip() or digest(body) != document['sha256'] or not referenced and hashlib.sha1(b'blob '+str(len(body)).encode()+b'\0'+body).hexdigest() != document['source_blob_sha1']:
                raise ValueError('supplement_text_changed')
            if referenced and not body.startswith(b'Mozilla Public License Version 2.0\n'):
                raise ValueError('invalid_official_license_text')
            sha = digest(body)
            if sha not in known:
                unique_bytes += len(body)
                if unique_bytes > MAX_TOTAL_BYTES:
                    raise ValueError('license_text_budget')
                known[sha] = body
            else:
                body = known[sha]
            evidence = 'source-referenced-official-license' if referenced else 'upstream-vcs-commit' if entry['ecosystem']=='cargo' else 'upstream-npm-attestation-reviewed' if 'reviewed_provenance' in provenance else 'upstream-npm-publish'
            results.append((key,{**document,'path':document['archive_path'],'kind':'license','evidence':evidence,'commit':entry['commit'],'bytes':len(body),**provenance},body))
    return digest(original), results


def normalize_metadata_paths(metadata_paths):
    if isinstance(metadata_paths, (Path, str)):
        return [Path(metadata_paths)]
    paths = [Path(path) for path in metadata_paths]
    if not paths:
        raise ValueError('missing_cargo_metadata')
    return paths


def metadata_cli_args(inputs):
    if 'cargo_metadata_files' in inputs:
        return ' '.join(f"--cargo-metadata .tools/runtime/{item['filename']}" for item in inputs['cargo_metadata_files'])
    return f"--cargo-metadata .tools/runtime/{inputs['cargo_metadata_filename']}"


def collect(project, inventory_path, metadata_paths, *, verify_metadata_digest=True):
    project = project.resolve(strict=True)
    inventory_bytes = read_regular(inventory_path, 4 * MAX_FILE_BYTES)
    inventory = json.loads(inventory_bytes)
    paths = normalize_metadata_paths(metadata_paths)
    inputs = inventory['inputs']
    if digest(read_regular(project / 'backend/Cargo.lock', 4 * MAX_FILE_BYTES)) != inputs['cargo_lock_sha256'] or digest(read_regular(project / 'package-lock.json', 4 * MAX_FILE_BYTES)) != inputs['package_lock_sha256']:
        raise ValueError('inventory_inputs_changed')
    multi_target = 'cargo_metadata_files' in inputs
    expected_metadata = inputs['cargo_metadata_files'] if multi_target else [{'filename': inputs['cargo_metadata_filename'], 'sha256': inputs['cargo_metadata_sha256']}]
    if len(paths) != len(expected_metadata):
        raise ValueError('inventory_inputs_changed')
    cargo_by_id = {}
    for metadata_path, expected_entry in zip(paths, expected_metadata):
        metadata_bytes = read_regular(metadata_path, 16 * MAX_FILE_BYTES)
        if verify_metadata_digest and digest(metadata_bytes) != expected_entry['sha256']:
            raise ValueError('inventory_inputs_changed')
        metadata = json.loads(metadata_bytes)
        nodes = {node['id']: node for node in metadata['resolve']['nodes']}
        packages = {package['id']: package for package in metadata['packages']}
        root = metadata['resolve']['root']
        if root not in nodes or Path(packages[root]['manifest_path']) != project / 'backend/Cargo.toml':
            raise ValueError('foreign_metadata')
        selected, pending = set(), [root]
        while pending:
            identity = pending.pop()
            if identity in selected:
                continue
            selected.add(identity)
            pending.extend(dependency['pkg'] for dependency in nodes[identity]['deps'])
        for identity in selected - {root}:
            package = packages[identity]
            existing = cargo_by_id.get(identity)
            if existing is not None:
                if (existing['name'], existing['version'], existing.get('license'), existing['manifest_path'], existing.get('license_file'), existing.get('source')) != (package['name'], package['version'], package.get('license'), package['manifest_path'], package.get('license_file'), package.get('source')):
                    raise ValueError('cargo_manifests_changed')
            else:
                cargo_by_id[identity] = package
    cargo = list(cargo_by_id.values())
    expected = sorted((item['name'], item['version'], item['manifest_sha256']) for item in inventory['cargo'])
    sources = []
    actual = []
    for package in sorted(cargo, key=lambda value: (value['name'], value['version'], value['id'])):
        if package.get('source') is None:
            raise ValueError('local_dependency_requires_review')
        directory = package_root(Path(package['manifest_path']).parent, project / '.tools/cargo/registry/src')
        manifest = read_regular(directory / 'Cargo.toml')
        actual.append((package['name'], package['version'], digest(manifest)))
        sources.append(({'ecosystem':'cargo', 'name':package['name'], 'version':package['version'], 'declared_license':package.get('license'), 'evidence':'installed-package-manifest', 'manifest_sha256':digest(manifest)}, directory, package.get('license_file')))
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
    scope_prefix = '覆盖Linux x86_64与Windows x86_64 Cargo解析闭包并集及npm锁' if multi_target else '仅当前Linux Cargo解析闭包与npm锁'
    scope_gap = '系统库／其他非目标平台、未安装包原文与发行审视仍须完成' if multi_target else '系统库／其他目标、未安装包原文与发行审视仍须完成'
    report = {'schema_version':2,'source_inventory_generated_on':inventory['generated_on'],'source_inventory_sha256':digest(inventory_bytes),'source_supplements_sha256':supplement_sha,'source_inputs':inputs,'bundle':'THIRD_PARTY_LICENSE_TEXTS.txt','bundle_bytes':len(bundle),'bundle_sha256':digest(bundle),'texts':index,'packages':rows,'coverage':{status:sum(row['status']==status for row in rows) for status in ('license-text-collected','upstream-text-collected','partial','notice-only','text-missing','not-installed')},'limits':{'max_file_bytes':MAX_FILE_BYTES,'max_unique_text_bytes':MAX_TOTAL_BYTES,'max_visited_files':MAX_VISITED},'scope':f'{scope_prefix}；上游原文绑定安装包清单、Cargo VCS或npm发布元数据与锁内完整性，以及归档／原Git blob摘要。npm原生包可经精确可选依赖主包或已审阅的Sigstore来源／发布证明回执绑定提交；离线归档只检查证据绑定，不重新验签／刷新TUF，不证明二进制可复现。源码明确引用的MPL官方正文另标source-referenced-official-license，保留固定提交、安装源码与引用原件摘要，不冒充仓库内独立许可文件。未推断声明的全部条款覆盖或选择双重许可；{scope_gap}。应用自身已于2026-10-20决定[暂不公开授权、保留版权](APPLICATION_LICENSE.md)，不改变本归档的第三方许可范围。'}
    return report, bytes(bundle)


def render(report):
    coverage = report['coverage']
    rows = ['# 依赖许可与声明原文归档', '', f"依据{report['source_inventory_generated_on']}的[声明清单](DEPENDENCY_LICENSES.md)与输入锁；[机器索引](dependency-license-texts.json)绑定原清单、包清单与原文字节摘要。", '', f"共{len(report['packages'])}条依赖记录；{coverage['license-text-collected']}条找到本地许可原文，{coverage['upstream-text-collected']}条由匹配包提交或源码明确引用的官方原文补充，{coverage['partial']}条有读取问题，{coverage['notice-only']}条仅有声明，{coverage['text-missing']}条已安装但缺原文，{coverage['not-installed']}条未安装。", '', f"[原文合集]({report['bundle']})按SHA-256去重保留{len(report['texts'])}份原始文本，共{report['bundle_bytes']}字节。机器索引按包记录文件名／来源，offset与bytes指向合集内未经换行转换的原文字节。", '', report['scope'], '', '## 已安装但缺独立原文', '', '| 包 | 版本 | 原声明 |', '| --- | --- | --- |']
    def cell(value):
        return str(value or '未提供').replace('|','\\|').replace('\n',' ')
    for package in report['packages']:
        if package['status'] in ('text-missing','notice-only','partial'):
            rows.append('| '+' | '.join(cell(package[key]) for key in ('name','version','declared_license'))+' |')
    rows += ['', '## 匹配包提交的上游补充', '', '来源保留在[补充清单](dependency-license-supplements.json)。Cargo核对包清单与VCS；npm核对锁内integrity／tarball、发布元数据gitHead，原生包可经已安装主包的精确optionalDependencies或已审阅的Sigstore来源／发布证明回执绑定。回执与原证明逐字节绑定，并核对包／锁摘要／提交／身份／验证器；这项离线检查不重新验签或刷新TUF。每份原Git blob／归档摘要另验；此链不证明原生二进制可复现，不代替发行审视。', '', '| 包 | 版本 | 对应提交原文 |', '| --- | --- | --- |']
    for package in report['packages']:
        if package['status'] == 'upstream-text-collected':
            links = '、'.join(f"[{document['source_path']}]({document['source_url']})" for document in package['documents'] if document.get('evidence') in ('upstream-vcs-commit','upstream-npm-publish','upstream-npm-attestation-reviewed','source-referenced-official-license'))
            links += ''.join(f"、[固定源码引用]({document['reference']['source_url']})" for document in package['documents'] if document.get('evidence') == 'source-referenced-official-license')
            rows.append(f"| {cell(package['name'])} | {cell(package['version'])} | {links} |")
    rows += ['', '源码明确引用的官方正文以source-referenced-official-license独立标记；记录中的reference绑定固定提交源文件、安装源码、归档源文件与其明确许可URL，正文绑定Mozilla官方纯文本URL及摘要。此方式只适用于已审阅的MPL2.0引用，不自动跟随任意URL，不替代源码提供与完整发行义务核验。', '', '## 缺项调查证据', '', '固定版本的补充调查见[验证索引](validation/README.md)，当前缺项以上表及机器索引为准。不把同名通用SPDX文本或未绑定提交的主包许可冒充该包原文。', '', '## 可复现核对', '', '输入锁或包清单变化时，先重新生成声明清单，再使用同一批Cargo元数据更新本归档。只读核对：', '', '```bash', f"python3 scripts/collect_license_texts.py {metadata_cli_args(report['source_inputs'])} --check", '```', '', '工具只读取对应已安装包内的许可／声明候选与显式license-file及显式归档证据；不执行依赖代码，不跟随许可链接，不安装缺失平台包。每文件1MiB、唯一原文32MiB、读取64MiB、遍历20万文件上限；超限或输入不一致不发布完整归档。缺项、仅锁证据与系统库／其他非目标平台增量均保留，未将某个SPDX声明当作已取得原文。', '']
    return '\n'.join(rows)


def write_output(path, body):
    if path.is_symlink():
        raise ValueError('unsafe_output_path')
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix='.license-texts-', delete=False) as output:
            temporary = Path(output.name)
            output.write(body)
            output.flush()
            os.fsync(output.fileno())
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo-metadata',type=Path,action='append',required=True)
    parser.add_argument('--check',action='store_true',help='仅核对输入与已归档原文／索引，不写入文件')
    parser.add_argument('--portable',action='store_true',help='配合 --check 允许在不同路径主机生成的 Cargo 元数据，仍逐包校验锁文件、清单与原文')
    args = parser.parse_args()
    if args.portable and not args.check:
        parser.error('--portable 仅可配合 --check 使用')
    project = Path(__file__).resolve().parent.parent
    report, bundle = collect(project,project/'docs/dependency-licenses.json',args.cargo_metadata,verify_metadata_digest=not args.portable)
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
