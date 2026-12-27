"""许可原文归档的输入绑定、路径和原文字节／输出保护。"""
import hashlib
import base64
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import collect_license_texts as archive
from collect_licenses import check_archived, collect as inventory, render as render_inventory


class LicenseTextsTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-license-test-')
        self.addCleanup(self.temporary.cleanup)
        self.project = Path(self.temporary.name).resolve()
        (self.project/'backend').mkdir()
        (self.project/'docs').mkdir()
        (self.project/'backend/Cargo.toml').write_text('[package]\nname="app"\nversion="0.1.0"\n')
        (self.project/'backend/Cargo.lock').write_text('# test lock\n')
        self.crate = self.project/'.tools/cargo/registry/src/test/fixture-1.0.0'
        self.crate.mkdir(parents=True)
        (self.crate/'Cargo.toml').write_text('[package]\nname="fixture"\nversion="1.0.0"\nlicense="MIT"\n')
        self.original = b'Copyright fixture\r\n\r\nPermission is granted for this test fixture.\r\n'
        (self.crate/'LICENSE-MIT').write_bytes(self.original)
        (self.crate/'NOTICE').write_bytes(b'Fixture notice\n')
        self.npm = self.project/'node_modules/fixture'
        self.npm.mkdir(parents=True)
        (self.npm/'package.json').write_text(json.dumps({'name':'fixture','version':'1.0.0','license':'MIT'}))
        (self.npm/'LICENSE').write_bytes(self.original)
        lock={'packages':{'':{},'node_modules/fixture':{'version':'1.0.0','license':'MIT'},'node_modules/optional':{'version':'2.0.0','license':'ISC','optional':True}}}
        (self.project/'package-lock.json').write_text(json.dumps(lock))
        self.metadata=self.project/'metadata.json'
        self.meta={'resolve':{'root':'app','nodes':[{'id':'app','deps':[{'pkg':'fixture'}]},{'id':'fixture','deps':[]}]},'packages':[{'id':'app','name':'app','version':'0.1.0','manifest_path':str(self.project/'backend/Cargo.toml'),'license':None},{'id':'fixture','name':'fixture','version':'1.0.0','manifest_path':str(self.crate/'Cargo.toml'),'license':'MIT','license_file':None}]}
        self.meta['packages'][1]['source']='registry+https://github.com/rust-lang/crates.io-index'
        self.index=self.project/'docs/dependency-licenses.json'
        self.refresh()

    def refresh(self):
        self.metadata.write_text(json.dumps(self.meta))
        self.index.write_text(json.dumps(inventory(self.project,self.metadata)))

    def collect(self):
        return archive.collect(self.project,self.index,self.metadata)

    def supplement(self):
        commit='1'*40
        (self.crate/'.cargo_vcs_info.json').write_text(json.dumps({'git':{'sha1':commit},'path_in_vcs':'fixture'}))
        folder=self.project/'docs/licenses/upstream';folder.mkdir(parents=True)
        path=folder/'fixture.txt';path.write_bytes(self.original)
        package=json.loads(self.index.read_text())['cargo'][0]
        document={'archive_path':'docs/licenses/upstream/fixture.txt','sha256':hashlib.sha256(self.original).hexdigest(),'source_path':'LICENSE','source_url':f'https://github.com/fixture/repository/blob/{commit}/LICENSE','source_blob_sha1':hashlib.sha1(b'blob '+str(len(self.original)).encode()+b'\0'+self.original).hexdigest()}
        manifest={'schema_version':1,'packages':[{'ecosystem':'cargo','name':'fixture','version':'1.0.0','manifest_sha256':package['manifest_sha256'],'commit':commit,'package_path':'fixture','repository':'fixture/repository','documents':[document]}]}
        output=self.project/'docs/dependency-license-supplements.json';output.write_text(json.dumps(manifest))
        return output,manifest,path

    def npm_supplement(self,parent=False):
        output,manifest,path=self.supplement();manifest['schema_version']=2
        repository={'url':'git+https://github.com/fixture/repository.git'}
        actual=json.loads((self.npm/'package.json').read_text());actual['repository']=repository
        (self.npm/'package.json').write_text(json.dumps(actual))
        lock=json.loads((self.project/'package-lock.json').read_text())
        dist={'integrity':'sha512-fixture','tarball':'https://registry.npmjs.org/fixture/-/fixture-1.0.0.tgz'}
        lock['packages']['node_modules/fixture'].update(integrity=dist['integrity'],resolved=dist['tarball'])
        value={'name':'fixture','version':'1.0.0','license':'MIT','repository':repository,'dist':dist,'gitHead':None if parent else '1'*40}
        metadata=self.project/'docs/licenses/upstream/npm-fixture.json';metadata.write_text(json.dumps(value))
        proof={'metadata':str(metadata.relative_to(self.project)),'metadata_sha256':archive.digest(metadata.read_bytes()),'parent':None}
        if parent:
            installed=self.project/'node_modules/fixture-parent';installed.mkdir()
            actual={'name':'fixture-parent','version':'1.0.0','license':'MIT','repository':repository,'optionalDependencies':{'fixture':'1.0.0'}}
            (installed/'package.json').write_text(json.dumps(actual))
            dist={'integrity':'sha512-parent','tarball':'https://registry.npmjs.org/fixture-parent/-/fixture-parent-1.0.0.tgz'}
            lock['packages']['node_modules/fixture-parent']={**actual,'integrity':dist['integrity'],'resolved':dist['tarball']}
            value={**actual,'dist':dist,'gitHead':'1'*40}
            metadata=self.project/'docs/licenses/upstream/npm-parent.json';metadata.write_text(json.dumps(value))
            proof['parent']={'name':'fixture-parent','version':'1.0.0','manifest_sha256':archive.digest((installed/'package.json').read_bytes()),'metadata':str(metadata.relative_to(self.project)),'metadata_sha256':archive.digest(metadata.read_bytes())}
        (self.project/'package-lock.json').write_text(json.dumps(lock));self.refresh()
        package=json.loads(self.index.read_text())['npm'];package=next(item for item in package if item['name']=='fixture')
        entry={**manifest['packages'][0],'ecosystem':'npm','package_path':'','manifest_sha256':package['manifest_sha256'],'published':proof}
        manifest['packages'].append(entry);output.write_text(json.dumps(manifest))
        return output,manifest

    def test_exact_crlf_text_deduplicated_with_per_package_provenance_and_lock_only_gap(self):
        report,bundle=self.collect()
        self.assertEqual(report['coverage']['license-text-collected'],2)
        self.assertEqual(report['coverage']['not-installed'],1)
        self.assertEqual(len(report['texts']),2)
        for text in report['texts']:
            body=bundle[text['offset']:text['offset']+text['bytes']]
            self.assertEqual(hashlib.sha256(body).hexdigest(),text['sha256'])
        self.assertIn(self.original,bundle)
        self.assertEqual(self.collect(),(report,bundle))
        self.assertEqual(hashlib.sha256(bundle).hexdigest(),report['bundle_sha256'])

    def test_changed_lock_manifest_or_metadata_cannot_publish_stale_inventory(self):
        for path in (self.project/'backend/Cargo.lock',self.project/'package-lock.json',self.metadata,self.crate/'Cargo.toml',self.npm/'package.json'):
            body=path.read_bytes()
            path.write_bytes(body+b'\n')
            try:
                with self.assertRaises(ValueError): self.collect()
            finally: path.write_bytes(body)

    def test_links_and_oversize_are_reported_without_reading_external_text(self):
        outside=self.project/'external-secret'
        outside.write_bytes(b'not a license; do not read')
        (self.crate/'LICENSE-link').symlink_to(outside)
        (self.crate/'COPYING-large').write_bytes(b'x'*(archive.MAX_FILE_BYTES+1))
        original_read=archive.read_regular
        def guarded_read(path,*args):
            self.assertNotEqual(path,outside)
            return original_read(path,*args)
        with patch.object(archive,'read_regular',side_effect=guarded_read):
            report,bundle=self.collect()
        row=next(p for p in report['packages'] if p['ecosystem']=='cargo')
        self.assertEqual(row['status'],'partial')
        self.assertEqual(len(row['issues']),2)
        self.assertNotIn(outside.read_bytes(),bundle)
        self.assertTrue((self.crate/'LICENSE-link').is_symlink())

    def test_explicit_escaped_license_file_is_rejected_before_read(self):
        self.meta['packages'][1]['license_file']=str(self.project/'outside')
        self.refresh()
        with self.assertRaisesRegex(ValueError,'unsafe_license_file'): self.collect()

    def test_missing_license_and_nested_license_directory_do_not_become_inferred_text(self):
        (self.crate/'LICENSE-MIT').unlink()
        report,_=self.collect()
        row=next(p for p in report['packages'] if p['ecosystem']=='cargo')
        self.assertEqual(row['status'],'notice-only')
        folder=self.crate/'LICENSES';folder.mkdir()
        (folder/'MIT.txt').write_bytes(self.original)
        (self.crate/'license-generator.js').write_bytes(b'not a license')
        report,bundle=self.collect()
        row=next(p for p in report['packages'] if p['ecosystem']=='cargo')
        self.assertEqual(row['status'],'license-text-collected')
        self.assertNotIn(b'not a license',bundle)

    def test_budget_and_output_link_refusal_preserve_existing_files(self):
        with patch.object(archive,'MAX_TOTAL_BYTES',1):
            with self.assertRaisesRegex(ValueError,'license_(text|read)_budget'): self.collect()
        original=self.project/'original';original.write_bytes(b'keep')
        link=self.project/'output';link.symlink_to(original)
        with self.assertRaisesRegex(ValueError,'unsafe_output_path'): archive.write_output(link,b'new')
        self.assertEqual(original.read_bytes(),b'keep')
        destination=self.project/'archive.txt'
        archive.write_output(destination,b'exact\r\n')
        self.assertEqual(destination.read_bytes(),b'exact\r\n')
        self.assertEqual(list(self.project.glob('.license-texts-*')),[])

    def test_bundled_third_party_notices_and_patents_are_included_as_original_statements(self):
        for name in ('THIRD-PARTY-LICENSE','ThirdPartyNotices.txt','PATENTS','ACKNOWLEDGMENTS'):
            (self.npm/name).write_bytes(('Original '+name+'\n').encode())
        report,bundle=self.collect()
        row=next(p for p in report['packages'] if p.get('install_path')=='node_modules/fixture')
        self.assertEqual(len(row['documents']),5)
        for document in row['documents']:
            self.assertIn((self.npm/document['path']).read_bytes(),bundle)

    def test_upstream_supplement_retains_exact_body_and_is_separate_from_local_evidence(self):
        self.supplement()
        (self.crate/'LICENSE-MIT').unlink();(self.crate/'NOTICE').unlink()
        report,bundle=self.collect()
        row=next(p for p in report['packages'] if p['ecosystem']=='cargo')
        self.assertEqual(row['status'],'upstream-text-collected')
        self.assertEqual(row['documents'][0]['evidence'],'upstream-vcs-commit')
        self.assertEqual(report['coverage']['license-text-collected'],1)
        self.assertEqual(report['coverage']['upstream-text-collected'],1)
        self.assertIn(self.original,bundle)

    def test_supplements_require_matching_package_commit_path_and_original_blob(self):
        output,manifest,path=self.supplement()
        for field,value in [('name','different'),('version','2.0.0'),('manifest_sha256','0'*64),('commit','2'*40),('package_path','elsewhere'),('private','secret')]:
            altered=copy.deepcopy(manifest);altered['packages'][0][field]=value;output.write_text(json.dumps(altered))
            with self.assertRaises(ValueError): self.collect()
        for field,value in [('source_url','https://example.com/latest/LICENSE'),('source_blob_sha1','0'*40),('sha256','0'*64),('archive_path','docs/licenses/upstream/../../../outside')]:
            altered=copy.deepcopy(manifest);altered['packages'][0]['documents'][0][field]=value;output.write_text(json.dumps(altered))
            with self.assertRaises(ValueError): self.collect()
        output.write_text(json.dumps(manifest));path.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError,'supplement_text_changed'): self.collect()

    def referenced_supplement(self):
        output, manifest, path = self.supplement()
        package = manifest['packages'][0]
        self.meta['packages'][1]['license'] = 'MPL-2.0'
        (self.crate/'Cargo.toml').write_text('[package]\nname="fixture"\nversion="1.0.0"\nlicense="MPL-2.0"\n')
        self.refresh()
        package['manifest_sha256'] = archive.digest((self.crate/'Cargo.toml').read_bytes())
        notice = b'/* This Source Code Form is subject to the terms of the Mozilla Public\n * License, v. 2.0. https://mozilla.org/MPL/2.0/. */\n'
        (self.crate/'lib.rs').write_bytes(notice)
        notice_path = path.parent/'notice.rs.txt'
        notice_path.write_bytes(notice)
        body = b'Mozilla Public License Version 2.0\nOfficial text fixture\n'
        path.write_bytes(body)
        manifest['schema_version'] = 4
        package['documents'] = [{'archive_path':str(path.relative_to(self.project)), 'sha256':archive.digest(body),
            'source_path':'MPL-2.0.txt', 'source_url':'https://www.mozilla.org/media/MPL/2.0/index.txt',
            'reference':{'archive_path':str(notice_path.relative_to(self.project)), 'source_path':'fixture/lib.rs',
                'source_url':f"https://github.com/fixture/repository/blob/{package['commit']}/fixture/lib.rs",
                'sha256':archive.digest(notice), 'source_blob_sha1':hashlib.sha1(b'blob '+str(len(notice)).encode()+b'\0'+notice).hexdigest(),
                'license_url':'https://mozilla.org/MPL/2.0/'}}]
        output.write_text(json.dumps(manifest))
        return output, manifest, path, notice_path

    def test_source_reference_retains_distinct_provenance_and_exact_official_text(self):
        _, _, path, _ = self.referenced_supplement()
        (self.crate/'LICENSE-MIT').unlink(); (self.crate/'NOTICE').unlink()
        report, bundle = self.collect()
        row = next(p for p in report['packages'] if p['ecosystem'] == 'cargo')
        self.assertEqual(row['status'], 'upstream-text-collected')
        self.assertEqual(row['documents'][0]['evidence'], 'source-referenced-official-license')
        self.assertIn(path.read_bytes(), bundle)
        self.assertIn('Mozilla', archive.render(report))

    def test_reference_rejects_unbound_url_notice_path_commit_schema_or_license(self):
        output, manifest, _, _ = self.referenced_supplement()
        for field, value in [('license_url','https://example.com/license'), ('source_path','fixture/../lib.rs'),
                ('source_path','other/lib.rs'), ('sha256','0'*64), ('source_blob_sha1','0'*40),
                ('source_url','https://github.com/fixture/repository/blob/main/fixture/lib.rs')]:
            changed = copy.deepcopy(manifest)
            changed['packages'][0]['documents'][0]['reference'][field] = value
            output.write_text(json.dumps(changed))
            with self.assertRaises(ValueError): self.collect()
        changed = copy.deepcopy(manifest); changed['schema_version'] = 3
        output.write_text(json.dumps(changed))
        with self.assertRaises(ValueError): self.collect()
        changed = copy.deepcopy(manifest)
        changed['packages'][0]['documents'][0]['source_url'] = 'https://example.com/MPL-2.0.txt'
        output.write_text(json.dumps(changed))
        with self.assertRaises(ValueError): self.collect()
        output.write_text(json.dumps(manifest))
        self.meta['packages'][1]['license'] = 'MIT'
        (self.crate/'Cargo.toml').write_text('[package]\nname="fixture"\nversion="1.0.0"\nlicense="MIT"\n')
        self.refresh()
        manifest['packages'][0]['manifest_sha256'] = archive.digest((self.crate/'Cargo.toml').read_bytes())
        output.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, 'unbound_official_license_reference'): self.collect()

    def test_reference_changed_or_linked_notice_and_text_cannot_be_collected(self):
        _, _, path, notice_path = self.referenced_supplement()
        notice = (self.crate/'lib.rs').read_bytes()
        for target in (self.crate/'lib.rs', notice_path):
            target.write_bytes(b'changed')
            with self.assertRaises(ValueError): self.collect()
            target.write_bytes(notice)
        (self.crate/'lib.rs').unlink(); (self.crate/'lib.rs').symlink_to(notice_path)
        with self.assertRaises(ValueError): self.collect()
        (self.crate/'lib.rs').unlink(); (self.crate/'lib.rs').write_bytes(notice)
        path.write_bytes(b'changed')
        with self.assertRaises(ValueError): self.collect()

    def test_reference_official_header_and_read_budget_are_checked(self):
        output, manifest, path, _ = self.referenced_supplement()
        path.write_bytes(b'<!doctype html>upstream error page')
        manifest['packages'][0]['documents'][0]['sha256'] = archive.digest(path.read_bytes())
        output.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, 'invalid_official_license_text'): self.collect()
        path.write_bytes(b'Mozilla Public License Version 2.0\nFixture\n')
        manifest['packages'][0]['documents'][0]['sha256'] = archive.digest(path.read_bytes())
        output.write_text(json.dumps(manifest))
        sources = [({'ecosystem':'cargo','name':'fixture','version':'1.0.0',
            'manifest_sha256':archive.digest((self.crate/'Cargo.toml').read_bytes()), 'declared_license':'MPL-2.0'}, self.crate, None)]
        with self.assertRaisesRegex(ValueError, 'license_read_budget'):
            archive.supplements(self.project, sources, {}, 1)

    def test_supplement_link_refusal_and_budget_do_not_mutate_original_evidence(self):
        _,_,path=self.supplement()
        before=path.read_bytes();path.unlink();path.symlink_to(self.crate/'LICENSE-MIT')
        with self.assertRaises(ValueError): self.collect()
        self.assertEqual((self.crate/'LICENSE-MIT').read_bytes(),before)
        path.unlink();path.write_bytes(before)
        sources=[({'ecosystem':'cargo','name':'fixture','version':'1.0.0','manifest_sha256':hashlib.sha256((self.crate/'Cargo.toml').read_bytes()).hexdigest()},self.crate,None)]
        with self.assertRaisesRegex(ValueError,'license_read_budget'): archive.supplements(self.project,sources,{},1)

    def test_npm_publish_commit_requires_lock_integrity_and_preserves_exact_license(self):
        output,manifest=self.npm_supplement();(self.npm/'LICENSE').unlink()
        report,bundle=self.collect();row=next(item for item in report['packages'] if item['ecosystem']=='npm' and item['name']=='fixture')
        self.assertEqual(row['status'],'upstream-text-collected')
        self.assertEqual(row['documents'][0]['evidence'],'upstream-npm-publish');self.assertIn(self.original,bundle)
        for field,value in [('commit','2'*40),('repository','unrelated/repo'),('package_path','wrong')]:
            changed=copy.deepcopy(manifest);changed['packages'][-1][field]=value;output.write_text(json.dumps(changed))
            with self.assertRaises(ValueError):self.collect()

    def test_native_npm_parent_binds_exact_optional_version_and_published_commit(self):
        output,manifest=self.npm_supplement(parent=True)
        report,_=self.collect();row=next(item for item in report['packages'] if item['ecosystem']=='npm' and item['name']=='fixture')
        self.assertEqual(row['documents'][-1]['parent']['name'],'fixture-parent')
        proof=manifest['packages'][-1]['published']['parent'];metadata=self.project/proof['metadata'];original=metadata.read_bytes()
        for field,value in [('gitHead','2'*40),('optionalDependencies',{'fixture':'2.0.0'}),('dist',{'integrity':'different','tarball':'https://registry.npmjs.org/fixture-parent/-/fixture-parent-1.0.0.tgz'})]:
            changed=json.loads(original);changed[field]=value;metadata.write_text(json.dumps(changed))
            mutated=copy.deepcopy(manifest);mutated['packages'][-1]['published']['parent']['metadata_sha256']=archive.digest(metadata.read_bytes());output.write_text(json.dumps(mutated))
            with self.assertRaises(ValueError):self.collect()
        metadata.write_bytes(original);output.write_text(json.dumps(manifest));self.collect()

    def test_npm_provenance_refuses_old_schema_metadata_changes_and_paths(self):
        output,manifest=self.npm_supplement(parent=True)
        for version in (1,True):
            mutated=copy.deepcopy(manifest);mutated['schema_version']=version;output.write_text(json.dumps(mutated))
            with self.assertRaises(ValueError):self.collect()
        for field,value in [('metadata','docs/licenses/upstream/../../../outside'),('metadata_sha256','0'*64),('extra','private')]:
            mutated=copy.deepcopy(manifest);mutated['packages'][-1]['published'][field]=value;output.write_text(json.dumps(mutated))
            with self.assertRaises(ValueError):self.collect()

    def reviewed_provenance(self):
        output,manifest=self.npm_supplement()
        manifest['schema_version']=3
        entry=manifest['packages'][-1];published=entry['published']
        metadata=self.project/published['metadata'];value=json.loads(metadata.read_bytes());value.pop('gitHead')
        value['dist']['integrity']='sha512-'+base64.b64encode(b'\x07'*64).decode()
        metadata.write_text(json.dumps(value));published['metadata_sha256']=archive.digest(metadata.read_bytes())
        lock=json.loads((self.project/'package-lock.json').read_bytes());lock['packages']['node_modules/fixture']['integrity']=value['dist']['integrity']
        (self.project/'package-lock.json').write_text(json.dumps(lock));self.refresh()
        script=self.project/'scripts/verify_npm_provenance.mjs';script.parent.mkdir();script.write_bytes(b'fixture verifier, not an actual signature verification')
        repository='https://github.com/fixture/repository';subject=[{'name':'pkg:npm/fixture@1.0.0','digest':{'sha512':('07'*64)}}]
        provenance='https://slsa.dev/provenance/v1';publish='https://github.com/npm/attestation/tree/main/specs/publish/v0.1'
        def attestation(kind,predicate):
            return {'predicateType':kind,'bundle':{'dsseEnvelope':{'payloadType':'application/vnd.in-toto+json','payload':base64.b64encode(json.dumps({'predicateType':kind,'subject':subject,'predicate':predicate}).encode()).decode()}}}
        entries=[attestation(provenance,{'buildDefinition':{'externalParameters':{'workflow':{'repository':repository,'path':'.github/workflows/publish-to-npm.yml','ref':'refs/heads/main'}},'resolvedDependencies':[{'uri':f'git+{repository}@refs/heads/main','digest':{'gitCommit':entry['commit']}}]}}),attestation(publish,{'name':'fixture','version':'1.0.0','registry':'https://registry.npmjs.org'})]
        raw=self.project/'docs/licenses/upstream/attestations.json';raw.write_text(json.dumps({'attestations':entries}))
        report={'schema_version':1,'verified_at':'2026-10-16T15:00:00Z','provenance_and_publish_verified':True,'name':'fixture','version':'1.0.0','integrity':value['dist']['integrity'],'repository':repository,'commit':entry['commit'],'certificate_identity':repository+'/.github/workflows/publish-to-npm.yml@refs/heads/main','certificate_issuer':'https://token.actions.githubusercontent.com','attestations_sha256':archive.digest(raw.read_bytes()),'lock_sha256':archive.digest((self.project/'package-lock.json').read_bytes()),'verifier_script_sha256':archive.digest(script.read_bytes()),'ctlog_threshold':1,'tlog_threshold':1}
        verified=self.project/'docs/licenses/upstream/verification.json';verified.write_text(json.dumps(report))
        published['reviewed_provenance']={'attestations':str(raw.relative_to(self.project)),'attestations_sha256':archive.digest(raw.read_bytes()),'verification':str(verified.relative_to(self.project)),'verification_sha256':archive.digest(verified.read_bytes())}
        output.write_text(json.dumps(manifest))
        return output,manifest,raw,verified

    def test_reviewed_provenance_binds_receipt_subject_source_and_verifier(self):
        output,manifest,raw,verified=self.reviewed_provenance()
        report,_=self.collect();row=next(p for p in report['packages'] if p['ecosystem']=='npm' and p['name']=='fixture')
        self.assertEqual(row['documents'][-1]['evidence'],'upstream-npm-attestation-reviewed')
        original=verified.read_bytes()
        for field,value in [('schema_version',True),('provenance_and_publish_verified',False),('name','other'),('version','9.0.0'),('integrity','wrong'),('commit','2'*40),('certificate_identity','https://github.com/untrusted/workflow'),('certificate_issuer','https://untrusted.invalid'),('attestations_sha256','0'*64),('lock_sha256','0'*64),('verifier_script_sha256','0'*64),('ctlog_threshold',0),('tlog_threshold',True),('verified_at','2026-10-16')]:
            changed=json.loads(original);changed[field]=value;verified.write_text(json.dumps(changed))
            altered=copy.deepcopy(manifest);altered['packages'][-1]['published']['reviewed_provenance']['verification_sha256']=archive.digest(verified.read_bytes());output.write_text(json.dumps(altered))
            with self.assertRaises(ValueError,msg=field):self.collect()
        verified.write_bytes(original);output.write_text(json.dumps(manifest));self.collect()
        before=raw.read_bytes();raw.write_bytes(before+b' ')
        with self.assertRaisesRegex(ValueError,'reviewed_provenance_changed'):self.collect()
        raw.write_bytes(before)
        (self.project/'scripts/verify_npm_provenance.mjs').write_bytes(b'changed verifier')
        with self.assertRaisesRegex(ValueError,'unbound_provenance_verification'):self.collect()

    def test_reviewed_provenance_requires_schema_and_cannot_mix_commit_authorities(self):
        output,manifest,_,_=self.reviewed_provenance()
        changed=copy.deepcopy(manifest);changed['schema_version']=2;output.write_text(json.dumps(changed))
        with self.assertRaisesRegex(ValueError,'invalid_reviewed_provenance_schema'):self.collect()
        output.write_text(json.dumps(manifest));metadata=self.project/manifest['packages'][-1]['published']['metadata']
        value=json.loads(metadata.read_bytes());value['gitHead']='1'*40;metadata.write_text(json.dumps(value))
        manifest['packages'][-1]['published']['metadata_sha256']=archive.digest(metadata.read_bytes());output.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError,'ambiguous_npm_provenance'):self.collect()

    def test_portable_check_accepts_reformatted_metadata_but_rejects_lock_or_manifest_drift(self):
        report = inventory(self.project, self.metadata)
        (self.project / 'docs/DEPENDENCY_LICENSES.md').write_text(render_inventory(report), encoding='utf-8')
        expected_texts, expected_bundle = self.collect()
        # 模拟另一台构建机重新生成的 metadata（内容等价但字节摘要不同）
        self.metadata.write_text(json.dumps(self.meta, indent=2) + '\n', encoding='utf-8')
        regenerated = inventory(self.project, self.metadata)
        check_archived(self.project, regenerated)
        with self.assertRaisesRegex(ValueError, 'inventory_inputs_changed'):
            self.collect()
        portable_texts, portable_bundle = archive.collect(
            self.project, self.index, self.metadata, verify_metadata_digest=False
        )
        self.assertEqual((portable_texts, portable_bundle), (expected_texts, expected_bundle))
        # 锁文件或包清单变化时，portable 核对仍必须失败
        lock = self.project / 'backend/Cargo.lock'
        original_lock = lock.read_bytes()
        lock.write_bytes(original_lock + b'\n')
        try:
            with self.assertRaisesRegex(ValueError, 'archived_license_inventory_changed'):
                check_archived(self.project, inventory(self.project, self.metadata))
            with self.assertRaisesRegex(ValueError, 'inventory_inputs_changed'):
                archive.collect(self.project, self.index, self.metadata, verify_metadata_digest=False)
        finally:
            lock.write_bytes(original_lock)

    def test_multi_target_metadata_unions_linux_and_windows_crates_and_checks_portable(self):
        win_crate = self.project / '.tools/cargo/registry/src/test/win-fixture-0.61.2'
        win_crate.mkdir(parents=True)
        (win_crate / 'Cargo.toml').write_text('[package]\nname="win-fixture"\nversion="0.61.2"\nlicense="MIT OR Apache-2.0"\n')
        win_license = b'Windows fixture MIT license\n'
        (win_crate / 'license-mit').write_bytes(win_license)
        win_meta = copy.deepcopy(self.meta)
        win_meta['resolve']['nodes'][0]['deps'].append({'pkg': 'win-fixture'})
        win_meta['resolve']['nodes'].append({'id': 'win-fixture', 'deps': []})
        win_meta['packages'].append({
            'id': 'win-fixture',
            'name': 'win-fixture',
            'version': '0.61.2',
            'manifest_path': str(win_crate / 'Cargo.toml'),
            'license': 'MIT OR Apache-2.0',
            'license_file': None,
            'source': 'registry+https://github.com/rust-lang/crates.io-index',
        })
        linux_path = self.project / 'license-metadata-linux.json'
        win_path = self.project / 'license-metadata-windows.json'
        linux_path.write_text(json.dumps(self.meta), encoding='utf-8')
        win_path.write_text(json.dumps(win_meta), encoding='utf-8')
        report = inventory(self.project, [linux_path, win_path])
        self.assertEqual([item['name'] for item in report['cargo']], ['fixture', 'win-fixture'])
        self.assertEqual(len(report['inputs']['cargo_metadata_files']), 2)
        self.index.write_text(json.dumps(report), encoding='utf-8')
        (self.project / 'docs/DEPENDENCY_LICENSES.md').write_text(render_inventory(report), encoding='utf-8')
        texts_report, bundle = archive.collect(self.project, self.index, [linux_path, win_path])
        self.assertEqual(texts_report['coverage']['license-text-collected'], 3)
        self.assertIn(win_license, bundle)
        # 任一目标元数据缺失时拒绝核对
        with self.assertRaisesRegex(ValueError, 'inventory_inputs_changed'):
            archive.collect(self.project, self.index, [linux_path])
        # portable 核对允许元数据重排，但仍核对双目标完整集合
        win_path.write_text(json.dumps(win_meta, indent=2) + '\n', encoding='utf-8')
        check_archived(self.project, inventory(self.project, [linux_path, win_path]))
        portable_report, portable_bundle = archive.collect(
            self.project, self.index, [linux_path, win_path], verify_metadata_digest=False
        )
        self.assertEqual((portable_report, portable_bundle), (texts_report, bundle))


if __name__=='__main__':
    unittest.main()
