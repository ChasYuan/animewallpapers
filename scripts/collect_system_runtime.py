"""只读盘点本项目可信普通ELF的本机链接闭包及pacman许可声明，不执行安装或网络请求。"""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

PROJECT=Path(__file__).resolve().parents[1]
LICENSE_ROOT=Path('/usr/share/licenses')

def validate_snapshot(value, binary_sha, collector_sha):
    """校验随包证据的范围与内部绑定；不按证据中的路径访问宿主文件。"""
    def require(condition):
        if not condition:raise ValueError('runtime_snapshot_contract')
    def integer(value, maximum):return type(value) is int and 0<=value<=maximum
    def string(value, limit=4096):return isinstance(value,str) and 0<len(value)<=limit and not any(ord(c)<32 for c in value)
    def digest(value):return isinstance(value,str) and re.fullmatch('[0-9a-f]{64}',value) is not None
    def absolute(value, roots):
        return string(value) and '..' not in Path(value).parts and any(Path(value).is_relative_to(root) for root in roots)
    fields={'schema_version','captured_at','binary','binary_sha256','collector_sha256','collection_passed',
            'direct_needed','direct_bindings','unbound_direct_needed','libraries','virtual','missing','unparsed',
            'packages','consistent_files','stable_package_versions_and_declarations','raw_directory','summary','limitations'}
    require(isinstance(value,dict) and set(value)==fields)
    require(type(value['schema_version']) is int and value['schema_version']==1)
    require(all(value[key] is True for key in ('collection_passed','consistent_files','stable_package_versions_and_declarations')))
    require(digest(binary_sha) and digest(collector_sha) and value['binary_sha256']==binary_sha and value['collector_sha256']==collector_sha)
    require(value['binary']=='.tools/target/release/anime-wallpaper')
    require(string(value['captured_at'],64))
    try:stamp=datetime.datetime.fromisoformat(value['captured_at'])
    except ValueError:raise ValueError('runtime_snapshot_contract') from None
    require(stamp.tzinfo is not None)
    require(string(value['raw_directory']) and value['raw_directory'].startswith('.tools/runtime/system-runtime-') and '..' not in Path(value['raw_directory']).parts)
    require(all(value[key]==[] for key in ('unbound_direct_needed','missing','unparsed')))
    libraries=value['libraries'];packages=value['packages'];direct=value['direct_needed']
    require(isinstance(libraries,list) and 0<len(libraries)<=512 and isinstance(packages,list) and 0<len(packages)<=256)
    require(isinstance(direct,list) and 0<len(direct)<=512 and all(string(name,256) and '/' not in name for name in direct) and len(set(direct))==len(direct))
    require(isinstance(value['virtual'],list) and len(value['virtual'])<=16 and all(string(item,256) for item in value['virtual']))
    require(isinstance(value['limitations'],list) and 0<len(value['limitations'])<=16 and all(string(item,2048) for item in value['limitations']))
    names=[];license_count=0;gap_count=0;without=[]
    for package in packages:
        require(isinstance(package,dict) and set(package)=={'name','version','license_declaration','metadata_sha256','file_list_sha256','license_path_gaps','license_files','license_file_scope'})
        name=package['name'];require(string(name,256) and re.fullmatch('[A-Za-z0-9@._+\\-]+',name) is not None);names.append(name)
        require(string(package['version'],256) and string(package['license_declaration'],2048) and string(package['license_file_scope'],2048))
        require(digest(package['metadata_sha256']) and digest(package['file_list_sha256']))
        files=package['license_files'];gaps=package['license_path_gaps']
        require(isinstance(files,list) and len(files)<=256 and isinstance(gaps,list) and len(gaps)<=256)
        license_count+=len(files);gap_count+=len(gaps)
        if not files:without.append(name)
        for entry in files:
            require(isinstance(entry,dict) and set(entry)=={'path','resolved','bytes','sha256','binding'})
            require(absolute(entry['path'],('/usr/share/licenses',)) and absolute(entry['resolved'],('/usr/share/licenses','/usr/share/doc')))
            require(integer(entry['bytes'],4*1024*1024) and digest(entry['sha256']) and entry['binding'] in ('license_root','same_package_listed_document'))
        for gap in gaps:
            require(isinstance(gap,dict) and set(gap)=={'path','reason'} and absolute(gap['path'],('/usr/share/licenses',)))
            require(gap['reason'] in ('listed_license_path_unavailable','outside_license_root_not_read'))
    require(len(set(names))==len(names) and license_count<=4096 and gap_count<=4096)
    total_bytes=0
    for row in libraries:
        require(isinstance(row,dict) and set(row) in ({'soname','path','resolved','bytes','sha256','owners'},{'soname','path','resolved','bytes','sha256','owners','requested_path'}))
        require(string(row['soname'],256) and '/' not in row['soname'] and digest(row['sha256']) and integer(row['bytes'],512*1024*1024) and row['bytes']>0)
        require(all(absolute(row[key],('/usr/lib','/usr/lib64','/lib','/lib64')) for key in ('path','resolved')))
        if 'requested_path' in row:require(absolute(row['requested_path'],('/usr/lib','/usr/lib64','/lib','/lib64')))
        owners=row['owners'];require(isinstance(owners,list) and 0<len(owners)<=16 and all(isinstance(item,str) and item in names for item in owners) and len(set(owners))==len(owners))
        total_bytes+=row['bytes']
    require(total_bytes<=4*1024**3)
    require(set(names)=={owner for row in libraries for owner in row['owners']})
    bindings=[]
    for name in direct:
        matches=[row for row in libraries if row['soname']==name];require(len(matches)==1)
        row=matches[0];bindings.append({'needed':name,'resolved':row['resolved'],'owners':row['owners']})
    require(value['direct_bindings']==bindings)
    summary={'libraries':len(libraries),'packages':len(packages),'package_license_files':license_count,
             'license_path_gaps':gap_count,'packages_without_listed_license_file':sorted(without)}
    require(value['summary']==summary and all(type(value['summary'][key]) is int for key in ('libraries','packages','package_license_files','license_path_gaps')))
    return {'captured_at':value['captured_at'],'binary_sha256':binary_sha,'collector_sha256':collector_sha,**summary}

