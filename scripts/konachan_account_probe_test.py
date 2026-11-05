"""认证输入边界：不启动Electron或请求源站。"""
import contextlib
import getpass
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('account_probe', Path(__file__).with_name('run-konachan-account-probe.py'))
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class Child:
    def __init__(self):
        self.stdin = io.StringIO()
        self.returncode = None
        self.wire = None

    def communicate(self, wire, timeout):
        assert timeout == 45
        self.wire = wire
        self.returncode = 0
        return json.dumps(dict(probe='konachan_account_login', kind='ready', site='konachan',
                               sameSession=True, identityVerified=True, applicationLogin=False,
                               apiRequests=1, bodyDiskWrites=0)), None

    def poll(self):
        return self.returncode

    def wait(self, timeout):
        self.returncode = 0


class InputBoundary(unittest.TestCase):
    def test_inspection_cannot_launch_write_or_use_arbitrary_directory(self):
        with patch.object(probe.subprocess, 'Popen') as spawn:
            for kwargs in [dict(inspect_vote='../other', vote_post=410399), dict(inspect_vote='konachan-vote-PMmGlr'), dict(inspect_vote='konachan-vote-PMmGlr', vote_post=410399, approved_vote=True), dict(inspect_vote='konachan-vote-PMmGlr', vote_post=410399, vote_steps='1-2')]:
                with self.assertRaises(ValueError):
                    probe.main(**kwargs)
            spawn.assert_not_called()

    def test_inspection_uses_original_data_without_write_flags(self):
        child = Child()
        def communicate(wire, timeout):
            self.assertEqual(timeout, 300)
            child.returncode = 0
            return json.dumps(dict(probe='konachan_vote_inspection', kind='ready', postId=410399, score=0, zeroConfirmed=True, writeRequests=0)), None
        child.communicate = communicate
        with tempfile.TemporaryDirectory() as tmp, patch.object(probe, 'ROOT', Path(tmp)), \
                patch.object(probe.sys.stdin, 'isatty', return_value=True), \
                patch.object(probe.subprocess, 'Popen', return_value=child) as spawn, \
                patch('builtins.input', side_effect=['', 'synthetic', '']), \
                patch.object(probe.getpass, 'getpass', return_value='synthetic_private'), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            probe.main(vote_post=410399, inspect_vote='konachan-vote-PMmGlr')
            args = spawn.call_args.args[0]
            self.assertIn('--inspect-vote-dir=konachan-vote-PMmGlr', args)
            self.assertNotIn('--account-vote', args)
            self.assertNotIn('--approved-vote-test', args)
            self.assertNotIn('synthetic_private', output.getvalue())
            self.assertTrue(json.loads(next(Path(tmp).rglob('*.json')).read_text())['zeroConfirmed'])

    def test_vote_requires_explicit_scope_before_launch(self):
        with patch.object(probe.subprocess, 'Popen') as spawn:
            for kwargs in [dict(vote_post=410399), dict(approved_vote=True), dict(vote_post=0, approved_vote=True), dict(vote_post=410399, approved_vote=True, reads=True), dict(vote_steps='1-2'), dict(vote_post=410399, approved_vote=True, vote_steps='all')]:
                with self.assertRaises(ValueError):
                    probe.main(**kwargs)
            spawn.assert_not_called()

    def test_credentials_only_in_pipe_and_report_redacted(self):
        child = Child()
        with tempfile.TemporaryDirectory() as tmp, patch.object(probe, 'ROOT', Path(tmp)), \
                patch.object(probe.sys.stdin, 'isatty', return_value=True), \
                patch.object(probe.subprocess, 'Popen', return_value=child) as spawn, \
                patch('builtins.input', side_effect=['', 'synthetic', '']), \
                patch.object(probe.getpass, 'getpass', return_value='synthetic_private'), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            probe.main()
            self.assertEqual(json.loads(child.wire), dict(username='synthetic', password='synthetic_private'))
            self.assertNotIn('synthetic', str(spawn.call_args))
            self.assertNotIn('synthetic', output.getvalue())
            files = list(Path(tmp).rglob('*.json'))
            self.assertEqual(len(files), 1)
            self.assertNotIn('synthetic', files[0].read_text())
            self.assertTrue(json.loads(files[0].read_text())['identityVerified'])

    def test_no_tty_does_not_launch(self):
        with patch.object(probe.sys.stdin, 'isatty', return_value=False), patch.object(probe.subprocess, 'Popen') as spawn:
            with self.assertRaises(RuntimeError):
                probe.main()
            spawn.assert_not_called()

    def test_approved_vote_keeps_scope_and_retained_recovery_report(self):
        child = Child()
        def communicate(wire, timeout):
            self.assertEqual(timeout, 300)
            child.wire = wire
            child.returncode = 0
            return json.dumps(dict(probe='konachan_account_vote', kind='trial_unknown', postId=410399,
                                   restoreRequired=True, dataRetained=True, dataDirectory='.tools/validation/konachan-vote-synthetic')), None
        child.communicate = communicate
        with tempfile.TemporaryDirectory() as tmp, patch.object(probe, 'ROOT', Path(tmp)), \
                patch.object(probe.sys.stdin, 'isatty', return_value=True), \
                patch.object(probe.subprocess, 'Popen', return_value=child) as spawn, \
                patch('builtins.input', side_effect=['', 'synthetic', '']), \
                patch.object(probe.getpass, 'getpass', return_value='synthetic_private'), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            probe.main(vote_post=410399, approved_vote=True, vote_steps='1-2', attempt=2)
            self.assertIn('--vote-post-id=410399', spawn.call_args.args[0])
            self.assertIn('--approved-vote-test', spawn.call_args.args[0])
            self.assertIn('--vote-steps=1-2', spawn.call_args.args[0])
            self.assertNotIn('synthetic_private', output.getvalue())
            report = json.loads(next(Path(tmp).rglob('*.json')).read_text())
            self.assertTrue(next(Path(tmp).rglob('*.json')).name.endswith('-1-2-attempt-2-observed.json'))
            self.assertTrue(report['restoreRequired'])
            self.assertTrue(report['dataRetained'])

    def test_hidden_input_unavailable_cancels_without_sending_credentials(self):
        child = Child()
        with tempfile.TemporaryDirectory() as tmp, patch.object(probe, 'ROOT', Path(tmp)), \
                patch.object(probe.sys.stdin, 'isatty', return_value=True), \
                patch.object(probe.subprocess, 'Popen', return_value=child), \
                patch('builtins.input', side_effect=['', 'synthetic']), \
                patch.object(probe.getpass, 'getpass', side_effect=getpass.GetPassWarning), \
                contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(getpass.GetPassWarning):
                probe.main()
            self.assertIsNone(child.wire)
            self.assertEqual(child.stdin.getvalue(), 'quit\n')


if __name__ == '__main__':
    unittest.main()
