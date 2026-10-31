"""原生关闭证据必须有窗口事件，不接受finish_smoke或完整正文冒充中断。"""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import measure_window_close as close


class WindowCloseTests(unittest.TestCase):
    def proof(self, phase='active'):
        return {'phase':phase,'completed':[1],'transferring':[2] if phase=='active' else [],'paused':[2] if phase=='recover' else [],
                'activity':[{'taskId':2,'phase':'reading','receivedBytes':8192,'totalBytes':200000}] if phase=='active' else []}
    def log(self, proof):
        return 'ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1\nANIMEWALLPAPER_NATIVE_CLOSE_MAPPED_V1\nNATIVE_CLOSE_PROOF '+json.dumps(proof)+'\n'
    def test_native_event_and_process_path_are_required(self):
        text=self.log(self.proof());self.assertEqual(close.parse_close(text,'active')['completed'],[1])
        for invalid in [text.replace('ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1\n',''),text+'ANIMEWALLPAPER_NATIVE_CLOSE_REQUESTED_V1\n',text+'M0_SMOKE {"passed":true}\n']:
            with self.assertRaises(ValueError):close.parse_close(invalid,'active')
    def test_inflight_bytes_and_recovery_scope_are_independent(self):
        for changed in [{'receivedBytes':0},{'receivedBytes':200000},{'totalBytes':True},{'taskId':99}]:
            proof=self.proof();proof['activity'][0].update(changed)
            with self.assertRaises(ValueError):close.parse_close(self.log(proof),'active')
        self.assertEqual(close.parse_close(self.log(self.proof('recover')),'recover')['paused'],[2])
        with self.assertRaises(ValueError):close.parse_close(self.log(self.proof()),'recover')
    def test_unsafe_output_is_refused_before_desktop(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-window-close-') as directory:
            root=Path(directory)
            with patch.object(close,'require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'new_dedicated_window_close_output_required'):
                    close.run(root/'unused',root/'window-close-unused')
                desktop.assert_not_called()


if __name__=='__main__':unittest.main()
