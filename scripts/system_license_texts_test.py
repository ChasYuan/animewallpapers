"""运行库许可原件归档的绑定、拒绝与可复现边界；不调用宿主包数据库。"""
import copy
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import package_system_license_texts as archive
from system_runtime_test import snapshot_fixture


class SystemLicenseTextsTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-system-licenses-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.runtime = self.root / '.tools/runtime'
        self.runtime.mkdir(parents=True)
        self.binary = self.runtime / 'program'
        self.binary.write_bytes(b'ELF fixture, never executed')
        self.collector = self.root / 'scripts/collect_system_runtime.py'
        self.collector.parent.mkdir()
        self.collector.write_bytes(b'fixture collector')
        self.snapshot = self.runtime / 'snapshot.json'
        self.license = b'Original license\r\nCopyright Fixture\r\n'
        self.info = b'Name : fixture\nVersion : 1.0-1\nLicenses : MIT\nInstall Date : PRIVATE_MACHINE_TIME\nRequired By : PRIVATE_SOFTWARE_MARKER\n'
        self.listing = b'/usr/lib/libfixture.so.1\n/usr/share/licenses/fixture/LICENSE\n'
        self.value = snapshot_fixture()
        self.value.update(binary_sha256=archive.file_sha(self.binary), collector_sha256=archive.digest(self.collector.read_bytes()))
        package = self.value['packages'][0]
        package.update(metadata_sha256=archive.digest(self.info), file_list_sha256=archive.digest(self.listing),
                       license_files=[{'path': '/usr/share/licenses/fixture/LICENSE', 'resolved': '/usr/share/licenses/fixture/LICENSE',
                                       'bytes': len(self.license), 'sha256': archive.digest(self.license), 'binding': 'license_root'}])
        self.value['summary'].update(package_license_files=1, packages_without_listed_license_file=[])
        self.write_snapshot()
        self.read = self.enter_patch('read_license', return_value=self.license)
        self.libraries = self.enter_patch('verify_library')

    def enter_patch(self, name, **kwargs):
        context = patch.object(archive, name, **kwargs)
        result = context.start()
        self.addCleanup(context.stop)
        return result

    def write_snapshot(self):
        self.snapshot.write_text(json.dumps(self.value))

    def command(self, args):
        self.assertEqual(args[0], '/usr/bin/pacman')
        self.assertEqual(args[2:], ['--', 'fixture'])
        return self.info if args[1] == '-Qi' else self.listing

    def prepare(self):
        return archive.prepare(self.binary, self.snapshot, self.root, self.command)

    def package(self, name='system-license-texts-fixture'):
        return archive.package(self.binary, self.snapshot, self.runtime / name, self.root, self.command)

    def test_exact_originals_regular_members_and_deterministic_archive(self):
        packed, report = self.prepare()
        self.assertEqual(self.prepare()[0], packed)
        self.assertEqual(report['manifest']['summary']['unique_license_texts'], 1)
        self.assertEqual(self.read.call_count, 4)
        self.assertEqual(self.libraries.call_count, 4)
        with tarfile.open(fileobj=io.BytesIO(packed), mode='r:gz') as source:
            members = source.getmembers()
            self.assertTrue(all(item.isfile() and item.mode == 0o644 and item.mtime == 0 for item in members))
            path = 'system-runtime-license-texts/licenses/' + archive.digest(self.license) + '.txt'
            self.assertEqual(source.extractfile(path).read(), self.license)
            manifest = json.load(source.extractfile('system-runtime-license-texts/LICENSES.json'))
            self.assertEqual(manifest, report['manifest'])
            self.assertEqual(manifest['schema_version'],2)
            for member in members:
                data=source.extractfile(member).read()
                self.assertNotIn(b'PRIVATE_MACHINE_TIME',data)
                self.assertNotIn(b'PRIVATE_SOFTWARE_MARKER',data)
            metadata=json.loads(source.extractfile('system-runtime-license-texts/'+manifest['packages'][0]['metadata']['path']).read())
            self.assertEqual(set(metadata),{'name','version','license_declaration','source_metadata_sha256'})
            self.assertEqual(metadata['source_metadata_sha256'],archive.digest(self.info))
            self.assertFalse(any('libfixture.so' in item.name or item.name.endswith('/program') for item in members))

    def test_gaps_remain_explicit_and_do_not_get_generic_text(self):
        self.value['packages'][0]['license_files'] = []
        self.value['summary'].update(package_license_files=0, packages_without_listed_license_file=['fixture'])
        self.write_snapshot()
        _, report = self.prepare()
        self.assertEqual(report['manifest']['summary']['packages_without_listed_license_file'], ['fixture'])
        self.assertEqual(report['manifest']['summary']['unique_license_texts'], 0)
        self.read.assert_not_called()

    def test_publication_binds_archive_and_preserves_repeated_bundle_bytes(self):
        first = self.package('system-license-texts-first')
        second = self.package('system-license-texts-second')
        one = self.runtime/'system-license-texts-first/system-license-texts.tar.gz'
        two = self.runtime/'system-license-texts-second/system-license-texts.tar.gz'
        self.assertEqual(one.read_bytes(), two.read_bytes())
        self.assertEqual(archive.digest(one.read_bytes()), first['archive']['sha256'])
        self.assertEqual(first['archive'], second['archive'])
        saved = json.loads((one.parent/'report.json').read_text())
        self.assertEqual(saved, first)

    def test_loader_overrides_refuse_before_capture_or_output_creation(self):
        with patch.dict(archive.os.environ, {'LD_PRELOAD': 'untrusted.so'}), self.assertRaisesRegex(ValueError, 'loader_override'):
            self.package()
        self.read.assert_not_called()
        self.assertFalse((self.runtime/'system-license-texts-fixture').exists())
        with patch.dict(archive.os.environ, {'LD_LIBRARY_PATH': '/untrusted'}), self.assertRaisesRegex(ValueError, 'loader_override'):
            self.prepare()

    def test_changed_program_collector_or_untrusted_snapshot_never_publishes(self):
        original = copy.deepcopy(self.value)
        for change in ({'binary_sha256': '0'*64}, {'collector_sha256': '0'*64}, {'collection_passed': False}, {'missing': ['absent']}):
            self.value = {**original, **change}
            self.write_snapshot()
            with self.assertRaises(ValueError):
                self.package()
            self.assertFalse((self.runtime / 'system-license-texts-fixture').exists())
        self.read.assert_not_called()

    def test_package_version_declaration_metadata_and_file_listing_are_bound(self):
        for field, changed in [('info', self.info.replace(b'1.0-1', b'2.0-1')),
                               ('info', self.info.replace(b'MIT', b'GPL-3.0-only')),
                               ('listing', self.listing + b'/usr/lib/added\n')]:
            original = getattr(self, field)
            setattr(self, field, changed)
            with self.assertRaisesRegex(ValueError, 'system_license_package_changed'):
                self.package()
            setattr(self, field, original)
        self.assertFalse((self.runtime / 'system-license-texts-fixture').exists())

    def test_capture_changes_cannot_publish_partial_materials(self):
        calls = 0
        def changing(args):
            nonlocal calls
            calls += 1
            body = self.command(args)
            return body + b'changed' if calls == 3 else body
        with self.assertRaisesRegex(ValueError, 'changed_during_capture'):
            archive.package(self.binary, self.snapshot, self.runtime / 'system-license-texts-fixture', self.root, changing)
        self.read.side_effect = [self.license, b'changed license']
        with self.assertRaisesRegex(ValueError, 'text_changed_during_capture'):
            self.package()
        self.assertFalse((self.runtime / 'system-license-texts-fixture').exists())

    def test_source_replacement_and_changed_library_are_rejected(self):
        self.libraries.side_effect = ValueError('system_license_library_changed')
        with self.assertRaisesRegex(ValueError, 'library_changed'):
            self.package()
        self.libraries.side_effect = None
        original = archive.read_regular
        reads = 0
        def changed(path, *args):
            nonlocal reads
            body = original(path, *args)
            if path == self.snapshot:
                reads += 1
                if reads == 2:
                    return body + b'\n'
            return body
        with patch.object(archive, 'read_regular', side_effect=changed), self.assertRaisesRegex(ValueError, 'inputs_changed'):
            self.package()

    def test_links_scope_and_existing_outputs_are_refused_without_overwrite(self):
        for path in (self.binary, self.snapshot):
            preserved = path.with_suffix('.original')
            path.rename(preserved)
            path.symlink_to(preserved)
            with self.assertRaisesRegex(ValueError, 'input_scope'):
                self.package()
            path.unlink()
            preserved.rename(path)
        output = self.runtime / 'system-license-texts-fixture'
        output.mkdir()
        sentinel = output / 'user-file'
        sentinel.write_bytes(b'preserve')
        with self.assertRaisesRegex(ValueError, 'new_system_license_output_required'):
            self.package()
        self.assertEqual(sentinel.read_bytes(), b'preserve')
        with self.assertRaisesRegex(ValueError, 'new_system_license_output_required'):
            archive.package(self.binary, self.snapshot, self.root / 'system-license-texts-outside', self.root, self.command)

    def test_collector_links_and_option_like_package_names_do_not_reach_capture(self):
        original=self.collector.with_suffix('.original')
        self.collector.rename(original)
        self.collector.symlink_to(original)
        with self.assertRaisesRegex(ValueError,'collector_link'):
            self.package()
        self.collector.unlink();original.rename(self.collector)
        self.value['packages'][0]['name']='--root'
        self.value['libraries'][0]['owners']=['--root']
        self.value['direct_bindings'][0]['owners']=['--root']
        self.write_snapshot()
        with patch.object(self,'command') as command,self.assertRaisesRegex(ValueError,'package_name'):
            self.package()
        command.assert_not_called()
        self.assertFalse((self.runtime/'system-license-texts-fixture').exists())

    def test_archive_paths_types_and_budgets_are_bounded(self):
        for name in ('../outside', '/absolute', 'a//b', 'a\\b', 'a/./b', '', 'line\nbreak'):
            with self.assertRaises(ValueError):
                archive.archive_bytes({name: b'original'})
        with self.assertRaises(ValueError):
            archive.archive_bytes({'text': 'not bytes'})
        with self.assertRaises(ValueError):
            archive.archive_bytes({'text': None})
        with self.assertRaises(ValueError):
            archive.archive_bytes({str(i): b'x' for i in range(archive.MAX_MEMBERS + 1)})
        with patch.object(archive, 'MAX_TOTAL', 4*1024*1024 + 10), self.assertRaisesRegex(ValueError, 'capture_budget'):
            self.package()

    def test_repeated_reads_are_bounded_even_when_metadata_is_not_exported(self):
        with patch.object(archive,'MAX_TOTAL',100),self.assertRaisesRegex(ValueError,'read_budget'):
            self.prepare()
        self.assertFalse((self.runtime/'system-license-texts-fixture').exists())


