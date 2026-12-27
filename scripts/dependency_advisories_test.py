"""OSV截断/错误/未知分页不能变成无命中；离线验证，不连接漏洞库。"""
import unittest
import hashlib
import json
from pathlib import Path
import tempfile
from query_dependency_advisories import parse_batch, prepare


class AdvisoryTests(unittest.TestCase):
    def test_empty_results_are_distinct_from_missing_or_wrong_count(self):
        self.assertEqual(parse_batch({'results':[{}]},1),[{}])
        for value in ({},{'results':[]},{'results':[{},{}]},{'results':[{'error':'bad version'}]},{'results':'unavailable'}):
            with self.assertRaises(ValueError):parse_batch(value,1)

    def test_page_tokens_and_only_bounded_ids_are_accepted(self):
        row={'vulns':[{'id':'RUSTSEC-2020-0071','modified':'2026-01-01T00:00:00Z'}],'next_page_token':'next'}
        self.assertEqual(parse_batch({'results':[row]},1),[row])
        for invalid in ({'next_page_token':False},{'next_page_token':'x'*4097},{'vulns':'none'},{'vulns':[{'id':'../secret','modified':'x'}]},{'vulns':[{'id':'CVE-2020-1'}]}):
            with self.assertRaises(ValueError):parse_batch({'results':[invalid]},1)

    def test_local_dependency_cannot_be_queried_as_a_public_registry_package(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-advisory-') as temporary:
            project=Path(temporary);(project/'backend').mkdir();(project/'docs').mkdir()
            runtime=project/'.tools/runtime';runtime.mkdir(parents=True)
            (project/'backend/Cargo.lock').write_bytes(b'fixture-lock')
            npm=b'{"packages":{}}';(project/'package-lock.json').write_bytes(npm)
            metadata=json.dumps({'packages':[{'name':'glib','version':'0.18.5','source':None,
                'manifest_path':str(project/'backend/vendor/glib/Cargo.toml')}]}).encode()
            (runtime/'fixture.json').write_bytes(metadata)
            sha=lambda body:hashlib.sha256(body).hexdigest()
            inventory={'inputs':{'cargo_lock_sha256':sha(b'fixture-lock'),'package_lock_sha256':sha(npm),
                'cargo_metadata_filename':'fixture.json','cargo_metadata_sha256':sha(metadata)},
                'cargo':[{'name':'glib','version':'0.18.5'}],'npm':[]}
            (project/'docs/dependency-licenses.json').write_text(json.dumps(inventory))
            with self.assertRaisesRegex(ValueError, 'local_dependency_requires_review'):
                prepare(project)

    def test_multi_target_cargo_metadata_files_are_merged_and_verified(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-advisory-multi-') as temporary:
            project=Path(temporary);(project/'backend').mkdir();(project/'docs').mkdir()
            runtime=project/'.tools/runtime';runtime.mkdir(parents=True)
            (project/'backend/Cargo.lock').write_bytes(b'fixture-lock')
            npm=b'{"packages":{}}';(project/'package-lock.json').write_bytes(npm)
            src='registry+https://github.com/rust-lang/crates.io-index'
            linux_meta=json.dumps({'packages':[{'name':'libc','version':'0.2.190','source':src}]}).encode()
            win_meta=json.dumps({'packages':[{'name':'windows-sys','version':'0.61.2','source':src}]}).encode()
            (runtime/'linux.json').write_bytes(linux_meta)
            (runtime/'windows.json').write_bytes(win_meta)
            sha=lambda body:hashlib.sha256(body).hexdigest()
            inventory={'inputs':{'cargo_lock_sha256':sha(b'fixture-lock'),'package_lock_sha256':sha(npm),
                'cargo_metadata_files':[{'filename':'linux.json','sha256':sha(linux_meta)},
                                        {'filename':'windows.json','sha256':sha(win_meta)}]},
                'cargo':[{'name':'libc','version':'0.2.190'},{'name':'windows-sys','version':'0.61.2'}],'npm':[]}
            (project/'docs/dependency-licenses.json').write_text(json.dumps(inventory))
            rows,binding=prepare(project)
            self.assertEqual({row['package']['name'] for row in rows},{'libc','windows-sys'})
            self.assertEqual(binding['skipped_non_public_or_unbound'],0)


if __name__=='__main__':unittest.main()
