import io
import hashlib
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
from package_third_party_sources import archive_bytes, package, safe_name, registry_sources, MPL_CRATES


class RegistrySourceTests(unittest.TestCase):
    def setUp(self):
        self.temporary=tempfile.TemporaryDirectory(prefix='animewallpaper-registry-sources-')
        self.addCleanup(self.temporary.cleanup);self.root=Path(self.temporary.name).resolve()
        self.cache=self.root/'.tools/cargo/registry/cache/registry';self.cache.mkdir(parents=True)
        self.inventory=self.root/'docs/dependency-licenses.json';self.inventory.parent.mkdir()
        self.bodies={f'{name}-{version}.crate':f'original {name} {version}\r\n'.encode() for name,version in MPL_CRATES.items()}
        rows=[]
        for name,version in MPL_CRATES.items():
            body=self.bodies[f'{name}-{version}.crate'];(self.cache/f'{name}-{version}.crate').write_bytes(body)
            rows.append(f'[[package]]\nname = "{name}"\nversion = "{version}"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "{hashlib.sha256(body).hexdigest()}"\n')
        self.lock='\n'.join(rows).encode()
        self.catalog={'inputs':{'cargo_lock_sha256':hashlib.sha256(self.lock).hexdigest()},'cargo':[{'name':name,'version':version,'declared_license':'MPL-2.0'} for name,version in MPL_CRATES.items()]}
        self.write_inventory()

    def write_inventory(self):self.inventory.write_text(json.dumps(self.catalog))

    def test_all_five_original_archives_are_bound_to_lock_and_current_inventory(self):
        files,records,digest=registry_sources(self.root,self.lock)
        self.assertEqual(files,self.bodies);self.assertEqual(set(records),set(MPL_CRATES))
        self.assertEqual(digest,hashlib.sha256(self.inventory.read_bytes()).hexdigest())
        for filename,body in self.bodies.items():self.assertEqual((self.cache/filename).read_bytes(),body)

    def test_stale_or_changed_inventory_scope_is_rejected(self):
        self.catalog['inputs']['cargo_lock_sha256']='0'*64;self.write_inventory()
        with self.assertRaisesRegex(ValueError,'source_inventory_lock_mismatch'):registry_sources(self.root,self.lock)
        self.catalog['inputs']['cargo_lock_sha256']=hashlib.sha256(self.lock).hexdigest()
        original=list(self.catalog['cargo'])
        for rows in [original[:-1],original+[original[0]],original+[{'name':'new-mpl','version':'1.0','declared_license':'MPL-2.0'}]]:
            self.catalog['cargo']=rows;self.write_inventory()
            with self.assertRaisesRegex(ValueError,'source_registry_scope_changed'):registry_sources(self.root,self.lock)

    def test_wrong_version_registry_or_duplicate_lock_record_is_rejected(self):
        for changed in [self.lock.replace(b'0.37.0',b'9.99.0'),self.lock.replace(b'registry+https://github.com/rust-lang/crates.io-index',b'path+local'),self.lock+b'\n'+self.lock]:
            self.catalog['inputs']['cargo_lock_sha256']=hashlib.sha256(changed).hexdigest();self.write_inventory()
            with self.assertRaisesRegex(ValueError,'source_registry_lock_changed'):registry_sources(self.root,changed)

    def test_corrupt_missing_ambiguous_and_linked_cache_archives_are_rejected(self):
        filename=next(iter(self.bodies));path=self.cache/filename;original=path.read_bytes()
        path.write_bytes(b'changed source')
        with self.assertRaisesRegex(ValueError,'source_registry_archive_changed'):registry_sources(self.root,self.lock)
        path.unlink()
        with self.assertRaisesRegex(ValueError,'source_registry_cache_ambiguous'):registry_sources(self.root,self.lock)
        outside=self.root/'outside.crate';outside.write_bytes(original);path.symlink_to(outside)
        with self.assertRaisesRegex(ValueError,'source_registry_cache_ambiguous'):registry_sources(self.root,self.lock)
        path.unlink();path.write_bytes(original)
        duplicate=self.cache.parent/'second';duplicate.mkdir();(duplicate/filename).write_bytes(original)
        with self.assertRaisesRegex(ValueError,'source_registry_cache_ambiguous'):registry_sources(self.root,self.lock)
        self.assertEqual(path.read_bytes(),original)

    def test_inventory_parent_links_and_changes_during_capture_are_rejected(self):
        outside=self.root/'original-docs';self.inventory.parent.rename(outside);self.inventory.parent.symlink_to(outside,target_is_directory=True)
        with self.assertRaisesRegex(ValueError,'source_inventory_link'):registry_sources(self.root,self.lock)
        self.inventory.parent.unlink();outside.rename(self.inventory.parent)
        from package_third_party_sources import read_file
        calls=0
        def changed(path,*args):
            nonlocal calls
            body=read_file(path,*args)
            if path==self.inventory:
                calls+=1
                if calls==2:return body+b'\n'
            return body
        with patch('package_third_party_sources.read_file',side_effect=changed):
            with self.assertRaisesRegex(ValueError,'source_inventory_changed'):registry_sources(self.root,self.lock)


