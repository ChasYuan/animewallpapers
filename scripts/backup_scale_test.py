import copy
import tempfile
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch
from measure_backup_scale import FILE_BYTES, PROTOCOL, RUNTIME, dedicated_output, run, valid_seed, valid_receipt


class BackupScaleTests(unittest.TestCase):
    def test_capacity_requires_exact_generated_bytes_count_and_dimensions(self):
        seed = {'protocol':PROTOCOL,'count':8,'bytesPerFile':FILE_BYTES,'totalBytes':8*FILE_BYTES,
                'sha256':'a'*64,'width':32,'height':24}
        self.assertTrue(valid_seed(seed, 8))
        for change in ({'count':True},{'count':2},{'bytesPerFile':FILE_BYTES-1},{'totalBytes':0},
                       {'width':0},{'height':True},{'sha256':'A'*64},{'protocol':'old'},{'privateUrl':'x'}):
            self.assertFalse(valid_seed({**seed,**change}, 8))
        for count in (0,1,9,True): self.assertFalse(valid_seed(seed, count))

    def test_receipt_needs_all_five_operations_inside_frame_trace(self):
        metrics = {'framesMs':[0,1000], 'operations':[
            {'name':name,'startedMs':10+i*100,'finishedMs':60+i*100}
            for i,name in enumerate(['backup','verify-backup','restore','restore','verify-backup'])]}
        receipt = {'passed':True,'posts':8,'stage':'backup-scale-complete','snapshots':metrics}
        self.assertTrue(valid_receipt(receipt, 8))
        for change in ({'passed':1},{'posts':True},{'posts':2},{'stage':'incomplete'},{'snapshots':{}}):
            self.assertFalse(valid_receipt({**receipt,**change}, 8))
        for frames in ([], [0], [1000,0], [False,1000], [0,300]):
            self.assertFalse(valid_receipt({**receipt,'snapshots':{**metrics,'framesMs':frames}},8))
        for change in ({'startedMs':-1},{'finishedMs':1001},{'name':'fake'},{'privatePath':'x'}):
            invalid=copy.deepcopy(receipt);invalid['snapshots']['operations'][1].update(change)
            self.assertFalse(valid_receipt(invalid,8))
        invalid=copy.deepcopy(receipt);invalid['snapshots']['operations'].pop()
        self.assertFalse(valid_receipt(invalid,8))

    def test_output_must_be_new_direct_runtime_child(self):
        with tempfile.TemporaryDirectory() as root:
            runtime=Path(root);good=runtime/'backup-scale-case'
            self.assertEqual(dedicated_output(good,runtime),good)
            for output in (runtime/'other', runtime/'nested/backup-scale-case',runtime):
                with self.assertRaises(ValueError):dedicated_output(output,runtime)
            good.mkdir()
            with self.assertRaises(ValueError):dedicated_output(good,runtime)

    def test_old_artifacts_reject_before_desktop_generation_or_output(self):
        with tempfile.TemporaryDirectory() as root:
            binary,probe=Path(root)/'app',Path(root)/'probe'
            output=RUNTIME/f'backup-scale-refused-test-{uuid.uuid4().hex}'
            for app,gen in [(b'',b''),(b'M0_SMOKE_START',PROTOCOL.encode()),
                            (b'M0_SMOKE_START ANIMEWALLPAPER_BACKUP_SCALE_UI_V1',b'ordinary')]:
                binary.write_bytes(app);probe.write_bytes(gen)
                with patch('measure_backup_scale.require_unlocked_desktop') as desktop, patch('measure_backup_scale.subprocess.run') as launch:
                    with self.assertRaisesRegex(ValueError,'artifact_required'):run(binary,probe,output,2,160)
                    desktop.assert_not_called();launch.assert_not_called();self.assertFalse(output.exists())


if __name__ == '__main__': unittest.main()