def sha(path,limit=512*1024*1024):
    before=path.stat()
    if not path.is_file() or before.st_size>limit:raise ValueError('file_budget_or_type')
    digest=hashlib.sha256()
    with path.open('rb') as source:
        for chunk in iter(lambda:source.read(1024*1024),b''):digest.update(chunk)
    after=path.stat()
    if (before.st_dev,before.st_ino,before.st_size,before.st_mtime_ns)!=(after.st_dev,after.st_ino,after.st_size,after.st_mtime_ns):raise ValueError('file_changed_during_hash')
    return digest.hexdigest()

def parse_ldd(body):
    libraries=[];virtual=[];missing=[];unparsed=[]
    for line in body.splitlines():
        line=line.strip()
        if not line:continue
        if re.fullmatch(r'linux-vdso[^ ]* \(0x[0-9a-fA-F]+\)',line):virtual.append(line.split()[0]);continue
        match=re.fullmatch(r'([^ ]+) => not found',line)
        if match:missing.append(match[1]);continue
        match=re.fullmatch(r'([^ ]+) => (/.*?) \(0x[0-9a-fA-F]+\)',line)
        if match:
            row={'soname':Path(match[1]).name,'path':match[2]}
            if match[1].startswith('/'):row['requested_path']=match[1]
            libraries.append(row);continue
        match=re.fullmatch(r'(/.*?) \(0x[0-9a-fA-F]+\)',line)
        if match:libraries.append({'soname':Path(match[1]).name,'path':match[1]});continue
        unparsed.append(line)
    if len(libraries)>512:raise ValueError('runtime_library_count_budget')
    return {'libraries':libraries,'virtual':virtual,'missing':missing,'unparsed':unparsed}

