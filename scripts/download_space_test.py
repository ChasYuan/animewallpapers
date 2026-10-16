"""私有空间不足测试的危险操作前置拒绝；不创建namespace或挂载。"""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from measure_download_space import namespace_proof,run,midwrite_proof,readonly_proof,TEST,MIDWRITE_PROTOCOL,READONLY_PROTOCOL


class SpaceRunnerTests(unittest.TestCase):
    def test_distinct_mount_network_and_single_uid_mapping_are_required(self):
        recorded={'mnt':'mnt:[1]','net':'net:[2]'};current={'mnt':'mnt:[3]','net':'net:[4]'}
        namespace_proof(recorded,current,'0 1000 1',0)
        for changes in ({'mnt':'mnt:[1]'},{'net':'net:[2]'}):
            with self.assertRaises(ValueError):namespace_proof(recorded,{**current,**changes},'0 1000 1',0)
        for mapping in ('0 0 4294967295','1000 1000 1','0 1000 2','0 1000 1\n1 1001 1',''):
            with self.assertRaises(ValueError):namespace_proof(recorded,current,mapping,0)
        with self.assertRaises(ValueError):namespace_proof(recorded,current,'0 1000 1',1000)

    def test_ordinary_empty_and_unknown_files_never_launch_or_create_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'binary';output=root/'download-space-case'
            for body in (b'',b'ordinary-release',b'other test binary'):
                binary.write_bytes(body)
                with patch('measure_download_space.subprocess.run') as launch:
                    with self.assertRaises(ValueError):run(binary,output)
                    launch.assert_not_called()
                    self.assertFalse(output.exists())

    def test_old_space_test_binary_cannot_start_new_midwrite_scenario(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'old-test';binary.write_bytes(TEST.encode())
            output=root/'download-space-old'
            with patch('measure_download_space.subprocess.run') as launch:
                with self.assertRaisesRegex(ValueError,'midwrite_test_binary_required'):
                    run(binary,output,'midwrite')
                launch.assert_not_called()
                self.assertFalse(output.exists())

    def test_midwrite_needs_actual_prefix_and_full_space_evidence(self):
        proof={'protocol':MIDWRITE_PROTOCOL,'first_chunk_written_bytes':65536,'partial_file_bytes':65536,
               'filesystem_bytes':262144,'available_before_pressure':192512,'available_bytes_at_failure':0,
               'free_inodes_at_failure':125,'filled_bytes':192512,'errno':28}
        receipt={'filesystem_bytes':262144,'body_bytes':186000,'midwrite':proof}
        self.assertTrue(midwrite_proof(receipt))
        for change in ({'first_chunk_written_bytes':0},{'partial_file_bytes':True},{'available_bytes_at_failure':4096},
                       {'available_before_pressure':0},{'errno':5},{'protocol':'old'},{'filled_bytes':0}):
            self.assertFalse(midwrite_proof({**receipt,'midwrite':{**proof,**change}}))
        for body in (65536,True,None,300000):
            self.assertFalse(midwrite_proof({**receipt,'body_bytes':body}))
        self.assertFalse(midwrite_proof({}))

    def test_readonly_needs_kernel_error_capacity_and_explicit_write_restore(self):
        proof={'protocol':READONLY_PROTOCOL,'errno':30,'filesystem_bytes':262144,
               'available_bytes_at_failure':258048,'free_inodes_at_failure':126,
               'target_identity_preserved':True,'read_only_probe_failed':True,'read_write_restored':True}
        receipt={'filesystem_bytes':262144,'readonly':proof}
        self.assertTrue(readonly_proof(receipt))
        for change in ({'errno':28},{'errno':True},{'available_bytes_at_failure':0},
                       {'available_bytes_at_failure':262144},{'free_inodes_at_failure':0},
                       {'target_identity_preserved':False},{'read_only_probe_failed':1},
                       {'read_write_restored':False},{'filesystem_bytes':1048576},{'protocol':'old'}):
            self.assertFalse(readonly_proof({**receipt,'readonly':{**proof,**change}}))
        self.assertFalse(readonly_proof({}))

    def test_old_test_binary_never_launches_readonly_remount_scenario(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'old';binary.write_bytes(TEST.encode()+MIDWRITE_PROTOCOL.encode())
            with patch('measure_download_space.subprocess.run') as launch:
                with self.assertRaisesRegex(ValueError,'readonly_test_binary_required'):
                    run(binary,root/'download-space-old','readonly')
                launch.assert_not_called()
                self.assertFalse((root/'download-space-old').exists())


if __name__=='__main__':unittest.main()
