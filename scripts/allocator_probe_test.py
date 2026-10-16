"""验证分配器统计的未知值、进程归属、预算与覆盖，避免把仪器缺项当作修复。"""
import copy
from pathlib import Path
import tempfile
import unittest
from allocator_probe import parse_snapshot, read_snapshots, summarize_allocator


def xml(fast=True):
    return (b'<observer format="1" marker="ANIMEWALLPAPER_ALLOCATOR_OBSERVER_V1" pid="1" start_ticks="10" realtime_ns="1792040000000000000" monotonic_ns="100000000000" trim_enabled="0" trim_result="-1" trim_ns="0"><malloc version="1"><heap nr="0"/>' + (b'<total type="fast" size="10"/>' if fast else b'') + b'<total type="rest" size="200"/><total type="mmap" size="40"/><system type="current" size="1000"/></malloc></observer>')


def evidence(trim=False):
    samples, records = [], []
    for step in range(13):
        epoch = 1792040000000 + step*5000
        processes = []
        for index, role in [(1, 'app'), (2, 'webview')]:
            processes.append({'pid': index, 'start_ticks': index*10, 'role': role, 'pss_bytes': step*1024})
            if step:
                record = parse_snapshot(xml())
                record.update(pid=index, start_ticks=index*10, sample_index=(step-1)*2+index, utc_epoch_ms=epoch, monotonic_ns=(100+step*5)*1_000_000_000, trim_enabled=trim, trim_result=1 if trim and step%6 == 0 else -1)
                records.append(record)
        samples.append({'utc_epoch_ms': epoch, 'process_samples': processes})
    return records, {'samples': samples}


class AllocatorProbeTests(unittest.TestCase):
    def test_optional_fast_field_stays_unknown_while_rest_is_reported(self):
        complete, partial = parse_snapshot(xml()), parse_snapshot(xml(False))
        self.assertEqual(complete['arena_free_bytes'], 210)
        self.assertEqual(complete['arena_nonfree_estimate_bytes'], 790)
        self.assertEqual(partial['arena_rest_bytes'], 200)
        for key in ['arena_fast_bytes', 'arena_free_bytes', 'arena_nonfree_estimate_bytes']:
            self.assertIsNone(partial[key])

    def test_invalid_xml_entities_duplicates_modes_and_totals_are_rejected(self):
        for raw in [xml()+b'X', b'<!DOCTYPE observer>'+xml(), xml().replace(b'size="200"', b'size="-1"'), xml().replace(b'format="1"', b'format="2"'), xml().replace(b'trim_result="-1"', b'trim_result="1"'), xml().replace(b'<total type="rest" size="200"/>', b''), xml().replace(b'<total type="rest" size="200"/>', b'<total type="rest" size="200"/><total type="rest" size="200"/>'), xml().replace(b'size="1000"', b'size="1"'), b'x'*65537]:
            with self.subTest(raw=raw[:50]):
                with self.assertRaises(ValueError):
                    parse_snapshot(raw)

    def test_pid_generation_and_observation_times_must_match_owned_process(self):
        rows, performance = evidence()
        self.assertTrue(summarize_allocator(rows, performance, 60, False)['coverage'])
        for key, value in [('pid', 3), ('start_ticks', 11), ('utc_epoch_ms', 1), ('trim_enabled', True)]:
            bad = copy.deepcopy(rows);bad[0][key] = value
            with self.assertRaises(ValueError):
                summarize_allocator(bad, performance, 60, False)

    def test_missing_pss_late_missing_records_and_missing_webview_cannot_pass(self):
        rows, performance = evidence()
        bad = copy.deepcopy(performance);bad['samples'][3]['process_samples'][1]['pss_bytes'] = None
        self.assertFalse(summarize_allocator(rows, bad, 60, False)['coverage'])
        self.assertFalse(summarize_allocator(rows[:-8], performance, 60, False)['coverage'])
        self.assertFalse(summarize_allocator([row for row in rows if row['pid'] == 1], performance, 60, False)['coverage'])

    def test_trim_requires_actual_calls_and_reports_no_assumed_release(self):
        rows, performance = evidence(True)
        report = summarize_allocator(rows, performance, 60, True)
        self.assertTrue(report['coverage'])
        self.assertTrue(all(group['trim_calls'] == 2 for group in report['groups']))
        for row in rows:
            row['trim_result'] = -1
        self.assertFalse(summarize_allocator(rows, performance, 60, True)['coverage'])

    def test_duplicate_or_backwards_process_timestamps_fail(self):
        rows, performance = evidence()
        rows[2]['monotonic_ns'] = rows[0]['monotonic_ns']
        with self.assertRaises(ValueError):
            summarize_allocator(rows, performance, 60, False)

    def test_snapshot_reader_rejects_duplicate_index_pid_mismatch_and_link(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root/'sample-1-1.xml').write_bytes(xml())
            self.assertEqual(len(read_snapshots(root)), 1)
            (root/'sample-1-2.xml').write_bytes(xml().replace(b'pid="1"', b'pid="2"'))
            with self.assertRaises(ValueError):
                read_snapshots(root)
            (root/'sample-1-2.xml').unlink()
            (root/'sample-2-2.xml').write_bytes(xml())
            with self.assertRaises(ValueError):
                read_snapshots(root)
            (root/'sample-2-2.xml').unlink()
            (root/'sample-2-1.xml').symlink_to(root/'sample-1-1.xml')
            with self.assertRaises(ValueError):
                read_snapshots(root)


if __name__ == '__main__':
    unittest.main()
