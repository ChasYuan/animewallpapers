"""特殊路径探测只执行已核对的普通CLI，保留源包、私有坏库和现有输出。"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import measure_trial_paths as paths
from package_trial import LAUNCHER,sha


class TrialPathTests(unittest.TestCase):
    def setUp(self):
        self.temporary=tempfile.TemporaryDirectory(prefix='animewallpaper-trial-path-');self.addCleanup(self.temporary.cleanup)
        self.root=Path(self.temporary.name).resolve();self.trials=self.root/'.tools/trials';self.runtime=self.root/'.tools/runtime'
        self.trials.mkdir(parents=True);self.runtime.mkdir()
        self.candidate=self.trials/'animewallpapers-fixture';self.candidate.mkdir()
        (self.candidate/'animewallpapers').write_bytes(b'fixture binary, never executed')
        (self.candidate/'run.sh').write_text(LAUNCHER)
        (self.candidate/'binary.sha256').write_text(sha(self.candidate/'animewallpapers')+'  animewallpapers\n')
        self.files={name:sha(self.candidate/name) for name in ('animewallpapers','run.sh','binary.sha256')}
        (self.candidate/'manifest.json').write_text(json.dumps({'version':'0.1.0','files':self.files}))
        self.output=self.runtime/'trial-path-fixture'

    def run_paths(self):
        with patch.object(paths,'ROOT',self.root):return paths.run(self.candidate,self.output)

    def identity(self,binary):return {'protocol':'ANIMEWALLPAPER_BUILD_INFO_V1','version':'0.1.0','sha256':sha(binary),'bytes':binary.stat().st_size}

    def test_old_or_changed_program_rejected_before_copy_or_execution(self):
        with patch.object(paths,'probe') as probe:
            with self.assertRaises(ValueError):self.run_paths()
            probe.assert_not_called()
        self.assertFalse(self.output.exists())
        (self.candidate/'animewallpapers').write_bytes(b'changed')
        with patch.object(paths,'probe') as probe:
            with self.assertRaisesRegex(ValueError,'trial_file_changed'):self.run_paths()
            probe.assert_not_called()

    def test_existing_output_source_links_and_output_parent_links_are_rejected(self):
        self.output.mkdir();sentinel=self.output/'keep';sentinel.write_bytes(b'keep')
        with patch.object(paths,'bundle_files') as read:
            with self.assertRaisesRegex(ValueError,'new_trial_path_output_required'):self.run_paths()
            read.assert_not_called()
        self.assertEqual(sentinel.read_bytes(),b'keep');sentinel.unlink();self.output.rmdir()
        original=self.trials/'original';self.candidate.rename(original);self.candidate.symlink_to(original,target_is_directory=True)
        with self.assertRaisesRegex(ValueError,'owned_trial_package_required'):self.run_paths()
        self.candidate.unlink();original.rename(self.candidate)
        outside=self.root/'outside';self.runtime.rename(outside);self.runtime.symlink_to(outside,target_is_directory=True)
        with self.assertRaisesRegex(ValueError,'new_trial_path_output_required'):self.run_paths()
        self.assertFalse((outside/self.output.name).exists())

    def test_three_path_cases_remove_display_environment_and_preserve_private_data(self):
        calls=[]
        def probe(binary,version,digest,cwd,environment):
            calls.append(binary)
            for name in ('DISPLAY','WAYLAND_DISPLAY','DBUS_SESSION_BUS_ADDRESS','ANIMEWALLPAPER_SMOKE'):self.assertNotIn(name,environment)
            self.assertTrue(cwd.is_relative_to(self.output));self.assertEqual(version,'0.1.0');self.assertEqual(digest,self.files['animewallpapers'])
            data=Path(environment['XDG_DATA_HOME']);self.assertTrue(data.is_relative_to(self.output))
            self.assertTrue((data/'io.github.ChasYuan.animewallpaper/wallpaper.sqlite3').read_bytes().startswith(b'not a database'))
            return {'identity':self.identity(binary),'stderr_bytes':0}
        with patch.object(paths,'require_release'),patch.object(paths,'probe',side_effect=probe),patch.dict(os.environ,{'DISPLAY':'fixture','ANIMEWALLPAPER_SMOKE':'fixture'}):
            report=self.run_paths()
        self.assertTrue(report['passed']);self.assertEqual(len(calls),3)
        self.assertEqual(calls[1].parent.name,'本机 试用 $目录');self.assertEqual(calls[2].name,'程序 本体')
        self.assertEqual(paths.bundle_files(self.candidate),paths.bundle_files(self.output/'本机 试用 $目录'))
        self.assertFalse((self.candidate/'runtime').exists())

    def test_cli_business_write_stops_further_probes_and_keeps_source_package(self):
        def changed(binary,version,digest,cwd,environment):
            (Path(environment['XDG_DATA_HOME'])/'new.sqlite3').write_bytes(b'changed by test double')
            return {'identity':self.identity(binary),'stderr_bytes':0}
        with patch.object(paths,'require_release'),patch.object(paths,'probe',side_effect=changed) as probe:
            report=self.run_paths()
        self.assertFalse(report['passed']);self.assertEqual(report['failure'],'trial_cli_business_data_changed');self.assertEqual(probe.call_count,1)
        self.assertFalse((self.candidate/'runtime').exists());self.assertEqual(sha(self.candidate/'animewallpapers'),self.files['animewallpapers'])

    def test_probe_requires_exact_protocol_version_digest_length_and_bounded_output(self):
        binary=self.candidate/'animewallpapers';valid=self.identity(binary)
        for updates in ({'version':'old'},{'protocol':'old'},{'bytes':True},{'bytes':0},{'sha256':'0'*64},{'extra':'field'}):
            result=subprocess.CompletedProcess([],0,json.dumps({**valid,**updates}),'')
            with patch.object(paths.subprocess,'run',return_value=result):
                with self.assertRaisesRegex(ValueError,'trial_cli_identity_mismatch'):paths.probe(binary,'0.1.0',sha(binary),self.root,{})
        for stdout,stderr in [('x'*4097,''),('{}','x'*8193)]:
            with patch.object(paths.subprocess,'run',return_value=subprocess.CompletedProcess([],0,stdout,stderr)):
                with self.assertRaisesRegex(ValueError,'trial_cli_output_budget'):paths.probe(binary,'0.1.0',sha(binary),self.root,{})
        with patch.object(paths.subprocess,'run',return_value=subprocess.CompletedProcess([],0,json.dumps(valid),'')) as run:
            self.assertEqual(paths.probe(binary,'0.1.0',sha(binary),self.root,{})['identity'],valid)
            self.assertEqual(run.call_args.args[0],[str(binary),'--build-info']);self.assertEqual(run.call_args.kwargs['cwd'],self.root)
            self.assertEqual(run.call_args.kwargs['stdin'],subprocess.DEVNULL)


if __name__=='__main__':unittest.main()
