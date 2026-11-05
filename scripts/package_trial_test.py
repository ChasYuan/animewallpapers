"""本机交付前置失败不创建半份新包，不覆盖既有包或读取链接材料。"""
from pathlib import Path
from contextlib import redirect_stdout
import hashlib
import io
import copy
import json
import os
import subprocess
import tempfile
import tarfile
import unittest
from unittest.mock import patch
import package_trial as package


class PackageTrialTests(unittest.TestCase):
    def setUp(self):
        self.temporary=tempfile.TemporaryDirectory(prefix='animewallpaper-package-')
        self.addCleanup(self.temporary.cleanup)
        self.root=Path(self.temporary.name).resolve()
        self.output=self.root/'.tools/trials/animewallpapers-test'
        self.output.parent.mkdir(parents=True)
        self.binary=self.root/'binary';self.binary.write_bytes(b'fixture')
        self.info={'version':'0.1.0','name':'animewallpapers','identifier':'io.github.ChasYuan.animewallpaper'}

    def run_package(self,system_runtime=None,include_system_licenses=False,local_release=False):
        return package.package(self.binary,self.output,'2026-10-18',system_runtime,include_system_licenses,local_release)

    def test_local_release_rejects_prerelease_before_reading_or_creating_materials(self):
        for version in ['0.1.0','1.0.0-rc.2']:
            with patch.object(package,'ROOT',self.root),patch.object(package,'release_information',return_value={**self.info,'version':version}),patch.object(package,'document_materials') as materials:
                with self.assertRaisesRegex(ValueError,'正式版本号'):self.run_package(local_release=True)
                materials.assert_not_called()
            self.assertFalse(self.output.exists())

    def test_local_release_archive_explicitly_keeps_personal_scope_and_known_limits(self):
        info={**self.info,'version':'1.0.0'}
        identity={'version':'1.0.0','sha256':package.sha(self.binary),'bytes':self.binary.stat().st_size}
        def command(args,**kwargs):
            return subprocess.CompletedProcess(args,0,'fixture revision\n' if args[:3]==['git','rev-parse','HEAD'] else 'libraries ok' if args[0]=='ldd' else '','')
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',()),patch.object(package,'release_information',return_value=info),patch.object(package,'require_release'),patch.object(package,'running_build_information',return_value=identity),patch.object(package,'source_materials',return_value={}),patch.object(package.subprocess,'run',side_effect=command),redirect_stdout(io.StringIO()):
            result=self.run_package(local_release=True)
        manifest=json.loads((self.output/'manifest.json').read_text())
        self.assertEqual(manifest['scope'],'local-cachyos-kde-x86_64-personal-release')
        self.assertTrue(manifest['not_public_release'])
        readme=(self.output/'README.txt').read_text()
        self.assertIn('本机个人自用正式版',readme)
        self.assertNotIn('完整首版尚未验收',readme)
        self.assertIn('仍未实测',readme)
        with tarfile.open(result['archive']) as archive:
            self.assertEqual(archive.extractfile(self.output.name+'/README.txt').read(),readme.encode())

    def system_license_fixture(self,body):
        packed=b'fixed license archive fixture'
        report={'schema_version':2,'manifest':{'schema_version':2,'binary_sha256':package.sha(self.binary),
                           'runtime_snapshot_sha256':hashlib.sha256(body).hexdigest(),
                           'collector_sha256':package.sha(Path(package.__file__).with_name('collect_system_runtime.py')),
                           'summary':{'packages':1,'package_license_files':1,'unique_license_texts':1,
                                      'packages_without_listed_license_file':['gap']}},
                'archive':{'file':'system-license-texts.tar.gz','bytes':len(packed),'sha256':hashlib.sha256(packed).hexdigest()}}
        return packed,report

    def test_system_license_flag_requires_runtime_before_program_probe(self):
        with patch.object(package,'ROOT',self.root),patch.object(package,'release_information') as release:
            with self.assertRaisesRegex(ValueError,'必须同时提供'):
                self.run_package(include_system_licenses=True)
            release.assert_not_called()
        self.assertFalse(self.output.exists())

    def test_system_license_materials_refuse_mismatched_binary_snapshot_collector_or_archive(self):
        body=b'fixed runtime bytes';packed,report=self.system_license_fixture(body)
        mutations=[lambda r:r.update(schema_version=1),lambda r:r['manifest'].update(schema_version=True),
                   lambda r:r['manifest'].update(binary_sha256='0'*64),
                   lambda r:r['manifest'].update(runtime_snapshot_sha256='0'*64),
                   lambda r:r['manifest'].update(collector_sha256='0'*64),
                   lambda r:r['archive'].update(sha256='0'*64),
                   lambda r:r['archive'].update(bytes=0),
                   lambda r:r['archive'].update(file='../outside')]
        for mutate in mutations:
            changed=copy.deepcopy(report);mutate(changed)
            with patch.object(package,'prepare_system_licenses',return_value=(packed,changed)),self.assertRaisesRegex(ValueError,'原件与程序／快照不一致'):
                package.system_license_materials(self.root,self.binary,self.root/'snapshot',body,package.sha(self.binary))
        with patch.object(package,'prepare_system_licenses',return_value=(packed,report)):
            files,binding=package.system_license_materials(self.root,self.binary,self.root/'snapshot',body,package.sha(self.binary))
        self.assertEqual(files['system-license-texts.tar.gz'],packed)
        self.assertFalse(binding['complete_license_review'])
        self.assertEqual(binding['packages_without_listed_license_file'],['gap'])

    def test_mismatched_system_licenses_reject_before_package_or_loader_output(self):
        source,body=self.runtime_fixture();packed,report=self.system_license_fixture(body)
        report['manifest']['binary_sha256']='0'*64
        identity={'version':'0.1.0','sha256':package.sha(self.binary),'bytes':self.binary.stat().st_size}
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',()), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value=identity), \
                patch.object(package,'prepare_system_licenses',return_value=(packed,report)), \
                patch.object(package.subprocess,'run') as native:
            with self.assertRaisesRegex(ValueError,'原件与程序／快照不一致'):
                self.run_package(source,True)
            native.assert_not_called()
        self.assertFalse(self.output.exists());self.assertFalse(self.output.with_suffix('.tar.gz').exists())
        self.assertEqual(source.read_bytes(),body)

    def runtime_fixture(self):
        report=json.loads((Path(package.__file__).resolve().parents[1]/'docs/validation/system-runtime-2026-10-17.json').read_text())
        # 历史报告后来追加了人工审视；夹具仅复用采集器原始输出结构。
        report.pop('final_audit')
        report.update(binary_sha256=package.sha(self.binary),collector_sha256=package.sha(Path(package.__file__).with_name('collect_system_runtime.py')))
        path=self.root/'.tools/runtime/system-runtime-fixture.json';path.parent.mkdir(parents=True)
        body=(json.dumps(report,ensure_ascii=False,indent=2)+'\n').encode();path.write_bytes(body)
        return path,body

    def test_runtime_material_preserves_exact_body_and_rejects_free_or_linked_paths(self):
        source,body=self.runtime_fixture()
        captured,binding=package.runtime_material(self.root,source,package.sha(self.binary))
        self.assertEqual(captured,body);self.assertEqual(binding['sha256'],hashlib.sha256(body).hexdigest())
        with self.assertRaises(ValueError):package.runtime_material(self.root,source,'a'*64)
        outside=self.root/'private/system-runtime-private.json';outside.parent.mkdir();outside.write_bytes(b'keep')
        with self.assertRaisesRegex(ValueError,'dedicated_runtime_evidence_required'):package.runtime_material(self.root,outside,package.sha(self.binary))
        linked=source.parent/'system-runtime-linked.json';linked.symlink_to(outside)
        with self.assertRaises(OSError):package.runtime_material(self.root,linked,package.sha(self.binary))
        parent=source.parent/'linked';parent.symlink_to(outside.parent,target_is_directory=True)
        with self.assertRaises(OSError):package.runtime_material(self.root,parent/outside.name,package.sha(self.binary))
        self.assertEqual(outside.read_bytes(),b'keep');self.assertEqual(source.read_bytes(),body)

    def test_invalid_runtime_snapshot_rejects_before_package_creation(self):
        source,_=self.runtime_fixture();source.write_text('{"private":"not runtime evidence"}')
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',()), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value={'sha256':package.sha(self.binary)}):
            with self.assertRaisesRegex(ValueError,'runtime_snapshot_contract'):self.run_package(source)
        self.assertFalse(self.output.exists());self.assertFalse(self.output.with_suffix('.tar.gz').exists())

    def test_version_mismatch_rejects_before_output_or_binary_copy(self):
        with patch.object(package,'ROOT',self.root),patch.object(package,'release_information',side_effect=ValueError('mismatch')), \
                patch.object(package,'require_release') as binary:
            with self.assertRaisesRegex(ValueError,'mismatch'):self.run_package()
            binary.assert_not_called()
        self.assertFalse(self.output.exists())
        self.assertFalse(self.output.with_suffix('.tar.gz').exists())

    def test_missing_or_linked_guide_rejects_before_new_directory(self):
        for linked in (False,True):
            source=self.root/'guide.md'
            if linked:source.symlink_to(self.binary)
            with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                    patch.object(package,'release_information',return_value=self.info):
                with self.assertRaisesRegex(ValueError,'材料缺失'):self.run_package()
            self.assertFalse(self.output.exists())

    def test_existing_directory_or_archive_is_never_overwritten(self):
        archive=self.output.parent/(self.output.name+'.tar.gz');archive.write_bytes(b'keep archive')
        with patch.object(package,'ROOT',self.root),patch.object(package,'release_information') as version:
            with self.assertRaisesRegex(ValueError,'不覆盖'):self.run_package()
            version.assert_not_called()
        self.assertEqual(archive.read_bytes(),b'keep archive')
        archive.unlink();self.output.mkdir();(self.output/'keep').write_bytes(b'keep data')
        with patch.object(package,'ROOT',self.root),patch.object(package,'release_information') as version:
            with self.assertRaisesRegex(ValueError,'不覆盖'):self.run_package()
            version.assert_not_called()
        self.assertEqual((self.output/'keep').read_bytes(),b'keep data')

    def test_parent_directory_link_rejects_before_native_probe_and_output(self):
        outside = self.root/'outside'; outside.mkdir(); (outside/'guide.md').write_bytes(b'private fixture')
        (self.root/'docs').symlink_to(outside, target_is_directory=True)
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('docs/guide.md',)), \
                patch.object(package,'release_information',return_value=self.info), \
                patch.object(package,'require_release',side_effect=AssertionError('unsafe_input_reached_native_probe')) as probe:
            with self.assertRaisesRegex(ValueError,'材料缺失'): self.run_package()
            probe.assert_not_called()
        self.assertFalse(self.output.exists())
        self.assertFalse(self.output.with_suffix('.tar.gz').exists())

    def test_output_parent_links_and_dangling_output_or_archive_are_rejected_before_probe(self):
        outside=self.root/'outside-output';outside.mkdir();sentinel=outside/'keep';sentinel.write_bytes(b'keep')
        self.output.parent.rmdir();self.output.parent.symlink_to(outside,target_is_directory=True)
        with patch.object(package,'ROOT',self.root),patch.object(package,'release_information') as version:
            with self.assertRaisesRegex(ValueError,'仅创建本项目'):self.run_package()
            version.assert_not_called()
        self.assertEqual(list(outside.iterdir()),[sentinel]);self.assertEqual(sentinel.read_bytes(),b'keep')
        self.output.parent.unlink();self.output.parent.mkdir()
        for linked in [self.output,self.output.parent/(self.output.name+'.tar.gz')]:
            linked.symlink_to(self.root/'missing')
            with patch.object(package,'ROOT',self.root),patch.object(package,'release_information') as version:
                with self.assertRaisesRegex(ValueError,'不覆盖'):self.run_package()
                version.assert_not_called()
            self.assertTrue(linked.is_symlink());linked.unlink()

    def test_material_bytes_are_captured_once_without_newline_conversion(self):
        path = self.root/'guide.md'; original = b'exact\r\nlocal guide\r\n'
        path.write_bytes(original)
        material = package.document_materials(self.root, ('guide.md',))
        path.write_bytes(b'changed after capture')
        self.assertEqual(material, {'guide.md':original})

    def test_parent_swap_after_open_uses_pinned_original_directory(self):
        docs = self.root/'docs'; docs.mkdir(); (docs/'guide.md').write_bytes(b'original guide')
        outside = self.root/'outside'; outside.mkdir(); (outside/'guide.md').write_bytes(b'private outside fixture')
        original_open = package.os.open
        def swapped(path, flags, *args, **kwargs):
            descriptor = original_open(path, flags, *args, **kwargs)
            if path == 'docs' and 'dir_fd' in kwargs:
                docs.rename(self.root/'original-docs')
                docs.symlink_to(outside, target_is_directory=True)
            return descriptor
        with patch.object(package.os, 'open', side_effect=swapped):
            material = package.document_materials(self.root, ('docs/guide.md',))
        self.assertEqual(material, {'docs/guide.md':b'original guide'})

    def test_material_paths_empty_files_and_individual_total_budgets_are_rejected(self):
        (self.root/'guide.md').write_bytes(b'abcd'); (self.root/'second.md').write_bytes(b'efgh')
        for paths in (('../outside',), ('/tmp/outside',), ('./guide.md',), ('docs\\guide.md',), ('guide.md','guide.md')):
            with self.assertRaises(ValueError): package.document_materials(self.root, paths)
        with patch.object(package,'MAX_DOCUMENT_BYTES',3):
            with self.assertRaises(ValueError): package.document_materials(self.root, ('guide.md',))
        with patch.object(package,'MAX_DOCUMENT_TOTAL_BYTES',7):
            with self.assertRaises(ValueError): package.document_materials(self.root, ('guide.md','second.md'))
        (self.root/'guide.md').write_bytes(b' \r\n')
        with self.assertRaises(ValueError): package.document_materials(self.root, ('guide.md',))

    def test_license_index_must_match_the_captured_bundle_inventory_and_supplements(self):
        import hashlib
        bodies = {'docs/THIRD_PARTY_LICENSE_TEXTS.txt':b'Original license\r\n',
                  'docs/dependency-licenses.json':b'{"inventory":"fixture"}',
                  'docs/dependency-license-supplements.json':b'{"supplement":"fixture"}'}
        names = ['bundle_sha256','source_inventory_sha256','source_supplements_sha256']
        index = {name:hashlib.sha256(body).hexdigest() for name, body in zip(names,bodies.values())}
        bodies['docs/dependency-license-texts.json'] = json.dumps(index).encode()
        for name, body in bodies.items():
            path = self.root/name; path.parent.mkdir(parents=True,exist_ok=True); path.write_bytes(body)
        self.assertEqual(package.document_materials(self.root, tuple(bodies)), bodies)
        for name, body in list(bodies.items())[:3]:
            (self.root/name).write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'许可材料索引'): package.document_materials(self.root, tuple(bodies))
            (self.root/name).write_bytes(body)

    def test_bad_version_response_or_failed_checker_never_falls_back(self):
        for value in ({'version':'0.1.0'}, {'version':1,'name':'app','identifier':'app'}, None):
            with patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,json.dumps(value),'')):
                with self.assertRaisesRegex(ValueError,'版本来源'):package.release_information()
        with patch.object(package.subprocess,'run',side_effect=subprocess.CalledProcessError(1,['node'])):
            with self.assertRaises(subprocess.CalledProcessError):package.release_information()

    def test_current_package_requires_new_command_but_previous_upgrade_can_keep_old_release(self):
        header=bytearray(64);header[:5]=b'\x7fELF\x02';header[18:20]=(62).to_bytes(2,'little')
        body=bytes(header)+b'get_download_preference save_download_preference save_post_original'
        self.binary.write_bytes(body)
        package.require_release(self.binary,require_current=False)
        with self.assertRaisesRegex(ValueError,'缺少本次功能'):package.require_release(self.binary)
        self.binary.write_bytes(body+b' probe_account_post')
        with self.assertRaisesRegex(ValueError,'缺少本次功能'):package.require_release(self.binary)
        current=body+b' probe_account_post get_running_build ANIMEWALLPAPER_BUILD_INFO_V1'
        self.binary.write_bytes(current)
        with self.assertRaisesRegex(ValueError,'缺少本次功能'):package.require_release(self.binary)
        self.binary.write_bytes(current+' 查询保存代次无效'.encode());package.require_release(self.binary)
        self.binary.write_bytes(body+b' probe_account_post M0_SMOKE_START')
        for current in (False,True):
            with self.assertRaisesRegex(ValueError,'诊断产物'):package.require_release(self.binary,require_current=current)
        self.binary.write_bytes(body+b' probe_account_post ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1')
        for current in (False,True):
            with self.assertRaisesRegex(ValueError,'诊断产物'):package.require_release(self.binary,require_current=current)

    def test_native_version_digest_and_length_must_match_actual_binary(self):
        good={'protocol':'ANIMEWALLPAPER_BUILD_INFO_V1','version':'0.1.0','sha256':package.sha(self.binary),'bytes':self.binary.stat().st_size}
        with patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,json.dumps(good),'')):
            self.assertEqual(package.running_build_information(self.binary,'0.1.0'),good)
        for changed in ({'version':'0.0.1'},{'sha256':'0'*64},{'bytes':True},{'bytes':0},{'bytes':good['bytes']+1},{'path':'private'},{'protocol':'old'}):
            with patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,json.dumps({**good,**changed}),'')):
                with self.assertRaisesRegex(ValueError,'不一致'):package.running_build_information(self.binary,'0.1.0')

    def test_failed_or_invalid_native_probe_never_falls_back_to_source_version(self):
        for body in ('not json','{}','[]','null',' '*4097+'{}'):
            with patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,body,'')):
                with self.assertRaises(ValueError):package.running_build_information(self.binary,'0.1.0')
        for error in (subprocess.TimeoutExpired([],10),subprocess.CalledProcessError(1,[])):
            with patch.object(package.subprocess,'run',side_effect=error):
                with self.assertRaises(type(error)):package.running_build_information(self.binary,'0.1.0')

    def test_copied_native_probe_failure_removes_only_own_new_program_directory(self):
        (self.root/'guide.md').write_text('guide')
        original=self.binary.read_bytes()
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                patch.object(package,'release_information',return_value=self.info), \
                patch.object(package,'require_release'), \
                patch.object(package,'source_materials',return_value={}), \
                patch.object(package,'running_build_information',side_effect=[{'version':'0.1.0'},ValueError('copy identity')]), \
                patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'libraries ok','')):
            with self.assertRaisesRegex(ValueError,'copy identity'):self.run_package()
        self.assertFalse(self.output.exists())
        self.assertFalse(self.output.parent.joinpath(self.output.name+'.tar.gz').exists())
        self.assertEqual(self.binary.read_bytes(),original)

    def test_native_probe_uses_private_xdg_and_rejects_unexpected_business_start(self):
        def unexpected_start(*args,**kwargs):
            data=Path(kwargs['env']['XDG_DATA_HOME'])
            self.assertNotEqual(str(data),str(self.root))
            data.mkdir();(data/'unexpected').write_text('only a private fixture')
            return subprocess.CompletedProcess([],0,'{}','')
        with patch.object(package.subprocess,'run',side_effect=unexpected_start):
            with self.assertRaisesRegex(ValueError,'意外启动业务数据'):package.running_build_information(self.binary,'0.1.0')

    def source_fixture(self):
        documents={'docs/dependency-licenses.json':json.dumps({'cargo':[{'declared_license':'MPL-2.0'}]}).encode(),
                   'docs/licenses/upstream/mozilla-MPL-2.0.txt':b'original MPL',
                   'docs/licenses/upstream/selectors-0.38.0-lib.rs.txt':b'original notice'}
        source={'schema_version':2,'inventory_sha256':hashlib.sha256(documents['docs/dependency-licenses.json']).hexdigest(),
                'files':{name:{'sha256':hashlib.sha256(documents[path]).hexdigest()} for name,path in [('SELECTORS_MPL-2.0.txt','docs/licenses/upstream/mozilla-MPL-2.0.txt'),('SELECTORS_SOURCE_NOTICE.txt','docs/licenses/upstream/selectors-0.38.0-lib.rs.txt')]}}
        return documents,{'sources':source}

    def test_source_supplement_uses_exact_captured_inventory_and_original_notices(self):
        documents,report=self.source_fixture();body=b'exact archive\r\n'
        with patch.object(package,'prepare_sources',return_value=(body,report)):
            materials=package.source_materials(self.root,documents)
        self.assertEqual(materials['third-party-sources.tar.gz'],body)
        self.assertEqual(json.loads(materials['third-party-sources.json']),report)
        for path in documents:
            changed={**documents,path:b'changed after capture'}
            with patch.object(package,'prepare_sources',return_value=(body,report)):
                with self.assertRaises(ValueError):package.source_materials(self.root,changed)
        with patch.object(package,'prepare_sources') as prepare:
            with self.assertRaisesRegex(ValueError,'缺少对应许可材料'):package.source_materials(self.root,{})
            prepare.assert_not_called()

    def test_source_preparation_failure_preserves_existing_files_without_partial_package(self):
        (self.root/'guide.md').write_text('guide');original=self.binary.read_bytes()
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value={'version':'0.1.0'}), \
                patch.object(package.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'libraries ok','')), \
                patch.object(package,'source_materials',side_effect=ValueError('source checksum mismatch')):
            with self.assertRaisesRegex(ValueError,'source checksum mismatch'):self.run_package()
        self.assertFalse(self.output.exists());self.assertFalse(self.output.with_suffix('.tar.gz').exists())
        self.assertEqual(self.binary.read_bytes(),original)

    def test_package_and_outer_archive_bind_both_source_supplement_files(self):
        (self.root/'guide.md').write_bytes(b'guide\r\n')
        supplement={'third-party-sources.tar.gz':b'original supplement archive','third-party-sources.json':b'{"scope":"fixture"}\n'}
        identity={'version':'0.1.0','sha256':package.sha(self.binary),'bytes':self.binary.stat().st_size}
        def command(args,**kwargs):
            output='fixture revision\n' if args[:3]==['git','rev-parse','HEAD'] else 'libraries ok' if args[0]=='ldd' else ''
            return subprocess.CompletedProcess(args,0,output,'')
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value=identity), \
                patch.object(package,'source_materials',return_value=supplement),patch.object(package.subprocess,'run',side_effect=command),redirect_stdout(io.StringIO()):
            result=self.run_package()
        manifest=json.loads((self.output/'manifest.json').read_text())
        with tarfile.open(result['archive']) as archive:
            for filename,body in supplement.items():
                self.assertEqual((self.output/filename).read_bytes(),body)
                self.assertEqual(manifest['files'][filename],hashlib.sha256(body).hexdigest())
                self.assertEqual(archive.extractfile(self.output.name+'/'+filename).read(),body)
        self.assertNotIn('runtime',manifest['files'])

    def test_optional_system_runtime_is_byte_bound_in_manifest_and_archive(self):
        source,body=self.runtime_fixture();original=self.binary.read_bytes()
        (self.root/'guide.md').write_bytes(b'guide')
        identity={'version':'0.1.0','sha256':package.sha(self.binary),'bytes':len(original)}
        def command(args,**kwargs):
            output='fixture revision\n' if args[:3]==['git','rev-parse','HEAD'] else 'libraries ok' if args[0]=='ldd' else ''
            return subprocess.CompletedProcess(args,0,output,'')
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value=identity),patch.object(package,'source_materials',return_value={}), \
                patch.object(package.subprocess,'run',side_effect=command),redirect_stdout(io.StringIO()):
            result=self.run_package(source)
        manifest=json.loads((self.output/'manifest.json').read_text());binding=manifest['system_runtime']
        self.assertEqual(binding['binary_sha256'],identity['sha256'])
        self.assertEqual(binding['sha256'],hashlib.sha256(body).hexdigest())
        self.assertEqual(manifest['files']['system-runtime.json'],binding['sha256'])
        self.assertEqual((self.output/'system-runtime.json').read_bytes(),body)
        with tarfile.open(result['archive']) as archive:
            self.assertEqual(archive.extractfile(self.output.name+'/system-runtime.json').read(),body)
        self.assertIn('system-runtime.json',(self.output/'README.txt').read_text())
        self.assertEqual(source.read_bytes(),body);self.assertEqual(self.binary.read_bytes(),original)

    def test_optional_system_license_originals_are_bound_and_archived_without_business_data(self):
        source,body=self.runtime_fixture();packed,report=self.system_license_fixture(body)
        (self.root/'guide.md').write_bytes(b'guide')
        identity={'version':'0.1.0','sha256':package.sha(self.binary),'bytes':self.binary.stat().st_size}
        def command(args,**kwargs):
            output='fixture revision\n' if args[:3]==['git','rev-parse','HEAD'] else 'libraries ok' if args[0]=='ldd' else ''
            return subprocess.CompletedProcess(args,0,output,'')
        with patch.object(package,'ROOT',self.root),patch.object(package,'DOCUMENTS',('guide.md',)), \
                patch.object(package,'release_information',return_value=self.info),patch.object(package,'require_release'), \
                patch.object(package,'running_build_information',return_value=identity),patch.object(package,'source_materials',return_value={}), \
                patch.object(package,'prepare_system_licenses',return_value=(packed,report)), \
                patch.object(package.subprocess,'run',side_effect=command),redirect_stdout(io.StringIO()):
            result=self.run_package(source,True)
        manifest=json.loads((self.output/'manifest.json').read_text());binding=manifest['system_license_texts']
        self.assertEqual(binding['binary_sha256'],identity['sha256'])
        self.assertEqual(binding['runtime_snapshot_sha256'],hashlib.sha256(body).hexdigest())
        self.assertFalse(binding['complete_license_review'])
        with tarfile.open(result['archive']) as bundled:
            self.assertEqual(bundled.extractfile(self.output.name+'/system-license-texts.tar.gz').read(),packed)
            encoded=bundled.extractfile(self.output.name+'/system-license-texts.json').read()
            self.assertEqual(json.loads(encoded),report)
        self.assertEqual(manifest['files']['system-license-texts.tar.gz'],hashlib.sha256(packed).hexdigest())
        self.assertIn('许可原件',(self.output/'README.txt').read_text())
        self.assertFalse((self.output/'runtime').exists())


