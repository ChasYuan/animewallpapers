"""运行程序标识验证器不得接受缺项、旧产物或改变后的摘要。"""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from measure_running_build import run, valid_receipt


class RunningBuildTests(unittest.TestCase):
    def test_old_artifact_is_rejected_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-running-build-') as root:
            binary=Path(root)/'old';output=Path(root)/'unused'
            for body in (b'ordinary',b'M0_SMOKE_START',b'ANIMEWALLPAPER_RUNNING_BUILD_V1'):
                binary.write_bytes(body)
                with patch('measure_running_build.require_unlocked_desktop') as desktop:
                    with self.assertRaises(ValueError):run(binary,output)
                    desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_receipt_requires_exact_actual_binary_and_completed_visible_workflow(self):
        digest='a'*64
        valid={'passed':True,'stage':'running-build-complete','posts':7,'mode':'offline','decoded':0,'connection':'sha256:'+digest,'alert':''}
        self.assertTrue(valid_receipt(valid,digest))
        for changes in ({'passed':False},{'stage':'running-build-ready'},{'posts':6},{'mode':'live'},{'connection':'sha256:'+'b'*64},{'alert':'failure'}):
            self.assertFalse(valid_receipt({**valid,**changes},digest))
        self.assertFalse(valid_receipt(None,digest))


if __name__=='__main__':unittest.main()
