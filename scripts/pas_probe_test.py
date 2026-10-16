import unittest
from pas_probe import Parser,numbers,summarize,MAX_LINE

TREE={(42,1234):{'role':'webview','pss_bytes':1000}}
VALUE='20% Alloc: 10/20 (CO)/30 (CT)/100 (R); Frag: 5 (17%)'


def block(pid=42):
    return f'{pid}: Heap Status:\n'+''.join(f'    All Heaps Non-Utility {kind} Summary: {VALUE}\n' for kind in ['Segregated','Bitfit','Large'])+'    Compact Expendable Memory: xxx\n'


class PasTests(unittest.TestCase):
    def test_summary_format_and_bounds_come_from_pinned_upstream(self):
        self.assertEqual(numbers(VALUE)['cached_bytes'],0)
        self.assertEqual(numbers(VALUE+'; Cached: 7')['cached_bytes'],7)
        for bad in [VALUE.replace('10/20','31/20'),VALUE.replace('30 (CT)','101 (CT)'),VALUE.replace('Frag: 5','Frag: 50'),VALUE+'; Cached: 50',VALUE.replace('10/20','99999999999999999999/20'),'missing']:
            with self.assertRaises(ValueError):numbers(bad)

    def test_split_lines_bind_current_process_generation_and_numeric_totals_only(self):
        parser=Parser();body=block().encode();parser.feed(body[:18],1000,TREE);parser.feed(body[18:],1200,TREE)
        self.assertEqual(len(parser.records),1);row=parser.records[0]
        self.assertEqual((row['pid'],row['start_ticks'],row['role']),(42,1234,'webview'))
        self.assertEqual(row['totals']['allocated_bytes'],30)
        self.assertEqual(row['totals']['committed_minus_allocated_bytes'],60)

    def test_large_measurement_receipts_are_skipped_but_do_not_hide_oversized_pas_lines(self):
        parser=Parser();receipt=b'M1_STABILITY '+b'x'*(MAX_LINE+10)
        parser.feed(receipt,1000,TREE);parser.feed(b'\n'+block().encode(),1200,TREE)
        self.assertEqual(len(parser.records),1)
        with self.assertRaises(ValueError):Parser().feed(b'    All Heaps Non-Utility '+b'x'*MAX_LINE,1000,TREE)

    def test_interleaved_duplicate_incomplete_unbound_and_slow_blocks_never_become_complete(self):
        for body in [block().replace('    All Heaps Non-Utility Bitfit Summary:',f'43: Heap Status:\n    All Heaps Non-Utility Bitfit Summary:'),
                     block().replace('    All Heaps Non-Utility Bitfit Summary:',f'    All Heaps Non-Utility Segregated Summary:'),
                     block().replace('    All Heaps Non-Utility Large Summary:',f'    All Heaps Non-Utility Future Summary:'),block(99)]:
            parser=Parser();parser.feed(body.encode(),1000,TREE);self.assertEqual(parser.records,[])
        parser=Parser();body=block().split('    Compact Expendable')[0];parser.feed(body.encode(),1000,TREE)
        self.assertEqual(parser.records,[]);self.assertIsNotNone(parser.current)
        parser.feed(b'    Compact Expendable Memory: end\n',4000,TREE);self.assertEqual(parser.records,[])
        with self.assertRaises(ValueError):Parser().feed(b'x'*(MAX_LINE+1),1000,TREE)

    def test_coverage_needs_real_webview_span_generation_and_known_pss(self):
        parser=Parser()
        for tick in range(1,7):parser.feed(block().encode(),tick*10000,TREE)
        report=summarize(parser.records,60);self.assertTrue(report['coverage'])
        self.assertFalse(summarize(parser.records[:3],60)['coverage'])
        records=[{**row,'pss_bytes':None} for row in parser.records]
        self.assertFalse(summarize(records,60)['coverage'])
        records=[{**row,'role':'app'} for row in parser.records]
        self.assertFalse(summarize(records,60)['coverage'])
        records=[{**row,'start_ticks':4321 if i>2 else 1234} for i,row in enumerate(parser.records)]
        self.assertFalse(summarize(records,60)['coverage'])
        with self.assertRaises(ValueError):summarize([parser.records[1],parser.records[0]],60)


if __name__=='__main__':unittest.main()