class DesktopEnvironmentLauncherTests(unittest.TestCase):
    def test_project_and_packaged_launchers_preserve_original_environment_without_changing_isolation(self):
        keys=('XDG_DATA_HOME','XDG_CONFIG_HOME','XDG_CACHE_HOME','GDK_BACKEND','WEBKIT_DISABLE_DMABUF_RENDERER')
        observed=(*keys,*(f'ANIMEWALLPAPER_DESKTOP_{key}' for key in keys),'ANIMEWALLPAPER_DESKTOP_ENV_V1')
        for packaged in (False,True):
            for original in ({'XDG_CONFIG_HOME':'/custom/config space','XDG_DATA_HOME':'/custom/data','XDG_CACHE_HOME':'','GDK_BACKEND':'wayland'},{}):
                with self.subTest(packaged=packaged,original=original),tempfile.TemporaryDirectory(prefix='animewallpaper-desktop-env-') as temporary:
                    root=Path(temporary)
                    binary=root/'animewallpapers' if packaged else root/'.tools/target/release/anime-wallpaper'
                    binary.parent.mkdir(parents=True,exist_ok=True)
                    binary.write_text('#!/usr/bin/env python3\nimport json,os\nprint(json.dumps({key:os.environ.get(key) for key in '+repr(observed)+'}))\n')
                    binary.chmod(0o700)
                    script=root/'run.sh' if packaged else root/'scripts/run-trial.sh'
                    script.parent.mkdir(parents=True,exist_ok=True)
                    script.write_text(package.LAUNCHER if packaged else (package.ROOT/'scripts/run-trial.sh').read_text())
                    if packaged:(root/'binary.sha256').write_text(package.sha(binary)+'  animewallpapers\n')
                    environment={key:value for key,value in os.environ.items() if key not in keys and not key.startswith('ANIMEWALLPAPER_DESKTOP_')}
                    environment.update(original)
                    environment['ANIMEWALLPAPER_DESKTOP_XDG_CONFIG_HOME']='/stale/backup'
                    result=subprocess.run(['bash',str(script)],env=environment,check=True,capture_output=True,text=True,timeout=10)
                    values=json.loads(result.stdout)
                    self.assertEqual(values['ANIMEWALLPAPER_DESKTOP_ENV_V1'],'1')
                    for key in keys:self.assertEqual(values['ANIMEWALLPAPER_DESKTOP_'+key],original.get(key))
                    data=root/('runtime' if packaged else '.tools/trial-data')
                    for key,folder in zip(keys[:3],('data','config','cache')):self.assertEqual(values[key],str(data/folder))
                    self.assertEqual(values['GDK_BACKEND'],'x11')
                    self.assertEqual(values['WEBKIT_DISABLE_DMABUF_RENDERER'],'1')


if __name__=='__main__':unittest.main()
