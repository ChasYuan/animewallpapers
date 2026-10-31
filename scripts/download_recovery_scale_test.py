"""启动核验规模工具的范围、来源、终态和文件审计反例；不启动桌面。"""
from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
from measure_download_recovery_scale import APP, PROTOCOL, audit, run, seed, validate_metrics


class RecoveryScaleTests(unittest.TestCase):
    def metrics(self):
        def sample(at,checked,running):
            return dict(atMs=at,checked=checked,verified=checked,missing=0,failed=0,skipped=0,running=running,incomplete=False)
        return dict(count=100,visible=True,samples=[sample(1,0,True),sample(25000,99,False)],
                    operations=[dict(name=name,elapsedMs=2,duringRecovery=True) for name in ('page','verify','review','cancel-review','ui-review','ui-cancel')],
                    framesMs=list(range(0,25001,100)))

    def test_requires_terminal_conservation_real_pacing_and_concurrent_operations(self):
        self.assertTrue(validate_metrics(self.metrics(),100))
        for key,value in [('running',True),('verified',98),('incomplete',True),('checked',True),('failed',1),('atMs',100)]:
            data=self.metrics();data['samples'][-1][key]=value
            self.assertFalse(validate_metrics(data,100))
        for change in ({'visible':False},{'framesMs':[1,1]},{'count':True},{'samples':[]},{'extra':0}):
            data=self.metrics();data.update(change);self.assertFalse(validate_metrics(data,100))
        for value in (None,{},[],True):self.assertFalse(validate_metrics(value,100))
        data=self.metrics();data['operations'][0]['duringRecovery']=False;self.assertFalse(validate_metrics(data,100))
        data=self.metrics();data['operations'][0]['elapsedMs']=float('nan');self.assertFalse(validate_metrics(data,100))
        data=self.metrics();data['framesMs']=list(range(30));self.assertFalse(validate_metrics(data,100))

    def test_ordinary_binary_and_wrong_scope_reject_before_desktop_or_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'binary';output=root/'unrelated'
            for body in (b'',b'ordinary',PROTOCOL):
                binary.write_bytes(body)
                with patch('measure_download_recovery_scale.require_unlocked_desktop') as desktop:
                    with self.assertRaises(ValueError):run(binary,output,100)
                    desktop.assert_not_called();self.assertFalse(output.exists())
            binary.write_bytes(PROTOCOL+b'M0_SMOKE_START download-recovery-scale-init')
            with patch('measure_download_recovery_scale.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'dedicated_scale_output_required'):run(binary,output,100)
                desktop.assert_not_called()

    def test_invalid_count_is_rejected_before_binary_access(self):
        with patch('measure_download_recovery_scale.require_binary') as binary:
            for count in (True,0,101,1001):
                with self.assertRaisesRegex(ValueError,'invalid_scale_count'):run(Path('/missing'),Path('/missing'),count)
            binary.assert_not_called()

    def test_actual_seed_images_records_and_watermark_are_audited_independently(self):
        with tempfile.TemporaryDirectory() as temporary:
            output=Path(temporary);root=output/'data'/APP;root.mkdir(parents=True)
            database=root/'wallpaper.sqlite3'
            with closing(sqlite3.connect(database)) as connection:
                # 与生产迁移同一SQL，仅离线创建工具反例夹具，不代替应用初始化验收。
                for migration in sorted(Path('src-tauri/migrations').glob('*.sql')):
                    connection.executescript(migration.read_text())
            proof=seed(output,100)
            self.assertTrue(audit(output,proof)['passed'])
            image=root/'saved-previews/yandere-1-preview.jpg';original=image.read_bytes()
            image.write_bytes(b'x'*len(original))
            with self.assertRaisesRegex(ValueError,'scale_image_changed'):audit(output,proof)
            image.write_bytes(original)
            with closing(sqlite3.connect(database)) as connection:
                connection.execute('UPDATE downloads SET needs_verification=1 WHERE task_id=1');connection.commit()
            with self.assertRaisesRegex(ValueError,'scale_task_changed'):audit(output,proof)


if __name__=='__main__':unittest.main()
