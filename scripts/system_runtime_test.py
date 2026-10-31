"""链接清单与许可文件解析的拒绝边界；不调用本机包数据库或安装工具。"""
from pathlib import Path
import tempfile
import unittest
import copy
from collect_system_runtime import parse_ldd,package_info,license_evidence,sha,direct_bindings,validate_snapshot

def snapshot_fixture():
    return {'schema_version':1,'captured_at':'2026-10-22T00:00:00+00:00','binary':'.tools/target/release/anime-wallpaper',
            'binary_sha256':'a'*64,'collector_sha256':'b'*64,'collection_passed':True,
            'direct_needed':['libfixture.so'],'direct_bindings':[{'needed':'libfixture.so','resolved':'/usr/lib/libfixture.so.1','owners':['fixture']}],
            'unbound_direct_needed':[],'libraries':[{'soname':'libfixture.so','path':'/usr/lib/libfixture.so','resolved':'/usr/lib/libfixture.so.1','bytes':1024,'sha256':'c'*64,'owners':['fixture']}],
            'virtual':['linux-vdso.so.1'],'missing':[],'unparsed':[],
            'packages':[{'name':'fixture','version':'1.0-1','license_declaration':'MIT','metadata_sha256':'d'*64,'file_list_sha256':'e'*64,
                         'license_files':[],'license_path_gaps':[],'license_file_scope':'Local package-listed files only.'}],
            'consistent_files':True,'stable_package_versions_and_declarations':True,'raw_directory':'.tools/runtime/system-runtime-fixture-raw',
            'summary':{'libraries':1,'packages':1,'package_license_files':0,'license_path_gaps':0,'packages_without_listed_license_file':['fixture']},
            'limitations':['This is metadata evidence, not complete attribution.']}

