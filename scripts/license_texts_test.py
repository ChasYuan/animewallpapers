"""许可原文归档的输入绑定、路径和原文字节／输出保护。"""
import hashlib
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import collect_license_texts as archive
from collect_licenses import collect as inventory


class LicenseTextsTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-license-test-')
        self.addCleanup(self.temporary.cleanup)
        self.project = Path(self.temporary.name).resolve()
        (self.project/'src-tauri').mkdir()
        (self.project/'docs').mkdir()
        (self.project/'src-tauri/Cargo.toml').write_text('[package]\nname="app"\nversion="0.1.0"\n')
        (self.project/'src-tauri/Cargo.lock').write_text('# test lock\n')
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
        self.meta={'resolve':{'root':'app','nodes':[{'id':'app','deps':[{'pkg':'fixture'}]},{'id':'fixture','deps':[]}]},'packages':[{'id':'app','name':'app','version':'0.1.0','manifest_path':str(self.project/'src-tauri/Cargo.toml'),'license':None},{'id':'fixture','name':'fixture','version':'1.0.0','manifest_path':str(self.crate/'Cargo.toml'),'license':'MIT','license_file':None}]}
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
        for path in (self.project/'src-tauri/Cargo.lock',self.project/'package-lock.json',self.metadata,self.crate/'Cargo.toml',self.npm/'package.json'):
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


if __name__=='__main__':
    unittest.main()