class SourceSupplementTests(unittest.TestCase):
    def test_deterministic_plain_files_and_exact_bytes(self):
        inputs={'glib/source.rs':b'fn main() {}\n','LICENSE.txt':b'original\r\n'}
        first=archive_bytes(inputs);self.assertEqual(first,archive_bytes(dict(reversed(list(inputs.items())))))
        with tarfile.open(fileobj=io.BytesIO(first),mode='r:gz') as packed:
            members=packed.getmembers();self.assertEqual(len(members),2)
            for member in members:
                self.assertTrue(member.isfile());self.assertEqual(member.mode,0o644);self.assertEqual(member.mtime,0)
                self.assertEqual(packed.extractfile(member).read(),inputs[member.name.removeprefix('third-party-sources/')])

    def test_unsafe_names_count_and_byte_budgets_rejected(self):
        for name in ['../escape','/absolute','a/../b','a//b','a\\b','a\0b','',None]:
            with self.assertRaises(ValueError):safe_name(name)
        for inputs in [{},{str(i):b'' for i in range(257)},{'large':b'x'*(4*1024*1024+1)},{'a':b'x'*(4*1024*1024),'b':b'x'*(4*1024*1024),'c':b'x'},{'bad':'text'}]:
            with self.assertRaises(ValueError):archive_bytes(inputs)

    def test_existing_or_external_output_rejected_before_source_reads(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-source-test-') as temporary:
            root=Path(temporary).resolve();runtime=root/'.tools/runtime';runtime.mkdir(parents=True)
            existing=runtime/'third-party-sources-existing';existing.mkdir();sentinel=existing/'manifest.json';sentinel.write_text('keep')
            for output in [existing,root/'outside',runtime/'unrelated']:
                with patch('package_third_party_sources.collect') as collect:
                    with self.assertRaises(ValueError):package(output,root)
                    collect.assert_not_called()
            self.assertEqual(sentinel.read_text(),'keep')

    def test_manifest_and_archive_are_created_only_in_new_directory(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-source-create-') as temporary:
            root=Path(temporary).resolve();(root/'.tools/runtime').mkdir(parents=True);output=root/'.tools/runtime/third-party-sources-new'
            inputs={'LICENSE.txt':b'original'};manifest={'schema_version':1,'files':{'LICENSE.txt':{'bytes':8}}}
            with patch('package_third_party_sources.collect',return_value=(inputs,manifest)):
                report=package(output,root)
            self.assertEqual(report,json.loads((output/'manifest.json').read_text()))
            with tarfile.open(output/'third-party-sources.tar.gz') as packed:self.assertEqual(json.loads(packed.extractfile('third-party-sources/SOURCES.json').read()),manifest)


if __name__=='__main__':unittest.main()