def package_info(body,expected):
    fields={};current=None
    for line in body.splitlines():
        match=re.match(r'^([A-Za-z][A-Za-z ]*?)\s*:\s*(.*)$',line)
        if match:current=match[1].strip();fields[current]=match[2].strip()
        elif line.startswith(' ') and current:fields[current]+=' '+line.strip()
    if fields.get('Name')!=expected or not fields.get('Version') or not fields.get('Licenses'):raise ValueError('package_metadata_incomplete')
    return {'name':expected,'version':fields['Version'],'license_declaration':fields['Licenses']}

def direct_bindings(direct,libraries):
    bindings=[];missing=[]
    for name in direct:
        matches=[row for row in libraries if row['soname']==name]
        if len(matches)!=1:missing.append(name);continue
        row=matches[0]
        if row.get('requested_path') and Path(row['requested_path']).resolve(strict=True)!=Path(row['resolved']):
            missing.append(name);continue
        bindings.append({'needed':name,'resolved':row['resolved'],'owners':row['owners']})
    return bindings,missing

def license_evidence(paths,root=LICENSE_ROOT,gaps=None,doc_root=Path('/usr/share/doc')):
    listed={str(Path(value)) for value in paths}
    entries=[]
    for value in paths:
        path=Path(value)
        if not path.is_relative_to(root):continue
        try:resolved=path.resolve(strict=True)
        except OSError:
            if gaps is None:raise
            gaps.append({'path':str(path),'reason':'listed_license_path_unavailable'});continue
        # 文档目录中的同包列举目标可作为链接原文；其他根外目标仍拒绝读取。
        same_package_doc=resolved.is_relative_to(doc_root.resolve()) and str(resolved) in listed
        if not resolved.is_relative_to(root.resolve()) and not same_package_doc:
            if gaps is None:raise ValueError('license_path_outside_root')
            gaps.append({'path':str(path),'reason':'outside_license_root_not_read'});continue
        if not resolved.is_file():continue
        if len(entries)>=256:raise ValueError('license_file_count_budget')
        entries.append({'path':str(path),'resolved':str(resolved),'bytes':resolved.stat().st_size,'sha256':sha(resolved,4*1024*1024),'binding':'same_package_listed_document' if same_package_doc else 'license_root'})
    return entries