class LicensePathTests(unittest.TestCase):
    def test_library_ownership_original_bytes_and_alias_are_rechecked(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();body=b'library fixture'
            original=root/'libfixture.so.1';original.write_bytes(body)
            alias=root/'libfixture.so';alias.symlink_to(original)
            row={'path':str(alias),'resolved':str(original),'owners':['fixture'],'bytes':len(body),
                 'sha256':archive.digest(body),'requested_path':str(alias)}
            listed={'fixture':{str(original)}}
            with patch.object(archive,'LIB_ROOTS',(root,)):
                archive.verify_library(row,listed)
                with self.assertRaisesRegex(ValueError,'library_changed'):
                    archive.verify_library(row,{'fixture':set()})
                original.write_bytes(b'changed content')
                with self.assertRaisesRegex(ValueError,'library_changed'):
                    archive.verify_library(row,listed)
                original.write_bytes(body)
                other=root/'other';other.write_bytes(body)
                row['requested_path']=str(other)
                with self.assertRaisesRegex(ValueError,'alias_changed'):
                    archive.verify_library(row,listed)

    def test_license_digest_and_special_file_refusal_do_not_wait_on_fifo(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();licenses=root/'licenses';docs=root/'doc'
            licenses.mkdir();docs.mkdir();original=licenses/'COPYING';body=b'original notice'
            original.write_bytes(body)
            entry={'path':str(original),'resolved':str(original),'bytes':len(body),
                   'sha256':archive.digest(body),'binding':'license_root'}
            listed={str(original)}
            self.assertEqual(archive.read_license(entry,listed,licenses,docs),body)
            original.write_bytes(b'changed notice!')
            with self.assertRaisesRegex(ValueError,'text_changed'):
                archive.read_license(entry,listed,licenses,docs)
            original.unlink();archive.os.mkfifo(original)
            with self.assertRaisesRegex(ValueError,'unsafe_or_oversized_file'):
                archive.read_license(entry,listed,licenses,docs)

    def test_same_package_document_link_is_preserved_but_unlisted_or_outside_is_rejected(self):
        # 使用真实文件与链接检查读取层；不读取宿主/usr/share。
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            licenses, docs = root/'licenses', root/'doc'
            licenses.mkdir()
            docs.mkdir()
            original = docs/'COPYING'
            body = b'Original notice\r\n'
            original.write_bytes(body)
            link = licenses/'COPYING'
            link.symlink_to(original)
            entry = {'path': str(link), 'resolved': str(original), 'bytes': len(body),
                     'sha256': archive.digest(body), 'binding': 'same_package_listed_document'}
            listed = {str(link), str(original)}
            self.assertEqual(archive.read_license(entry, listed, licenses, docs), body)
            with self.assertRaises(ValueError):
                archive.read_license(entry, {str(link)}, licenses, docs)
            outside = root/'outside'
            outside.write_bytes(body)
            link.unlink()
            link.symlink_to(outside)
            with self.assertRaises(ValueError):
                archive.read_license({**entry, 'resolved': str(outside)}, listed | {str(outside)}, licenses, docs)


if __name__ == '__main__':
    unittest.main()
