"""热门矩阵报告和旧产物的前置拒绝；测试不访问网络或启动窗口。"""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from measure_popular import MATRIX_PROTOCOL, require_binary, run, valid_matrix


class PopularValidationTests(unittest.TestCase):
    def cases(self):
        return [dict(period=period,rating=rating,posts=0,visited=0,width=266,dpr=1.5,horizontalOverflow=False)
                for period in ('recent','day','week','month') for rating in ('all','safe','questionable','explicit')]

    def test_matrix_needs_unique_complete_pairs_not_only_success_flag(self):
        rows=self.cases()
        self.assertTrue(valid_matrix(rows))
        self.assertFalse(valid_matrix(rows[:-1]))
        self.assertFalse(valid_matrix([*rows[:-1],rows[0]]))
        self.assertFalse(valid_matrix([*rows,rows[0]]))
        self.assertFalse(valid_matrix(None))

    def test_matrix_rejects_missing_wrong_type_overflow_and_partial_virtual_window(self):
        for change in ({'posts':41,'visited':41},{'posts':1,'visited':0},{'posts':True},
                       {'width':1200},{'width':239},{'width':True},{'dpr':float('nan')},{'dpr':True},{'dpr':8},{'horizontalOverflow':1},
                       {'horizontalOverflow':True},{'period':'random'},{'rating':'unknown'},
                       {'secret':'not-allowed'}):
            rows=self.cases();rows[0].update(change);self.assertFalse(valid_matrix(rows))
        rows=self.cases();del rows[0]['visited'];self.assertFalse(valid_matrix(rows))

    def test_ordinary_and_old_binary_never_open_desktop_or_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'fixed';output=root/'popular-output'
            for body in (b'',b'ordinary',b'M0_SMOKE_START popular-restore'):
                binary.write_bytes(body)
                with patch('measure_popular.require_unlocked_desktop') as desktop, patch('measure_popular.subprocess.Popen') as launch:
                    with self.assertRaises(ValueError):run(binary,output,True)
                    desktop.assert_not_called();launch.assert_not_called();self.assertFalse(output.exists())

    def test_static_preflight_requires_both_smoke_and_specific_protocol(self):
        with tempfile.TemporaryDirectory() as temporary:
            binary=Path(temporary)/'fixed'
            for body in (MATRIX_PROTOCOL,b'M0_SMOKE_START '+MATRIX_PROTOCOL):
                binary.write_bytes(body)
                with self.assertRaises(ValueError):require_binary(binary,True)
            binary.write_bytes(b'M0_SMOKE_START popular-restore '+MATRIX_PROTOCOL)
            require_binary(binary,True)

    def test_default_run_uses_current_matrix_and_rejects_historical_only_binary(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'old';binary.write_bytes(b'M0_SMOKE_START popular-restore')
            with patch('measure_popular.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'popular_matrix_binary_required'):run(binary,root/'output')
                desktop.assert_not_called()

    def test_invalid_scope_never_resolves_binary(self):
        with patch('measure_popular.require_binary') as binary:
            with self.assertRaisesRegex(ValueError,'invalid_matrix_scope'):run(Path('/missing'),Path('/missing'),'yes')
            binary.assert_not_called()


if __name__=='__main__':unittest.main()