class SystemRuntimeTests(unittest.TestCase):
    def test_snapshot_binding_needs_same_program_collector_and_complete_collection(self):
        fixture=snapshot_fixture()
        self.assertEqual(validate_snapshot(fixture,'a'*64,'b'*64)['packages'],1)
        for change in ({'binary_sha256':'f'*64},{'collector_sha256':'f'*64},{'collection_passed':False},
                       {'consistent_files':1},{'stable_package_versions_and_declarations':False},
                       {'schema_version':True},{'captured_at':'2026-10-22'},{'missing':['libmissing.so']},
                       {'raw_directory':'../../private'},{'private_field':'not allowed'}):
            with self.subTest(change=change),self.assertRaisesRegex(ValueError,'runtime_snapshot_contract'):
                validate_snapshot({**fixture,**change},'a'*64,'b'*64)
        for value in (None,[],{'schema_version':1}):
            with self.assertRaises(ValueError):validate_snapshot(value,'a'*64,'b'*64)

    def test_snapshot_rejects_unbound_owners_paths_counts_and_direct_libraries(self):
        mutations=[lambda r:r['libraries'][0].update(owners=['unknown']),
                   lambda r:r['libraries'][0].update(path='/home/private'),
                   lambda r:r['libraries'][0].update(resolved='/usr/lib/../private'),
                   lambda r:r['libraries'][0].update(bytes=True),
                   lambda r:r['libraries'][0].update(sha256='C'*64),
                   lambda r:r['libraries'].append(copy.deepcopy(r['libraries'][0])),
                   lambda r:r['direct_bindings'][0].update(owners=['unknown']),
                   lambda r:r['direct_needed'].append('libmissing.so'),
                   lambda r:r['packages'][0].update(private_field='refuse'),
                   lambda r:r['summary'].update(libraries=True),
                   lambda r:r['summary'].update(package_license_files=1),
                   lambda r:r['limitations'].append('bad\nline')]
        for mutate in mutations:
            fixture=snapshot_fixture();mutate(fixture)
            with self.subTest(fixture=fixture),self.assertRaises(ValueError):validate_snapshot(fixture,'a'*64,'b'*64)

    def test_snapshot_license_references_are_bounded_and_never_read_as_free_paths(self):
        fixture=snapshot_fixture();entry={'path':'/usr/share/licenses/fixture/COPYING','resolved':'/usr/share/doc/fixture/COPYING','bytes':100,'sha256':'c'*64,'binding':'same_package_listed_document'}
        fixture['packages'][0]['license_files']=[entry];fixture['summary'].update(package_license_files=1,packages_without_listed_license_file=[])
        self.assertEqual(validate_snapshot(fixture,'a'*64,'b'*64)['package_license_files'],1)
        for change in ({'resolved':'/home/private'},{'bytes':4*1024*1024+1},{'binding':'external'},{'sha256':'bad'},{'password':'refuse'}):
            changed=copy.deepcopy(fixture);changed['packages'][0]['license_files'][0].update(change)
            with self.assertRaises(ValueError):validate_snapshot(changed,'a'*64,'b'*64)
    def test_loader_trace_keeps_virtual_missing_and_unknown_separate(self):
        result=parse_ldd('linux-vdso.so.1 (0xabc)\nliba.so => /usr/lib/liba.so (0x123)\n/lib64/ld-linux-x86-64.so.2 (0xff)\nlibb.so => not found\nunexpected trace\n')
        self.assertEqual(len(result['libraries']),2);self.assertEqual(result['virtual'],['linux-vdso.so.1']);self.assertEqual(result['missing'],['libb.so']);self.assertEqual(result['unparsed'],['unexpected trace'])
        with self.assertRaises(ValueError):parse_ldd('\n'.join(f'lib{i}.so => /usr/lib/a (0x123)' for i in range(513)))
    def test_package_binding_preserves_declaration_without_inventing_a_choice(self):
        body='Name : fixture\nVersion : 1.2-3\nLicenses : MIT AND LGPL-2.1-or-later\n           WITH exception\nURL : https://example.invalid\n'
        self.assertEqual(package_info(body,'fixture')['license_declaration'],'MIT AND LGPL-2.1-or-later WITH exception')
        for changed in [body.replace('fixture','other'),body.replace('Licenses :','Other :'),body.replace('Version : 1.2-3','Version :')]:
            with self.assertRaises(ValueError):package_info(changed,'fixture')
    def test_absolute_loader_alias_has_basename_and_retains_requested_path(self):
        result=parse_ldd('/lib64/ld-linux-x86-64.so.2 => /usr/lib64/ld-linux-x86-64.so.2 (0xabc)\n')
        self.assertEqual(result['libraries'][0]['soname'],'ld-linux-x86-64.so.2')
        self.assertEqual(result['libraries'][0]['requested_path'],'/lib64/ld-linux-x86-64.so.2')
    def test_direct_binding_rejects_missing_ambiguous_or_different_alias(self):
        with tempfile.TemporaryDirectory() as name:
            root=Path(name);target=root/'loader';target.write_bytes(b'ELF fixture');alias=root/'alias';alias.symlink_to(target)
            row={'soname':'loader','requested_path':str(alias),'resolved':str(target),'owners':['fixture']}
            self.assertEqual(direct_bindings(['loader'],[row])[1],[])
            self.assertEqual(direct_bindings(['absent'],[row])[1],['absent'])
            self.assertEqual(direct_bindings(['loader'],[row,row])[1],['loader'])
            other=root/'other';other.write_bytes(b'other');alias.unlink();alias.symlink_to(other)
            self.assertEqual(direct_bindings(['loader'],[row])[1],['loader'])
    def test_document_link_requires_same_package_listing_and_doc_root(self):
        with tempfile.TemporaryDirectory() as name:
            root=Path(name);licenses=root/'licenses';licenses.mkdir();docs=root/'doc';docs.mkdir()
            target=docs/'COPYING';target.write_bytes(b'original');link=licenses/'COPYING';link.symlink_to(target)
            with self.assertRaises(ValueError):license_evidence([str(link)],licenses,doc_root=docs)
            rows=license_evidence([str(link),str(target)],licenses,doc_root=docs)
            self.assertEqual(rows[0]['binding'],'same_package_listed_document');self.assertEqual(rows[0]['sha256'],sha(target))
            with self.assertRaises(ValueError):license_evidence([str(link),str(target)],licenses,doc_root=root/'unrelated')
    def test_license_hash_stays_in_root_and_does_not_follow_external_link(self):
        with tempfile.TemporaryDirectory() as name:
            root=Path(name);licenses=root/'licenses';licenses.mkdir();file=licenses/'COPYING';file.write_bytes(b'fixture license')
            rows=license_evidence([str(licenses),str(file)],licenses);self.assertEqual(rows[0]['sha256'],sha(file))
            other=root/'outside';other.write_bytes(b'preserve');link=licenses/'bad';link.symlink_to(other)
            with self.assertRaises(ValueError):license_evidence([str(link)],licenses)
            gaps=[];self.assertEqual(license_evidence([str(link)],licenses,gaps),[]);self.assertEqual(gaps[0]['reason'],'outside_license_root_not_read')
            self.assertEqual(other.read_bytes(),b'preserve')
            with self.assertRaises(ValueError):sha(file,1)

if __name__=='__main__':unittest.main()
