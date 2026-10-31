"""原生导出审计不能把缺项、私密字段、覆盖或临时文件当作成功。"""
import json
import os
from pathlib import Path
import tempfile
import unittest
from measure_favorite_export_directory import APP, exports


class ExportDirectoryAuditTests(unittest.TestCase):
    def setUp(self):
        temp=tempfile.TemporaryDirectory(prefix='animewallpaper-export-directory-');self.addCleanup(temp.cleanup)
        self.root=Path(temp.name);self.folder=self.root/'data'/APP/'collection-exports';self.folder.mkdir(parents=True)
        self.path=self.folder/'local-favorites-v1-test.json'
        item={'site':'yandere','postId':1,'width':100,'height':100,'uploader':'test','contentRating':'safe','aggregateScore':1,'tags':[]}
        self.value={'format':'anime-wallpaper.local-favorites','version':1,'items':[{**item,'postId':i,'contentRating':'unknown' if i%2==0 else 'safe'} for i in range(1,31)]+[{**item,'site':'konachan','postId':30}]}
        self.write()

    def write(self):
        self.path.write_text(json.dumps(self.value));self.path.chmod(0o600)

    def test_full_cross_site_hidden_rating_export_is_accepted(self):
        self.assertEqual(len(exports(self.root)),1)

    def test_wrong_scope_private_fields_and_invalid_version_are_rejected(self):
        self.value['version']=True;self.write()
        with self.assertRaises(ValueError):exports(self.root)
        self.value['version']=1;self.value['items'][-1]['postId']=1;self.write()
        with self.assertRaises(ValueError):exports(self.root)
        self.value['items'][-1]['postId']=30;self.value['items'][0]['cookie']='forbidden';self.write()
        with self.assertRaises(ValueError):exports(self.root)

    def test_partial_different_export_and_link_are_rejected_without_cleanup(self):
        partial=self.folder/'local-favorites-v1-test.part';partial.write_bytes(b'keep partial')
        with self.assertRaises(ValueError):exports(self.root)
        self.assertEqual(partial.read_bytes(),b'keep partial');partial.unlink()
        other=self.folder/'local-favorites-v1-other.json';other.write_bytes(self.path.read_bytes()+b' ');other.chmod(0o600)
        with self.assertRaises(ValueError):exports(self.root)
        other.unlink()
        if os.name=='posix':
            other.symlink_to(self.path)
            with self.assertRaises(ValueError):exports(self.root)
            self.assertTrue(self.path.exists())


if __name__=='__main__':unittest.main()
