"""向官方OSV只查询当前锁中的公开注册表包名/版本，保留完整性与覆盖边界。"""
import argparse
from datetime import datetime,timezone
import hashlib
import json
from pathlib import Path
import re
import urllib.request
from urllib.parse import quote

PUBLIC_NPM_SCOPES={'@jridgewell','@oxc-project','@rolldown','@sveltejs','@types'}
CONTROLS=[{'package':{'ecosystem':'crates.io','name':'time'},'version':'0.1.44'},
          {'package':{'ecosystem':'npm','name':'lodash'},'version':'4.17.11'}]


def digest(body):return hashlib.sha256(body).hexdigest()


def prepare(project):
    inventory_body=(project/'docs/dependency-licenses.json').read_bytes();inventory=json.loads(inventory_body)
    for path,key in [('backend/Cargo.lock','cargo_lock_sha256'),('package-lock.json','package_lock_sha256')]:
        if digest((project/path).read_bytes())!=inventory['inputs'][key]:raise ValueError('inventory_lock_changed')
    inputs=inventory['inputs']
    metadata_entries=inputs['cargo_metadata_files'] if 'cargo_metadata_files' in inputs else [{'filename':inputs['cargo_metadata_filename'],'sha256':inputs['cargo_metadata_sha256']}]
    cargo=set()
    for entry in metadata_entries:
        metadata=project/'.tools/runtime'/entry['filename']
        body=metadata.read_bytes()
        if digest(body)!=entry['sha256']:raise ValueError('inventory_metadata_changed')
        packages=json.loads(body)['packages']
        if any(item.get('source') is None and item['name'] != 'anime-wallpaper' for item in packages):
            raise ValueError('local_dependency_requires_review')
        cargo.update((item['name'],item['version']) for item in packages
                     if item.get('source')=='registry+https://github.com/rust-lang/crates.io-index')
    lock=json.loads((project/'package-lock.json').read_bytes())['packages']
    rows=[];skipped=0
    for ecosystem,key in [('crates.io','cargo'),('npm','npm')]:
        for item in inventory[key]:
            name,version=item['name'],item['version']
            public=(name,version) in cargo if key=='cargo' else (
                (not name.startswith('@') or name.split('/')[0] in PUBLIC_NPM_SCOPES)
                and any(entry.get('version')==version and entry.get('resolved','').startswith('https://registry.npmjs.org/')
                        for path,entry in lock.items() if path.endswith('node_modules/'+name)))
            if not public:skipped+=1;continue
            rows.append({'package':{'ecosystem':ecosystem,'name':name},'version':version,
                         'scope':'cargo-all-features-build-test-included' if key=='cargo' else item['evidence']})
    return rows,{'inventory_sha256':digest(inventory_body),'inputs':inventory['inputs'],'skipped_non_public_or_unbound':skipped}


def parse_batch(value,count):
    if not isinstance(value,dict) or set(value)!={'results'} or not isinstance(value['results'],list) or len(value['results'])!=count:
        raise ValueError('invalid_osv_result_count')
    for row in value['results']:
        if not isinstance(row,dict) or set(row)-{'vulns','next_page_token'} or not isinstance(row.get('vulns',[]),list):
            raise ValueError('invalid_osv_result')
        token=row.get('next_page_token','')
        if not isinstance(token,str) or len(token)>4096:raise ValueError('invalid_osv_page_token')
        for vuln in row.get('vulns',[]):
            if not isinstance(vuln,dict) or set(vuln)!={'id','modified'} \
                    or not isinstance(vuln['id'],str) or not re.fullmatch('[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}',vuln['id']) \
                    or not isinstance(vuln['modified'],str) or not 1<=len(vuln['modified'])<=100:
                raise ValueError('invalid_osv_vulnerability')
    return value['results']


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs):return None


def fetch(path,body=None):
    request=urllib.request.Request('https://api.osv.dev'+path,data=body,
        headers={'Content-Type':'application/json','User-Agent':'animewallpaper-dependency-review'})
    with urllib.request.build_opener(NoRedirect).open(request,timeout=20) as response:
        data=response.read(4*1024*1024+1)
    if len(data)>4*1024*1024:raise ValueError('osv_response_budget')
    return data


