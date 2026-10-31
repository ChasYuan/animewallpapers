"""受控程序不得混入普通包、smoke、失配身份或不安全数据目录。"""
import contextlib
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import account_write_launcher as launcher
import prepare_account_write as preparation


class ControlledTrialTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='animewallpaper-controlled-test-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.binary = self.root / 'animewallpapers-controlled'
        body = bytearray(64); body[:5] = b'\x7fELF\x02'; body[18:20] = (62).to_bytes(2, 'little')
        self.body = bytes(body) + b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1 ANIMEWALLPAPER_ACCOUNT_WRITE_PREFLIGHT_V2'
        self.binary.write_bytes(self.body)
        self.manifest = {'protocol': 'ANIMEWALLPAPER_CONTROLLED_TRIAL_V1', 'version': '0.1.0',
                         'sha256': hashlib.sha256(self.body).hexdigest(), 'bytes': len(self.body),
                         'post_id': 1270384, 'targets': [0, 3]}
        self.save_manifest()

    def save_manifest(self):
        (self.root / 'manifest.json').write_text(json.dumps(self.manifest))

    def response(self, args, **kwargs):
        self.assertTrue(args[0].startswith('/proc/self/fd/'))
        self.assertEqual(kwargs['pass_fds'], (int(args[0].split('/')[-1]),))
        if args[-1] == '--build-info':
            result = {'protocol': 'ANIMEWALLPAPER_BUILD_INFO_V1', **{key: self.manifest[key] for key in ('version', 'sha256', 'bytes')}}
        else:
            self.assertEqual(args[-1], '--account-write-preflight-v2')
            result = {'protocol': 'ANIMEWALLPAPER_ACCOUNT_WRITE_PREFLIGHT_V2', 'version': '0.1.0',
                      'smoke': False, 'writeUi': True, 'targets': [0, 3], 'transitions': [[0, 3], [3, 0]]}
        return subprocess.CompletedProcess(args, 0, json.dumps(result).encode(), b'')

    def check(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return launcher.main(['--check'], self.root)

    def test_check_uses_pinned_descriptor_and_leaves_runtime_absent(self):
        with patch.object(launcher.subprocess, 'run', side_effect=self.response) as run, \
                patch.dict(os.environ, {'ANIMEWALLPAPER_SMOKE': 'account-samples', 'ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID': '999'}):
            self.assertEqual(self.check(), 0)
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            self.assertFalse(any(key.startswith('ANIMEWALLPAPER_') for key in call.kwargs['env']))
        self.assertFalse((self.root / 'runtime').exists())

    def test_changed_digest_missing_markers_smoke_and_link_never_execute(self):
        for body in (self.body + b'changed', self.body + b'M0_SMOKE_START', b'ordinary', self.body + b'__ANIMEWALLPAPER_PREVIEW_QUEUE__'):
            self.binary.write_bytes(body)
            if body != self.body + b'changed':
                self.manifest.update(sha256=hashlib.sha256(body).hexdigest(), bytes=len(body)); self.save_manifest()
            with patch.object(launcher.subprocess, 'run') as run:
                with self.assertRaises(ValueError): self.check()
                run.assert_not_called()
        self.binary.unlink(); self.binary.symlink_to(self.root / 'missing')
        with self.assertRaises(OSError): self.check()

    def test_scope_or_identity_mismatch_never_creates_runtime(self):
        for changes in ({'post_id': 0}, {'post_id': True}, {'targets': [False, 3]}, {'bytes': True}, {'extra': 1}):
            original = self.manifest.copy(); self.manifest.update(changes); self.save_manifest()
            with patch.object(launcher.subprocess, 'run') as run:
                with self.assertRaises(ValueError): self.check()
                run.assert_not_called()
            self.manifest = original
        self.save_manifest()
        for changed in ({'smoke': True}, {'writeUi': False}, {'targets': [0, 2, 3]}, {'version': 'other'}, {'transitions': [[2,3],[3,0]]}):
            def mismatch(args, **kwargs):
                result = self.response(args, **kwargs)
                if args[-1] == '--account-write-preflight-v2':
                    value = json.loads(result.stdout); value.update(changed)
                    result.stdout = json.dumps(value).encode()
                return result
            with patch.object(launcher.subprocess, 'run', side_effect=mismatch):
                with self.assertRaises(ValueError): self.check()
        self.assertFalse((self.root / 'runtime').exists())

    def test_cli_requires_explicit_controlled_session_opt_in(self):
        for args in ([], ['--check', 'extra'], ['--enable-controlled-session', '--post-id', '999']):
            with patch.object(launcher, 'open_file') as opened:
                with self.assertRaises(ValueError): launcher.main(args, self.root)
                opened.assert_not_called()

    def test_runtime_links_or_shared_directories_are_rejected(self):
        outside = self.root / 'outside'; outside.mkdir(mode=0o700)
        runtime = self.root / 'runtime'; runtime.symlink_to(outside, target_is_directory=True)
        with self.assertRaises(ValueError): launcher.private_directory(runtime)
        runtime.unlink(); runtime.mkdir(mode=0o755)
        with self.assertRaises(ValueError): launcher.private_directory(runtime)
        self.assertEqual(list(outside.iterdir()), [])

    def test_prepare_failure_preserves_source_and_existing_output(self):
        parent = self.root / '.tools/account-write'; parent.mkdir(parents=True)
        (self.root / 'package.json').write_text('{"version":"0.1.0"}')
        output = parent / 'trial'; output.mkdir(); (output / 'keep').write_text('preserve')
        with patch.object(preparation, 'ROOT', self.root):
            with self.assertRaises(ValueError): preparation.prepare(self.binary, output, 1270384)
            self.assertEqual((output / 'keep').read_text(), 'preserve')
            failed = parent / 'failed'
            with patch.object(preparation, 'verify', side_effect=ValueError('preflight failed')):
                with self.assertRaises(ValueError): preparation.prepare(self.binary, failed, 1270384)
            self.assertFalse(failed.exists())
        self.assertEqual(self.binary.read_bytes(), self.body)
        self.assertEqual(list(parent.iterdir()), [output])

    def test_prepare_copies_verified_material_without_runtime_or_source_changes(self):
        parent = self.root / '.tools/account-write'; parent.mkdir(parents=True)
        (self.root / 'package.json').write_text('{"version":"0.1.0"}')
        scripts = self.root / 'scripts'; scripts.mkdir()
        (scripts / 'account_write_launcher.py').write_bytes(b'fixture launcher')
        output = parent / 'prepared'
        with patch.object(preparation, 'ROOT', self.root), \
                patch.object(launcher.subprocess, 'run', side_effect=self.response):
            self.assertEqual(preparation.prepare(self.binary, output, 1270384), self.manifest)
        self.assertEqual({path.name for path in output.iterdir()},
                         {'animewallpapers-controlled', 'run.py', 'manifest.json', 'README.txt'})
        self.assertEqual(self.binary.read_bytes(), self.body)
        self.assertEqual((output / 'animewallpapers-controlled').read_bytes(), self.body)
        self.assertFalse((output / 'runtime').exists())
        self.assertEqual(list(parent.iterdir()), [output])

    def test_explicit_launch_has_own_scope_data_and_cleans_inherited_smoke(self):
        def run(args, **kwargs):
            if len(args) > 1:
                return self.response(args, **kwargs)
            environment = kwargs['env']
            self.assertEqual(environment['ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID'], '1270384')
            self.assertEqual(environment['ANIMEWALLPAPER_ACCOUNT_WRITE_OPT_IN'], '1')
            self.assertNotIn('ANIMEWALLPAPER_SMOKE', environment)
            self.assertNotIn('ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1', environment)
            self.assertNotIn('VITE_ANIMEWALLPAPER_PERFORMANCE', environment)
            self.assertEqual(environment['XDG_DATA_HOME'], str(self.root / 'runtime/data'))
            for name in ('runtime', 'runtime/data', 'runtime/config', 'runtime/cache'):
                self.assertEqual((self.root / name).stat().st_mode & 0o777, 0o700)
            return subprocess.CompletedProcess(args, 7)
        original = os.umask(0o022)
        try:
            with patch.object(launcher.subprocess, 'run', side_effect=run), \
                    patch.dict(os.environ, {'ANIMEWALLPAPER_SMOKE': 'account-samples',
                                           'ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID': '999',
                                           'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1': '1',
                                           'VITE_ANIMEWALLPAPER_PERFORMANCE': '1'}), \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(launcher.main(['--enable-controlled-session'], self.root), 7)
        finally:
            os.umask(original)

    def test_lost_reply_requires_a_capable_binary_and_explicit_argument(self):
        with patch.object(launcher.subprocess, 'run', side_effect=self.response):
            with self.assertRaisesRegex(ValueError, '不支持丢回执'):
                launcher.main(['--enable-lost-reply-session'], self.root)
        self.assertFalse((self.root / 'runtime').exists())
        body = self.body + b'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1'
        self.binary.write_bytes(body)
        self.manifest.update(sha256=hashlib.sha256(body).hexdigest(), bytes=len(body))
        self.save_manifest()
        def run(args, **kwargs):
            if len(args) > 1:
                return self.response(args, **kwargs)
            self.assertEqual(kwargs['env']['ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1'], '1')
            self.assertEqual(kwargs['env']['ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID'], '1270384')
            return subprocess.CompletedProcess(args, 0)
        original = os.umask(0o022)
        try:
            with patch.object(launcher.subprocess, 'run', side_effect=run), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(launcher.main(['--enable-lost-reply-session'], self.root), 0)
        finally:
            os.umask(original)

    def ordinary(self, extra=b''):
        body = self.body.split(b'ANIMEWALLPAPER_')[0] + b'ordinary' + extra
        path = self.root / 'animewallpapers-ordinary'
        path.write_bytes(body)
        info = {'protocol': 'ANIMEWALLPAPER_BUILD_INFO_V1', 'version': '0.1.0',
                'sha256': hashlib.sha256(body).hexdigest(), 'bytes': len(body)}
        (self.root / 'ordinary.json').write_text(json.dumps(info))
        return info

    def test_ordinary_recovery_rejects_diagnostics_changed_files_and_missing_runtime(self):
        for extra in [b'M0_SMOKE_START', b'ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1',
                      b'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1']:
            self.ordinary(extra)
            with patch.object(launcher.subprocess, 'run') as run:
                with self.assertRaises(ValueError): launcher.main(['--check-recovery'], self.root)
                run.assert_not_called()
        info = self.ordinary()
        def check(args, **kwargs):
            return subprocess.CompletedProcess(args, 0, json.dumps(info).encode(), b'')
        with patch.object(launcher.subprocess, 'run', side_effect=check), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(launcher.main(['--check-recovery'], self.root), 0)
            with self.assertRaisesRegex(ValueError, '尚无受控数据'):
                launcher.main(['--recover-with-ordinary'], self.root)
        self.assertFalse((self.root / 'runtime').exists())
        (self.root / 'animewallpapers-ordinary').write_bytes(b'changed')
        with patch.object(launcher.subprocess, 'run') as run:
            with self.assertRaises(ValueError): launcher.main(['--check-recovery'], self.root)
            run.assert_not_called()

    def test_ordinary_recovery_reuses_runtime_and_never_inherits_fault_or_controlled_scope(self):
        info = self.ordinary()
        runtime = self.root / 'runtime'; runtime.mkdir(mode=0o700)
        def run(args, **kwargs):
            if len(args) > 1:
                self.assertEqual(args[-1], '--build-info')
                return subprocess.CompletedProcess(args, 0, json.dumps(info).encode(), b'')
            self.assertFalse(any(key.startswith('ANIMEWALLPAPER_') for key in kwargs['env']))
            self.assertEqual(kwargs['env']['XDG_DATA_HOME'], str(runtime / 'data'))
            return subprocess.CompletedProcess(args, 0)
        original = os.umask(0o022)
        try:
            with patch.dict(os.environ, {'ANIMEWALLPAPER_ACCOUNT_WRITE_LOST_REPLY_V1': '1',
                                         'ANIMEWALLPAPER_ACCOUNT_WRITE_POST_ID': '999'}), \
                    patch.object(launcher.subprocess, 'run', side_effect=run), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(launcher.main(['--recover-with-ordinary'], self.root), 0)
        finally:
            os.umask(original)

    def test_recovery_cannot_open_the_database_while_controlled_session_holds_its_lock(self):
        info = self.ordinary()
        runtime = self.root / 'runtime'; runtime.mkdir(mode=0o700)
        with (runtime / 'run.lock').open('w') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            def run(args, **kwargs):
                self.assertEqual(args[-1], '--build-info')
                return subprocess.CompletedProcess(args, 0, json.dumps(info).encode(), b'')
            original = os.umask(0o022)
            try:
                with patch.object(launcher.subprocess, 'run', side_effect=run) as execute, \
                        contextlib.redirect_stdout(io.StringIO()):
                    with self.assertRaises(BlockingIOError):
                        launcher.main(['--recover-with-ordinary'], self.root)
                    self.assertEqual(execute.call_count, 1)
            finally:
                os.umask(original)

    def test_prepare_includes_checked_ordinary_copy_and_rolls_back_on_recovery_check_failure(self):
        self.ordinary()
        parent = self.root / '.tools/account-write'; parent.mkdir(parents=True)
        (self.root / 'package.json').write_text('{"version":"0.1.0"}')
        scripts = self.root / 'scripts'; scripts.mkdir()
        (scripts / 'account_write_launcher.py').write_bytes(b'fixture launcher')
        output = parent / 'with-recovery'
        original_body = (self.root / 'animewallpapers-ordinary').read_bytes()
        with patch.object(preparation, 'ROOT', self.root), \
                patch.object(launcher.subprocess, 'run', side_effect=self.response), \
                patch.object(preparation, 'verify_ordinary', side_effect=ValueError('recovery failed')):
            with self.assertRaisesRegex(ValueError, 'recovery failed'):
                preparation.prepare(self.binary, output, 1270384, self.root / 'animewallpapers-ordinary')
        self.assertFalse(output.exists())
        self.assertEqual(list(parent.iterdir()), [])
        with patch.object(preparation, 'ROOT', self.root), \
                patch.object(launcher.subprocess, 'run', side_effect=self.response), \
                patch.object(preparation, 'verify_ordinary') as verified:
            preparation.prepare(self.binary, output, 1270384, self.root / 'animewallpapers-ordinary')
            self.assertEqual(verified.call_count, 1)
        self.assertEqual((output / 'animewallpapers-ordinary').read_bytes(), original_body)
        self.assertFalse((output / 'runtime').exists())


if __name__ == '__main__':
    unittest.main()
