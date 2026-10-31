"""缓存状态必须被实际观测；拒绝误标状态、旧二进制与根外／链接文件。"""
from copy import deepcopy
import os
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch
from measure_startup_cache import proof_satisfies,prepare_cache,validate_receipt,residency

class StartupCacheTests(unittest.TestCase):
    def test_precondition_does_not_treat_advice_or_unknown_as_success(self):
        self.assertTrue(proof_satisfies('warm',{'pages':100,'resident_pages':99,'resident_fraction':.99}))
        self.assertTrue(proof_satisfies('file-cache-nonresident',{'pages':100,'resident_pages':1,'resident_fraction':.01}))
        for value in [{'pages':0,'resident_pages':0,'resident_fraction':0},{'pages':100,'resident_pages':2,'resident_fraction':0},{'pages':100,'resident_pages':2,'resident_fraction':.02},{'pages':True,'resident_pages':0,'resident_fraction':0},{'pages':100,'resident_pages':0,'resident_fraction':float('nan')}]:self.assertFalse(proof_satisfies('file-cache-nonresident',value))
    def test_mincore_only_uses_defined_low_bit(self):
        with tempfile.TemporaryDirectory() as name:
            path=Path(name)/'pages';path.write_bytes(bytes(os.sysconf('SC_PAGE_SIZE')*2));fd=os.open(path,os.O_RDWR)
            def mincore(address,size,flags):flags[0]=0x80;flags[1]=0x81;return 0
            try:
                with patch('measure_startup_cache.ctypes.CDLL',return_value=SimpleNamespace(mincore=mincore)):
                    value=residency(fd)
                self.assertEqual(value['resident_fraction'],.5);self.assertEqual(value['resident_pages'],1)
            finally:os.close(fd)
    def test_path_and_hardlinks_are_rejected_before_cache_advice(self):
        with tempfile.TemporaryDirectory() as name:
            root=Path(name);folder=root/'payload';folder.mkdir();path=folder/'database.sqlite3';path.write_bytes(bytes(4096));linked=folder/'linked';linked.symlink_to(path)
            with patch('measure_startup_cache.os.posix_fadvise',create=True) as advice:
                with self.assertRaisesRegex(ValueError,'path_scope'):prepare_cache(linked,root,'file-cache-nonresident')
                os.link(path,folder/'hardlink')
                with self.assertRaisesRegex(ValueError,'ownership_or_budget'):prepare_cache(path,root,'file-cache-nonresident')
                advice.assert_not_called()
            self.assertEqual(path.read_bytes(),bytes(4096))
    def test_fixed_source_and_timing_receipt_are_required(self):
        good={'passed':True,'payloadMiB':1,'sourceBytes':1204224,'openMs':1.2,'settingsSafe':True,'payloadBytesPreserved':True,'integrity':'ok','sidecarAndTemporaryResidue':False,'sourceSha256':'a'*64}
        self.assertIs(validate_receipt(good,1,'open','a'*64),good)
        for changes in [{'sourceSha256':'b'*64},{'openMs':True},{'openMs':-1},{'openMs':float('nan')},{'sourceBytes':True},{'passed':1},{'sidecarAndTemporaryResidue':True},{'extra':1}]:
            value=deepcopy(good);value.update(changes)
            with self.subTest(changes=changes),self.assertRaises(ValueError):validate_receipt(value,1,'open','a'*64)
        with self.assertRaises(ValueError):validate_receipt(good,1,'prepare','a'*64)
if __name__=='__main__':unittest.main()