def run(project,output):
    rows,binding=prepare(project);output.mkdir(parents=True,exist_ok=False,mode=0o700)
    source=Path(__file__).read_bytes();(output/'sampler.py').write_bytes(source)
    queries=CONTROLS+[{key:row[key] for key in ('package','version')} for row in rows]
    payload={'queries':queries};(output/'queries.json').write_text(json.dumps(payload,indent=2)+'\n')
    report={'schema_version':1,'complete':False,'queried_at_utc':datetime.now(timezone.utc).isoformat(),
            'api':'https://api.osv.dev/v1/querybatch','documentation':'https://google.github.io/osv.dev/post-v1-querybatch/',
            'sampler_sha256':digest(source),**binding,'records':len(rows),
            'scope':'version query snapshot only; Linux/Windows x86_64 Cargo union (all-features/build/test) and lock-only optional npm packages included; excludes system GTK/NSS/graphics/Secret Service and Windows OS native runtime, unpublished vulnerabilities, reachability and non-Linux/Windows Cargo targets'}
    results=[{} for _ in queries];pending=[(i,query) for i,query in enumerate(queries)];responses=[]
    try:
        for page in range(3):
            next_pending=[]
            for start in range(0,len(pending),100):
                batch=pending[start:start+100]
                raw=fetch('/v1/querybatch',json.dumps({'queries':[query for _,query in batch]}).encode())
                name=f'response-{page}-{start//100}.json';(output/name).write_bytes(raw)
                responses.append({'file':name,'sha256':digest(raw),'queries':len(batch)})
                for (index,query),value in zip(batch,parse_batch(json.loads(raw),len(batch))):
                    for vuln in value.get('vulns',[]):results[index][vuln['id']]=vuln['modified']
                    token=value.get('next_page_token')
                    if token:next_pending.append((index,{**query,'page_token':token}))
            pending=next_pending
            if not pending:break
        if pending:raise ValueError('osv_pagination_incomplete')
        if not all(results[index] for index in range(len(CONTROLS))):raise ValueError('osv_positive_control_missing')
        report['positive_controls']=[{**query,'ids':sorted(results[index])} for index,query in enumerate(CONTROLS)]
        matched=[{**row,'ids':sorted(result)} for row,result in zip(rows,results[len(CONTROLS):]) if result]
        report.update(complete=True,matched=matched,matched_records=len(matched),no_match_records=len(rows)-len(matched),responses=responses)
    except Exception as error:
        report.update(failure=str(error) if isinstance(error,ValueError) else type(error).__name__,responses=responses)
    (output/'summary.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


def details(output):
    report=json.loads((output/'summary.json').read_bytes())
    if report.get('complete') is not True:raise ValueError('incomplete_batch')
    ids=sorted({identity for row in report['matched'] for identity in row['ids']})
    if len(ids)>50 or any(not re.fullmatch('[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}',identity) for identity in ids):
        raise ValueError('advisory_detail_budget')
    directory=output/'details';directory.mkdir(exist_ok=False)
    rows=[]
    for identity in ids:
        raw=fetch('/v1/vulns/'+quote(identity,safe=''));value=json.loads(raw)
        if value.get('id')!=identity:raise ValueError('advisory_identity_changed')
        (directory/(identity+'.json')).write_bytes(raw)
        rows.append({'id':identity,'sha256':digest(raw),'source':'https://api.osv.dev/v1/vulns/'+quote(identity,safe=''),
                     'summary':value.get('summary'),'withdrawn':value.get('withdrawn'),
                     'affected':value.get('affected'),'references':value.get('references'),
                     'database_specific':value.get('database_specific')})
    (output/'details.json').write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n')
    return rows


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--details',action='store_true',help='仅补读已有批次的命中详情，不重发包版本查询')
    args=parser.parse_args()
    if args.details:
        result=details(args.output);print(json.dumps([{'id':row['id'],'summary':row['summary']} for row in result]));raise SystemExit(0)
    result=run(Path.cwd(),args.output)
    print(json.dumps({key:result.get(key) for key in ('complete','records','matched_records','no_match_records','failure')}))
    raise SystemExit(0 if result['complete'] else 1)
