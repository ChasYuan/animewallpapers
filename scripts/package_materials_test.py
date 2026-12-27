"""保留当前交付使用的材料读取、预算、代次和摘要边界回归。"""
from pathlib import Path
import hashlib
import json
import sys
import tempfile
import unittest
from unittest.mock import patch
import package_materials as package

class MaterialsTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_material_bytes_are_captured_once_without_newline_conversion(self):
        path = self.root/'guide.md'; original = b'exact\r\nlocal guide\r\n'
        path.write_bytes(original)
        material = package.document_materials(self.root, ('guide.md',))
        path.write_bytes(b'changed after capture')
        self.assertEqual(material, {'guide.md':original})

    @unittest.skipIf(sys.platform == 'win32', 'dir_fd/O_NOFOLLOW 替换竞争测试仅在 POSIX 运行')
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

    def test_sources_bind_current_lock_and_refuse_retired_materials(self):
        (self.root / 'backend').mkdir()
        (self.root / 'backend/Cargo.lock').write_bytes(b'current lock')
        inventory = {'cargo': [], 'inputs': {'cargo_lock_sha256': hashlib.sha256(b'current lock').hexdigest()}}
        def documents():
            return {'docs/dependency-licenses.json': json.dumps(inventory).encode()}
        result = package.source_materials(self.root, documents())
        report = json.loads(result['third-party-sources.json'])
        self.assertEqual(report['cargo_lock_sha256'], inventory['inputs']['cargo_lock_sha256'])
        for cargo in [[{'declared_license': 'MPL-2.0'}], [{'local_patch': True}]]:
            inventory['cargo'] = cargo
            with self.assertRaisesRegex(ValueError, '匹配的源码材料'):
                package.source_materials(self.root, documents())
        inventory['cargo'] = []
        inventory['inputs']['cargo_lock_sha256'] = 'old lock'
        with self.assertRaisesRegex(ValueError, 'Cargo锁不一致'):
            package.source_materials(self.root, documents())

if __name__ == '__main__':
    unittest.main()