def collect(output,raw):
    binary=(PROJECT/'.tools/target/release/anime-wallpaper').resolve(strict=True)
    output=output.resolve();raw=raw.resolve()
    if not output.is_relative_to(PROJECT) or not raw.is_relative_to(PROJECT/'.tools/runtime') or output.exists() or raw.exists():raise ValueError('fresh_project_evidence_paths_required')
    if any(os.environ.get(key) for key in ('LD_PRELOAD','LD_LIBRARY_PATH')):raise ValueError('loader_override_present')
    raw.mkdir(mode=0o700)
    def command(args,label,allow_missing=False):
        result=subprocess.run(args,env={'PATH':'/usr/bin:/bin','LC_ALL':'C'},stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15,check=False)
        if len(result.stdout.encode())+len(result.stderr.encode())>1024*1024:raise ValueError('command_output_budget')
        (raw/(label+'.txt')).write_text(result.stdout)
        if result.returncode and not allow_missing:raise ValueError('local_command_failed_'+label)
        return result
    binary_sha=sha(binary);source_sha=sha(Path(__file__))
    linked=command(['/usr/bin/ldd',str(binary)],'ldd');parsed=parse_ldd(linked.stdout)
    dynamic=command(['/usr/bin/readelf','-d',str(binary)],'readelf-dynamic')
    direct=re.findall(r'\(NEEDED\).*?Shared library: \[([^\]]+)\]',dynamic.stdout)
    packages={};owners={};total_bytes=0
    def owner(path):
        if path not in owners:
            found=command(['/usr/bin/pacman','-Qqo','--',path],'owner-'+str(len(owners)),True)
            names=found.stdout.splitlines() if found.returncode==0 else []
            if any(not re.fullmatch(r'[A-Za-z0-9@._+\-]+',name) for name in names):raise ValueError('invalid_package_owner')
            owners[path]=names
        return owners[path]
    for row in parsed['libraries']:
        path=Path(row['path']);resolved=path.resolve(strict=True);size=resolved.stat().st_size;total_bytes+=size
        if total_bytes>4*1024**3:raise ValueError('runtime_total_byte_budget')
        alias_owners=owner(row['requested_path']) if row.get('requested_path') else []
        row.update(resolved=str(resolved),bytes=size,sha256=sha(resolved),owners=sorted(set(owner(str(path))+owner(str(resolved))+alias_owners)))
        for name in row['owners']:
            if name in packages:continue
            if len(packages)>=256:raise ValueError('package_count_budget')
            info=command(['/usr/bin/pacman','-Qi','--',name],name+'-info')
            record=package_info(info.stdout,name)
            listing=command(['/usr/bin/pacman','-Qlq','--',name],name+'-files')
            record['metadata_sha256']=hashlib.sha256(info.stdout.encode()).hexdigest()
            record['file_list_sha256']=hashlib.sha256(listing.stdout.encode()).hexdigest()
            record['license_path_gaps']=[]
            record['license_files']=license_evidence(listing.stdout.splitlines(),gaps=record['license_path_gaps'])
            record['license_file_scope']='Files listed by this installed package under /usr/share/licenses, including links to documents listed by the same package under /usr/share/doc; no legal completeness inference.'
            packages[name]=record
    consistent=sha(binary)==binary_sha and sha(Path(__file__))==source_sha
    for row in parsed['libraries']:
        if Path(row['path']).resolve(strict=True)!=Path(row['resolved']) or sha(Path(row['resolved']))!=row['sha256']:consistent=False
    stable_packages=True
    for name,record in packages.items():
        current=package_info(command(['/usr/bin/pacman','-Qi','--',name],name+'-info-final').stdout,name)
        if current['version']!=record['version'] or current['license_declaration']!=record['license_declaration']:stable_packages=False
        listing=command(['/usr/bin/pacman','-Qlq','--',name],name+'-files-final')
        if hashlib.sha256(listing.stdout.encode()).hexdigest()!=record['file_list_sha256']:stable_packages=False
        if any(Path(entry['path']).resolve(strict=True)!=Path(entry['resolved']) or sha(Path(entry['resolved']),4*1024*1024)!=entry['sha256'] for entry in record['license_files']):consistent=False
    bindings,unbound=direct_bindings(direct,parsed['libraries'])
    complete=bool(direct and parsed['libraries']) and not unbound and not parsed['missing'] and not parsed['unparsed'] and all(row['owners'] for row in parsed['libraries']) and consistent and stable_packages
    report={'schema_version':1,'captured_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'binary':str(binary.relative_to(PROJECT)),'binary_sha256':binary_sha,'collector_sha256':source_sha,'collection_passed':complete,'direct_needed':direct,'direct_bindings':bindings,'unbound_direct_needed':unbound,**parsed,'packages':sorted(packages.values(),key=lambda row:row['name']),'consistent_files':consistent,'stable_package_versions_and_declarations':stable_packages,'raw_directory':str(raw.relative_to(PROJECT)),
        'summary':{'libraries':len(parsed['libraries']),'packages':len(packages),'package_license_files':sum(len(row['license_files']) for row in packages.values()),'license_path_gaps':sum(len(row['license_path_gaps']) for row in packages.values()),'packages_without_listed_license_file':[name for name,row in sorted(packages.items()) if not row['license_files']]},
        'limitations':['Installed CachyOS Linux loader resolution only; not AppImage, GNOME or macOS evidence.','DT_NEEDED/loader closure omits dlopen plugins, WebKit child executables, codecs, GPU drivers and runtime-only resources not resolved here.','Package declarations and installed file hashes are evidence, not license choice, legal review, complete attribution/source offer or permission to redistribute.','No package-specific original file is a gap here; shared license texts are not silently substituted. No network, install, upgrade or system configuration changes.']}
    output.parent.mkdir(parents=True,exist_ok=True)
    with output.open('x') as file:json.dump(report,file,ensure_ascii=False,indent=2);file.write('\n')
    return report

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--raw',type=Path,required=True)
    args=p.parse_args();result=collect(args.output,args.raw);print(json.dumps({'passed':result['collection_passed'],**result['summary']},ensure_ascii=False,indent=2));raise SystemExit(0 if result['collection_passed'] else 1)
