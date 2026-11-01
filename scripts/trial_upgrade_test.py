"""替换试用程序前拒绝改包、目录穿越、runtime写入与非预期启动器。"""
import json
import sqlite3
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import measure_trial_upgrade as upgrade


class TrialUpgradeTests(unittest.TestCase):
    def test_readiness_keeps_old_schema_explicit_and_requires_current_candidate_schema(self):
        with tempfile.TemporaryDirectory(prefix='animewallpaper-upgrade-schema-') as root:
            path=Path(root)/'test.sqlite3'
            for version in (0,19,20,21):
                with sqlite3.connect(path) as db:
                    db.execute('PRAGMA user_version='+str(version))
                self.assertEqual(upgrade.database_ready(path),version==20)
                self.assertEqual(upgrade.database_ready(path,(19,20)),version in (19,20))

    def personal_fixture(self):
        db=sqlite3.connect(':memory:');self.addCleanup(db.close)
        db.execute('PRAGMA foreign_keys=ON')
        for migration in sorted((upgrade.ROOT/'src-tauri/migrations').glob('*.sql')):
            db.executescript(migration.read_text())
        upgrade.seed_personal_data(db)
        return db

    def test_personal_data_includes_home_rules_and_both_histories(self):
        db=self.personal_fixture();baseline=upgrade.personal_state(db)
        self.assertEqual(baseline['home_search_id'],701)
        self.assertEqual(len(baseline['saved_searches']),2)
        self.assertEqual(len(baseline['search_history']),2)
        self.assertEqual(baseline['view_history'][0][2],42)
        self.assertEqual(baseline['last_search'],baseline['search_history'][0])

    def test_normal_history_promotion_preserves_semantics_but_loss_and_home_change_do_not(self):
        db=self.personal_fixture();baseline=upgrade.personal_state(db)
        current=db.execute('SELECT spec FROM search_history ORDER BY history_id DESC LIMIT 1').fetchone()[0]
        db.execute('DELETE FROM search_history WHERE spec=?',(current,))
        db.execute('INSERT INTO search_history(spec) VALUES (?)',(current,))
        self.assertEqual(upgrade.personal_state(db),baseline)
        db.execute('DELETE FROM view_history')
        self.assertNotEqual(upgrade.personal_state(db),baseline)

    def test_synthetic_account_upgrade_expectations_preserve_scope_metadata_and_stable_states(self):
        db=self.personal_fixture();upgrade.seed_account_data(db)
        before=upgrade.account_state(db);expected=upgrade.recovered_account_state(before)
        self.assertEqual(upgrade.account_state(db),before)
        self.assertEqual(len(before['mirrors']),9)
        self.assertEqual(len(before['operations']),9)
        self.assertEqual([row[-2] for row in expected['operations']],['paused','unknown','unknown','confirmed','conflict','paused','failed','paused','paused'])
        self.assertEqual([row[-1] for row in expected['operations']],[21,21,20,20,20,20,20,21,21])
        self.assertEqual([row[-1] for row in expected['scans']],['paused','complete','paused'])
        self.assertTrue(all(row[1] is None for row in expected['sessions']))
        self.assertEqual(expected['seen'],before['seen'])
        for prior,current in zip(before['mirrors'],expected['mirrors']):
            self.assertEqual(prior[:-2],current[:-2])
            self.assertEqual(current[-2:],(1,11) if prior[:3] in [('yandere',101,43),('yandere',101,44)] else (0,10))
        for prior,current in zip(before['operations'],expected['operations']):
            self.assertEqual(prior[:-2],current[:-2])
        db= self.personal_fixture();baseline=upgrade.personal_state(db)
        db.execute('DELETE FROM saved_searches WHERE search_id=701')
        self.assertIsNone(upgrade.personal_state(db)['home_search_id'])
        self.assertNotEqual(upgrade.personal_state(db),baseline)

    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix='animewallpaper-upgrade-')
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        (self.root/'animewallpapers').write_bytes(b'test only, never executed')
        (self.root/'run.sh').write_text(upgrade.LAUNCHER)
        (self.root/'binary.sha256').write_text(upgrade.sha(self.root/'animewallpapers')+'  animewallpapers\n')
        self.files={name:upgrade.sha(self.root/name) for name in ('animewallpapers','run.sh','binary.sha256')}
        self.manifest()

    def manifest(self,files=None):
        (self.root/'manifest.json').write_text(json.dumps({'files':self.files if files is None else files}))

    def test_known_launcher_and_exact_manifest_can_be_copied_without_runtime(self):
        files=upgrade.bundle_files(self.root)
        self.assertEqual(set(files),set(self.files)|{'manifest.json'})
        with tempfile.TemporaryDirectory(prefix='animewallpaper-upgrade-copy-') as tmp:
            target=Path(tmp);(target/'runtime').mkdir();sentinel=target/'runtime/keep';sentinel.write_bytes(b'keep')
            upgrade.copy_program(self.root,target,files)
            self.assertEqual(sentinel.read_bytes(),b'keep')
            self.assertTrue(all(upgrade.sha(target/name)==digest for name,digest in files.items()))

    def test_previous_exact_launcher_remains_accepted_for_existing_stage_packages(self):
        (self.root/'run.sh').write_text(upgrade.LEGACY_LAUNCHER)
        self.files['run.sh']=upgrade.sha(self.root/'run.sh');self.manifest()
        self.assertIn('run.sh',upgrade.bundle_files(self.root))

    def test_traversal_absolute_and_runtime_paths_rejected(self):
        for name in ('../outside','/tmp/outside','docs/../../outside','runtime/data','docs//file','./run.sh','docs\\file'):
            self.manifest({**self.files,name:'a'*64})
            with self.assertRaisesRegex(ValueError,'unsafe_trial_file'):upgrade.bundle_files(self.root)

    def test_changed_binary_and_linked_material_do_not_pass_digest_binding(self):
        (self.root/'animewallpapers').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError,'trial_file_changed'):upgrade.bundle_files(self.root)
        (self.root/'linked').symlink_to(self.root/'run.sh')
        self.files['animewallpapers']=upgrade.sha(self.root/'animewallpapers')
        self.manifest({**self.files,'linked':upgrade.sha(self.root/'run.sh')})
        with self.assertRaisesRegex(ValueError,'trial_file_changed'):upgrade.bundle_files(self.root)

    def test_even_rehashed_unknown_launcher_is_not_executed(self):
        (self.root/'run.sh').write_text('#!/bin/sh\necho replaced\n')
        self.files['run.sh']=upgrade.sha(self.root/'run.sh');self.manifest()
        with self.assertRaisesRegex(ValueError,'unrecognized_trial_launcher'):upgrade.bundle_files(self.root)

    def test_bad_manifest_rejects_before_desktop_or_new_output(self):
        (self.root/'manifest.json').write_text('[]')
        output=self.root/'.tools/runtime/trial-upgrade-unused';output.parent.mkdir(parents=True)
        with patch.object(upgrade,'ROOT',self.root),patch.object(upgrade,'require_unlocked_desktop') as desktop:
            with self.assertRaisesRegex(ValueError,'invalid_trial_manifest'):upgrade.run(self.root,self.root,output)
            desktop.assert_not_called()
        self.assertFalse(output.exists())


if __name__=='__main__':unittest.main()
