"""验证帧统计与 Linux stat 字段，避免基线报告误算。"""
import tempfile
import unittest
from unittest.mock import patch
import json
import sys
from contextlib import closing
from pathlib import Path

from measure_performance import percentile, read_stat, sample_tree, summarize_frames, summarize_stability, inspect_workflow_database, sample_runtime_disk, memory_trend, require_measurement_binary, parse_measurement_receipts, summarize_processes, cache_model_receipt, summarize_process_phases, queue_lifecycle_summary, instrumentation_receipt, preview_ipc_summary, offline_format_summary, live_grid_summary, preview_mode_summary, dom_cohort_summary, run as run_performance
from measure_snapshots import summarize_snapshot_metrics
from measure_performance import native_frame_summary, native_frame_trace_summary, web_cache_probe_summary, resource_uri_mode_summary
from jsc_gc import summarize_jsc_gc
from measure_performance import summarize_download_probe, image_ready_summary, transport_summary, image_visibility_summary
from inspect_process_memory import parse_rollup, parse_smaps, mapping_categories, inspect as inspect_memory, paused_webview
from measurement_preflight import inspect_frontend, PROTOCOL as PREFLIGHT_PROTOCOL
from measure_mapping_residency import summarize as summarize_mappings


class PerformanceTests(unittest.TestCase):
    def test_pidfd_snapshot_always_resumes_same_handle_even_on_body_failure(self):
        import signal
        def raw(state='S',start=1010,name='WebKitWebProbe'):
            fields=[state,'100']+['0']*20;fields[19]=str(start)
            return '101 ('+name+') '+' '.join(fields)
        for failure in (False,True):
            diagnostics={}
            with patch.object(Path,'read_text',side_effect=[raw(),raw(),raw('T'),raw('R')]), \
                    patch('inspect_process_memory.os.pidfd_open',return_value=7) as opened, \
                    patch('inspect_process_memory.signal.pidfd_send_signal') as send, \
                    patch('inspect_process_memory.os.close') as close:
                def run():
                    with paused_webview(101,1010,diagnostics):
                        if failure:raise RuntimeError('body_failed')
                if failure:
                    with self.assertRaises(RuntimeError):run()
                else:run()
                opened.assert_called_once_with(101)
                self.assertEqual(send.call_args_list,[unittest.mock.call(7,signal.SIGSTOP),unittest.mock.call(7,signal.SIGCONT)])
                close.assert_called_once_with(7)
                self.assertTrue(diagnostics['stop_observed'] and diagnostics['resume_observed'])
                self.assertGreaterEqual(diagnostics['pause_ms'],0)

    def test_pidfd_snapshot_does_not_resume_preexisting_stop_or_changed_identity(self):
        def raw(state='S',start=1010,name='WebKitWebProbe'):
            fields=[state,'100']+['0']*20;fields[19]=str(start)
            return '101 ('+name+') '+' '.join(fields)
        for values in ([raw('T')],[raw('t')],[raw(start=999)],[raw(name='other')],[raw(),raw(start=999)]):
            with patch.object(Path,'read_text',side_effect=values), \
                    patch('inspect_process_memory.os.pidfd_open',return_value=7), \
                    patch('inspect_process_memory.signal.pidfd_send_signal') as send, \
                    patch('inspect_process_memory.os.close') as close:
                with self.assertRaises(ValueError):
                    with paused_webview(101,1010,{}):self.fail('unsafe snapshot entered')
                send.assert_not_called()
                self.assertEqual(close.call_count,1 if len(values)==2 else 0)

    def test_pidfd_stop_timeout_resumes_and_does_not_read_mappings(self):
        import itertools,signal
        fields=['R','100']+['0']*20;fields[19]='1010';raw='101 (WebKitWebProbe) '+' '.join(fields)
        diagnostics={}
        with patch.object(Path,'read_text',return_value=raw), \
                patch('inspect_process_memory.os.pidfd_open',return_value=7), \
                patch('inspect_process_memory.signal.pidfd_send_signal') as send, \
                patch('inspect_process_memory.os.close'), \
                patch('inspect_process_memory.time.sleep'), \
                patch('inspect_process_memory.time.monotonic',side_effect=itertools.count(0,.01)):
            with self.assertRaisesRegex(ValueError,'stop_timeout'):
                with paused_webview(101,1010,diagnostics):self.fail('timeout entered snapshot')
            self.assertEqual(send.call_args_list[-1],unittest.mock.call(7,signal.SIGCONT))
            self.assertTrue(diagnostics['resume_observed'])

    def test_mapping_growth_requires_same_identity_coverage_and_executable_share(self):
        def record(i, executable):
            return {'atMs':i*10000,'readMs':5,'processes':[{'role':'webview','pid':1,'start_ticks':99,
                'mappings':{'groups':{'executable':{'pss_bytes':executable*i},'non_executable':{'pss_bytes':1024*1024*i}},
                            'total_pss_bytes':(executable+1024*1024)*i}}]}
        positive=[record(i,10*1024*1024) for i in range(6)]
        self.assertTrue(summarize_mappings(positive,60)['executable_signal_supported'])
        negative=[record(i,0) for i in range(6)]
        self.assertFalse(summarize_mappings(negative,60)['executable_signal_supported'])
        self.assertFalse(summarize_mappings([],60)['coverage'])
        self.assertFalse(summarize_mappings(positive[:3],60)['coverage'])
        positive[2]['processes'][0]['start_ticks']=100
        self.assertFalse(summarize_mappings(positive,60)['coverage'])

    def test_mapping_permissions_count_resident_pages_without_paths_or_addresses(self):
        a='1000-3000 r-xp 00000000 00:00 0 /private/credential\nSize: 8 kB\nRss: 4 kB\nPss: 3 kB\nAnonymous: 4 kB\nVmFlags: rd ex\n'
        b='3000-4000 rw-p 00000000 00:00 0 /secret/name\nSize: 4 kB\nRss: 4 kB\nPss: 4 kB\nAnonymous: 4 kB\nVmFlags: rd wr\n'
        result=parse_smaps(a+b)
        self.assertEqual(result['total_pss_bytes'],7168)
        self.assertEqual(result['groups']['executable']['pss_bytes'],3072)
        for private in ('credential','secret','1000','3000'):self.assertNotIn(private,json.dumps(result))
        for raw in ('', a.replace('Pss: 3 kB','Pss: -1 kB'),a.replace('Pss: 3 kB','Pss: 9 kB'),
                    a.replace('VmFlags: rd ex\n',''),a.replace('rd ex','rd'),a+'Pss: 1 kB\n',a+a,
                    a.replace('Size: 8 kB','Size: 7 kB'),a.replace('Anonymous: 4 kB','Anonymous: 5 kB')):
            self.assertIsNone(parse_smaps(raw))

    def test_mapping_changed_layout_and_missing_file_are_unknown(self):
        from unittest.mock import mock_open
        with patch.object(Path,'open',mock_open()) as opened:
            opened.return_value.read.side_effect=[b'1000-2000 r-xp 0 00:00 0',b'2000-3000 r-xp 0 00:00 0']
            self.assertIsNone(mapping_categories(Path('/proc/self/smaps')))
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);(root/'100/exe').symlink_to(binary)
            result=inspect_memory(100,binary,root,include_mappings=True)
            self.assertIsNone(result['processes'][0]['mappings'])
            self.assertTrue(result['processes'][0]['rollup_available'])

    def test_mapping_reads_only_pinned_webview_and_rejects_replacement_or_ambiguity(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);(root/'100/exe').symlink_to(binary)
            self.fake_process(root,101,100,1010)
            stat_path=root/'101/stat'
            stat_path.write_text(stat_path.read_text().replace('(child)','(WebKitWebProcess)'))
            self.fake_process(root,102,100,1020)
            with patch('inspect_process_memory.mapping_categories',return_value={'checked':True}) as read:
                result=inspect_memory(100,binary,root,include_mappings=True,mapping_identity=(101,1010))
                self.assertEqual(read.call_args.args[0],root/'101/smaps')
                self.assertEqual(read.call_count,1)
                self.assertEqual([r['pid'] for r in result['processes'] if r['mappings'] is not None],[101])
                self.assertTrue(all(r['read_ms'] >= 0 for r in result['processes']))
                read.reset_mock()
                inspect_memory(100,binary,root,include_mappings=True,mapping_identity=(101,999))
                read.assert_not_called()
                other=root/'102/stat';other.write_text(other.read_text().replace('(child)','(WebKitWebProcess)'))
                inspect_memory(100,binary,root,include_mappings=True)
                read.assert_not_called()

    def test_mapping_target_identity_is_checked_before_and_after_read(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);(root/'100/exe').symlink_to(binary)
            self.fake_process(root,101,100,1010)
            stat_path=root/'101/stat'
            stat_path.write_text(stat_path.read_text().replace('(child)','(WebKitWebProcess)'))
            original_stat=read_stat(stat_path)
            def reused(path):
                value=read_stat(path)
                return {**value,'start':9999} if path==stat_path else value
            with patch('inspect_process_memory.read_stat',side_effect=reused), \
                    patch('inspect_process_memory.mapping_categories') as read:
                result=inspect_memory(100,binary,root,include_mappings=True,mapping_identity=(101,1010))
                read.assert_not_called()
                self.assertIsNone(next(r for r in result['processes'] if r['pid']==101)['pss_bytes'])
            def replace_during_read(path,diagnostics):
                fields=stat_path.read_text().replace(str(original_stat['start']), '9999')
                stat_path.write_text(fields)
                return {'checked':True}
            with patch('inspect_process_memory.mapping_categories',side_effect=replace_during_read):
                result=inspect_memory(100,binary,root,include_mappings=True,mapping_identity=(101,1010))
                row=next(r for r in result['processes'] if r['pid']==101)
                self.assertIsNone(row['mappings'])
                self.assertFalse(row['rollup_available'])

    def test_mapping_observed_tree_avoids_rescan_but_keeps_root_identity_binding(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);(root/'100/exe').symlink_to(binary)
            tree,_=sample_tree(100,set(),root)
            with patch('inspect_process_memory.sample_tree') as scan:
                result=inspect_memory(100,binary,root,include_mappings=True,observed_tree=tree)
                scan.assert_not_called()
                self.assertTrue(result['processes'][0]['rollup_available'])
                with self.assertRaises(ValueError):
                    inspect_memory(100,binary,root,observed_tree={(100,9999):tree[(100,1000)]})

    def test_mapping_retry_is_bounded_and_never_merges_unstable_layouts(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);(root/'100/exe').symlink_to(binary)
            self.fake_process(root,101,100,1010)
            stat=root/'101/stat';stat.write_text(stat.read_text().replace('(child)','(WebKitWebProcess)'))
            for statuses in (['layout_changed','valid'],['layout_changed','layout_changed'],['invalid_fields']):
                remaining=iter(statuses)
                def read(path,diagnostics):
                    status=next(remaining);diagnostics['status']=status
                    return {'complete':True} if status=='valid' else None
                with patch('inspect_process_memory.mapping_categories',side_effect=read) as scan:
                    result=inspect_memory(100,binary,root,include_mappings=True)
                    row=next(r for r in result['processes'] if r['role']=='webview')
                    self.assertEqual(scan.call_count,len(statuses))
                    self.assertEqual(row['mappings'],{'complete':True} if statuses[-1]=='valid' else None)
                    self.assertEqual(row['mapping_diagnostics']['attempts'],len(statuses))

    def test_image_visibility_requires_actual_layout_decode_and_monotonic_receipts(self):
        import copy
        proof = {'protocol':'ANIMEWALLPAPER_IMAGE_VISIBILITY_V1', 'mode':'hidden', 'checks':1, 'images':24, 'mismatches':0}
        row = {'previewMode':'normal', 'resourceUriMode':'unique', 'imageVisibility':proof}
        trace = [{'report':row}, {'report':{**row, 'imageVisibility':{**proof, 'checks':2, 'images':48}}}]
        self.assertEqual(image_visibility_summary(trace, 'hidden')['images'], 48)
        self.assertIsNone(image_visibility_summary([{'report':{}}]))
        for change in ({'mode':'visible'}, {'checks':True}, {'checks':0}, {'checks':61}, {'images':0},
                       {'images':257}, {'mismatches':1}, {'mismatches':False}, {'protocol':'old'}, {'privateUrl':'x'}):
            invalid = copy.deepcopy(trace); invalid[0]['report']['imageVisibility'].update(change)
            with self.assertRaises(ValueError): image_visibility_summary(invalid, 'hidden')
        for change in ({'previewMode':'lease-only'}, {'resourceUriMode':'stable-offline'}, {'live':{}}, {'liveGrid':{}}, {'coverage':{}},
                       {'imageReady':{}}, {'transportProbe':{}}, {'webCacheProbe':{}}, {'interactions':[]}):
            with self.assertRaises(ValueError): image_visibility_summary([{'report':{**row, **change}}], 'hidden')
        for invalid in ([], [{'report':{}}], trace[::-1], [trace[0], trace[0]]):
            with self.assertRaises(ValueError): image_visibility_summary(invalid, 'hidden')
        with self.assertRaises(ValueError): image_visibility_summary(trace)

    def test_image_visibility_scope_and_old_artifact_reject_before_launch(self):
        for change in ({'scenario':'live'}, {'scenario':'stability-live'}, {'workflow':True}, {'preview_mode':'placeholder'},
                       {'image_ready_mode':'decode'}, {'web_cache_probe':True}, {'cache_model':'document-viewer'},
                       {'transport':'loopback'}, {'offline_preview_format':'jpeg'}, {'dom_cohort':True}, {'native_frames':True}):
            with self.assertRaises(ValueError):
                run_performance(Path('/missing'), Path('/missing'), 160, **{'scenario':'stability','image_visibility':'hidden',**change})
        with tempfile.TemporaryDirectory() as root:
            binary = Path(root)/'old'
            binary.write_bytes(b'M1_PERFORMANCE M1_STABILITY ' + PREFLIGHT_PROTOCOL.encode())
            with patch('measure_performance.inspect_frontend') as inspect:
                with self.assertRaises(ValueError): require_measurement_binary(binary, True, image_visibility='hidden')
                inspect.assert_not_called()

    def test_transport_requires_actual_monotonic_loopback_receipts(self):
        proof={'protocol':'ANIMEWALLPAPER_TRANSPORT_PROBE_V1','requests':20,'completed':19,'denied':1,'disconnected':0,'bytes':10000,'active':0}
        trace=[{'report':{'transportProbe':proof}}]
        self.assertEqual(transport_summary(trace,'loopback')['last']['completed'],19)
        self.assertEqual(transport_summary([{'report':{}}])['mode'],'custom')
        with self.assertRaises(ValueError):transport_summary(trace,'custom')
        with self.assertRaises(ValueError):transport_summary([{'report':{}}],'loopback')
        for change in ({'completed':0},{'requests':1},{'active':1},{'bytes':True},{'protocol':'old'},{'denied':-1},{'privateUrl':'unexpected'}):
            with self.assertRaises(ValueError):transport_summary([{'report':{'transportProbe':{**proof,**change}}}],'loopback')
        with self.assertRaises(ValueError):transport_summary(trace+[{'report':{'transportProbe':{**proof,'bytes':9999}}}],'loopback')

    def test_image_ready_method_requires_monotonic_same_baseline_and_actual_completion(self):
        import copy
        baseline = {'mode':'load','decodeCalls':4,'loadCalls':0,'completed':4,'failed':0,'cancelled':0,'active':0}
        trace = [{'report':{'previewMode':'normal','resourceUriMode':'unique','imageReady':{'baseline':baseline,'current':{**baseline,'loadCalls':n,'completed':4+n}}}} for n in (20,40)]
        self.assertEqual(image_ready_summary(trace,'load')['delta']['loadCalls'],40)
        self.assertIsNone(image_ready_summary([{'report':{}}]))
        for key, value in [('mode','decode'),('active',1),('loadCalls',False),('completed',0),('failed',1),('cancelled',-1),('decodeCalls',5),('privateUrl','secret')]:
            invalid = copy.deepcopy(trace);invalid[0]['report']['imageReady']['current'][key] = value
            with self.assertRaises(ValueError): image_ready_summary(invalid,'load')
        invalid=copy.deepcopy(trace);invalid[1]['report']['imageReady']['current']=invalid[0]['report']['imageReady']['baseline']
        with self.assertRaises(ValueError): image_ready_summary(invalid,'load')
        invalid=copy.deepcopy(trace);invalid[1]['report']['imageReady']['baseline']['decodeCalls'] = 5
        with self.assertRaises(ValueError): image_ready_summary(invalid,'load')
        with self.assertRaises(ValueError): image_ready_summary(trace)
        with self.assertRaises(ValueError): image_ready_summary([{'report':{}}],'load')

    def test_image_ready_scope_rejects_production_and_other_interventions_before_launch(self):
        for changes in [{'scenario':'live'},{'scenario':'stability-live'},{'workflow':True},{'preview_mode':'lease-only'},{'web_cache_probe':True},{'resource_uri_mode':'stable-offline'}]:
            options = {'scenario':'stability','image_ready_mode':'load',**changes}
            with self.assertRaises(ValueError): run_performance(Path('/missing'),Path('/missing'),160,**options)
        base={'mode':'decode','decodeCalls':0,'loadCalls':0,'completed':0,'failed':0,'cancelled':0,'active':0}
        row={'previewMode':'normal','resourceUriMode':'unique','imageReady':{'baseline':base,'current':{**base,'decodeCalls':2,'completed':2}}}
        self.assertEqual(image_ready_summary([{'report':row}],'decode')['delta']['decodeCalls'],2)
        for key,value in [('previewMode','lease-only'),('resourceUriMode','stable-offline'),('live',{}),('interactions',[{}]),('webCacheProbe',{})]:
            with self.assertRaises(ValueError): image_ready_summary([{'report':{**row,key:value}}],'decode')

    def test_download_probe_separates_success_from_observed_overlap_and_does_not_fill_sampling_gaps(self):
        import copy
        def row(t,active,reading=0,writing=0,received=0,written=0):
            return {'elapsedMs':t,'activeTasks':active,'readingTasks':reading,'writingTasks':writing,'committingTasks':0,'receivedBytes':received,'writtenBytes':written}
        probe={'variant':'sample','postIds':[1,2],'gridPostIds':[1,2,3],'acceptedTasks':2,'completedTasks':2,
               'samples':[row(0,0),row(100,2,reading=2,received=20),row(200,2,writing=2,received=100,written=60),row(300,0)]}
        result=summarize_download_probe(probe,'sample')
        self.assertEqual((result['max_active_tasks'],result['two_task_observed_interval_ms']),(2,100))
        self.assertFalse(result['sustained_competition_verified'])
        original = copy.deepcopy(probe); original['variant'] = 'original'
        self.assertEqual(summarize_download_probe(original, 'original')['two_task_observed_interval_ms'], 100)
        self.assertFalse(summarize_download_probe(original, 'original')['sustained_competition_verified'])
        with self.assertRaises(ValueError): summarize_download_probe(original, 'sample')
        bigger=copy.deepcopy(original);bigger['samples'][1]['receivedBytes']=17*1024*1024
        self.assertTrue(summarize_download_probe(bigger,'original')['valid'])
        bigger['variant']='sample'
        with self.assertRaises(ValueError):summarize_download_probe(bigger,'sample')
        bigger['variant']='original';bigger['samples'][1]['receivedBytes']=32*1024*1024+1
        with self.assertRaises(ValueError):summarize_download_probe(bigger,'original')
        sparse=copy.deepcopy(probe);sparse['samples'][2]['elapsedMs']=900;sparse['samples'][3]['elapsedMs']=1000
        self.assertEqual(summarize_download_probe(sparse,'sample')['two_task_observed_interval_ms'],0)
        sequential=copy.deepcopy(probe)
        for item in sequential['samples'][1:3]: item['activeTasks']=1;item['readingTasks']=min(item['readingTasks'],1);item['writingTasks']=min(item['writingTasks'],1)
        self.assertEqual(summarize_download_probe(sequential,'sample')['two_task_samples'],0)
        for bad in [None,{},dict(probe,postIds=[1,1]),dict(probe,postIds=[{},2]),dict(probe,completedTasks=1),dict(probe,acceptedTasks=True),dict(probe,samples=probe['samples']*200)]:
            with self.assertRaises(ValueError): summarize_download_probe(bad,'sample')
        for key,value in [('elapsedMs',float('nan')),('elapsedMs',-1),('writtenBytes',101),('activeTasks',3),('readingTasks',True)]:
            bad=copy.deepcopy(probe);bad['samples'][2][key]=value
            with self.assertRaises(ValueError): summarize_download_probe(bad,'sample')
        with self.assertRaises(ValueError): summarize_download_probe(probe,'preview')
        with self.assertRaises(ValueError): run_performance(Path('/missing'),Path('/missing'),160,download_variant='sample')
        with self.assertRaises(ValueError): run_performance(Path('/missing'),Path('/missing'),160,original_file_selection='smallest')
        with self.assertRaises(ValueError): run_performance(Path('/missing'),Path('/missing'),160,scenario='live',download_variant='original',original_file_selection='unexpected')
        with self.assertRaises(ValueError): run_performance(Path('/missing'),Path('/missing'),160,original_format='png')

    def test_invalid_backend_is_rejected_before_touching_binary_or_desktop(self):
        with self.assertRaises(ValueError):
            run_performance(Path('/missing'), Path('/missing'), 160, gdk_backend='x11,wayland')

    def test_jsc_log_spans_lines_but_never_assigns_truncated_records_or_exposes_addresses(self):
        import json
        raw='[GC<0xa>: START M 8192kb => FullCollection, x\n[GC<0xa>: M x]\n=> 4096kb, p=2ms (max 2), cycle 3ms END]\nGC END!\n'
        raw+='[GC<0xa>: START C 9000kb => EdenCollection, x => 5000kb, p=1ms (max 2), cycle 2ms END]\n'
        raw+='[GC<0xa>: START M 8000kb => FullCollection, incomplete'
        result=summarize_jsc_gc(raw)
        self.assertEqual((result['complete_records'],result['incomplete_records']),(2,1))
        self.assertEqual(result['groups'][0]['full_collections'],1)
        self.assertEqual(result['groups'][0]['last_post_collection_estimate_bytes'],5000*1024)
        self.assertNotIn('0x',json.dumps(result))
        self.assertFalse(result['complete'])
        self.assertIsNone(summarize_jsc_gc('no GC receipt')['format_observed'])
        with self.assertRaises(ValueError):summarize_jsc_gc('x'*(8*1024*1024+1))

    def test_gc_multiple_heap_end_cannot_be_assigned_to_truncated_other_heap(self):
        raw='[GC<0xa>: START M 8192kb => FullCollection, incomplete\n'
        raw+='[GC<0xb>: START M 9000kb => EdenCollection, x\n'
        raw+='=> 4096kb, p=2ms (max 2), cycle 3ms END]\n'
        result=summarize_jsc_gc(raw)
        self.assertEqual(result['complete_records'],0)
        self.assertEqual(result['incomplete_records'],2)
        self.assertEqual(result['groups'],[])
        self.assertIsNone(result['format_observed'])

    def test_web_cache_probe_needs_valid_timing_and_same_processes_and_keeps_missing_pss_unknown(self):
        import copy
        report={'timeOriginMs':1000,'webCacheProbe':{'callAccepted':True,'callStartedMs':60000,'callReturnedMs':60010,'observationEndedMs':120010}}
        samples=[{'utc_epoch_ms':1000+time,'pss_sum_bytes':pss,'process_samples':[{'pid':1,'start_ticks':2}]} for time,pss in [(50000,200),(59000,200),(100000,150),(119000,150)]]
        self.assertEqual(web_cache_probe_summary(report,samples,True)['delta_bytes'],-50)
        import copy
        control=copy.deepcopy(report)
        control['webCacheProbe'].update(callAccepted=False,idleControl=True)
        result=web_cache_probe_summary(control,samples,True,True)
        self.assertFalse(result['call_accepted'])
        self.assertTrue(result['idle_control'])
        self.assertIn('未调用清缓存',result['scope'])
        with self.assertRaises(ValueError):web_cache_probe_summary(control,samples,True)
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,web_cache_idle_control=True)
        with self.assertRaises(ValueError):web_cache_probe_summary(report,samples)
        self.assertIsNone(web_cache_probe_summary({},samples))
        for key,value in [('callAccepted',False),('callReturnedMs',float('nan')),('observationEndedMs',60020),('callStartedMs',-1)]:
            invalid=copy.deepcopy(report);invalid['webCacheProbe'][key]=value
            with self.assertRaises(ValueError):web_cache_probe_summary(invalid,samples,True)
        missing=copy.deepcopy(samples);missing[-1]['pss_sum_bytes']=None
        self.assertIsNone(web_cache_probe_summary(report,missing,True)['delta_bytes'])
        changed=copy.deepcopy(samples);changed[-1]['process_samples'][0]['start_ticks']=3
        self.assertFalse(web_cache_probe_summary(report,changed,True)['same_process_identities'])
        self.assertIsNone(web_cache_probe_summary(report,changed,True)['delta_bytes'])
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='stability-live',web_cache_probe=True)

    def test_cache_clear_completion_is_not_inferred_from_an_accepted_call(self):
        import copy
        report={'timeOriginMs':1000,'webCacheProbe':{'callAccepted':True,'callStartedMs':60000,'callReturnedMs':60010,'observationEndedMs':120010}}
        self.assertFalse(web_cache_probe_summary(report,[],True)['clear_completion_confirmed'])
        report['webCacheProbe'].update(clearCompletionConfirmed=True,clearMethod='website-data-manager-memory-disk')
        summary=web_cache_probe_summary(report,[],True)
        self.assertTrue(summary['clear_completion_confirmed'])
        self.assertEqual(summary['call_duration_ms'],10)
        self.assertIsNone(summary['delta_bytes'])
        for changes in ({'clearCompletionConfirmed':False},{'clearCompletionConfirmed':1},{'clearMethod':'clear-cache'},
                        {'idleControl':True,'callAccepted':False},{'clearCompletionConfirmed':None}):
            invalid=copy.deepcopy(report);invalid['webCacheProbe'].update(changes)
            with self.assertRaises(ValueError):web_cache_probe_summary(invalid,[],True,changes.get('idleControl',False))
        control=copy.deepcopy(report)
        control['webCacheProbe'].update(idleControl=True,callAccepted=False,clearCompletionConfirmed=False)
        del control['webCacheProbe']['clearMethod']
        self.assertFalse(web_cache_probe_summary(control,[],True,True)['clear_completion_confirmed'])
        missing=copy.deepcopy(report);del missing['webCacheProbe']['clearCompletionConfirmed']
        with self.assertRaises(ValueError):web_cache_probe_summary(missing,[],True)
        missing=copy.deepcopy(report);del missing['webCacheProbe']['clearMethod']
        with self.assertRaises(ValueError):web_cache_probe_summary(missing,[],True)

    def test_native_presentation_missing_is_unknown_and_snapshot_is_not_full_trace(self):
        import copy
        trace=self.checkpoints()
        self.assertIsNone(native_frame_summary(trace))
        with self.assertRaises(ValueError):native_frame_summary(trace,True)
        for item in trace:item['report']['nativeFrames']={'currentCounter':7,'historyStart':0,'frames':[
            {'counter':7,'complete':False,'frameTimeUs':100,'presentationTimeUs':None,'refreshIntervalUs':None}]}
        self.assertIsNone(native_frame_summary(trace,True)['presentation_available'])
        for item in trace:item['report']['nativeFrames']['frames'][0]['complete']=True
        self.assertFalse(native_frame_summary(trace,True)['presentation_available'])
        trace[1]['report']['nativeFrames']['frames'][0]['presentationTimeUs']=120
        self.assertEqual(native_frame_summary(trace,True)['records_with_presentation_time'],1)
        with self.assertRaises(ValueError):native_frame_summary(trace)
        for key,value in [('counter',8),('complete',0),('presentationTimeUs',0),('refreshIntervalUs',False),('frameTimeUs',-1)]:
            invalid=copy.deepcopy(trace);invalid[1]['report']['nativeFrames']['frames'][0][key]=value
            with self.assertRaises(ValueError):native_frame_summary(invalid,True)
        invalid=copy.deepcopy(trace);invalid[1]['report']['nativeFrames']['frames']*=257
        with self.assertRaises(ValueError):native_frame_summary(invalid,True)
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='offline',native_frames=True)

    def test_resource_uri_receipt_requires_offline_stable_images_and_keeps_old_unique_unknown(self):
        import copy
        trace=self.checkpoints()
        self.assertFalse(resource_uri_mode_summary(trace)['verified'])
        with self.assertRaises(ValueError):resource_uri_mode_summary(trace,'stable-offline')
        for item in trace:item['report'].update(resourceUriMode='stable-offline',stableUriImagesVerified=True)
        self.assertTrue(resource_uri_mode_summary(trace,'stable-offline')['verified'])
        with self.assertRaises(ValueError):resource_uri_mode_summary(trace)
        for key,value in [('resourceUriMode','unique'),('stableUriImagesVerified',False),('stableUriImagesVerified',1)]:
            invalid=copy.deepcopy(trace);invalid[0]['report'][key]=value
            with self.assertRaises(ValueError):resource_uri_mode_summary(invalid,'stable-offline')
        for changes in [{'scenario':'stability-live'},{'workflow':True},{'web_cache_probe':True},{'preview_mode':'lease-only'}]:
            options={'scenario':'stability','resource_uri_mode':'stable-offline',**changes}
            with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,**options)

    def test_native_trace_keeps_missing_unknown_and_never_joins_gaps_or_segments(self):
        import copy
        frame=lambda counter,time,present: {'counter':counter,'complete':True,'frameTimeUs':time,
                                          'presentationTimeUs':present,'refreshIntervalUs':10000}
        trace=[{'report':{'nativeFrameTrace':{'startCounter':1,'endCounter':4,'truncated':False,
                'frames':[frame(1,10000,12000),frame(2,20000,22000),frame(4,40000,None)]}}},
               {'report':{'nativeFrameTrace':{'startCounter':6,'endCounter':6,'truncated':False,
                'frames':[frame(6,60000,62000)]}}}]
        result=native_frame_trace_summary(trace,True)
        self.assertEqual(result['missing_records'],1)
        self.assertEqual(result['presented_records'],3)
        self.assertEqual(result['delay_p95_ms'],2)
        self.assertEqual(result['consecutive_interval_count'],1)
        self.assertEqual(result['interval_p99_ms'],10)
        with self.assertRaises(ValueError):native_frame_trace_summary(trace)
        with self.assertRaises(ValueError):native_frame_trace_summary([{'report':{}}],True)
        for changes in ({'truncated':True},{'startCounter':0},{'endCounter':False},{'endCounter':0}):
            invalid=copy.deepcopy(trace);invalid[1]['report']['nativeFrameTrace'].update(changes)
            with self.assertRaises(ValueError):native_frame_trace_summary(invalid,True)
        invalid=copy.deepcopy(trace);invalid[0]['report']['nativeFrameTrace']['frames']*=2
        with self.assertRaises(ValueError):native_frame_trace_summary(invalid,True)
        for row in trace:
            for entry in row['report']['nativeFrameTrace']['frames']:entry['presentationTimeUs']=None
        result=native_frame_trace_summary(trace,True)
        self.assertFalse(result['presentation_available'])
        self.assertIsNone(result['delay_p95_ms'])
        self.assertIsNone(result['interval_p99_ms'])
        empty=[{'report':{'nativeFrameTrace':{'startCounter':6,'endCounter':5,'truncated':False,'frames':[]}}}]
        self.assertIsNone(native_frame_trace_summary(empty,True)['presentation_available'])

    def test_detached_dom_cohort_keeps_uncollected_unknown_and_rejects_resurrection_or_missing_scope(self):
        import copy
        trace=self.checkpoints()
        self.assertIsNone(dom_cohort_summary(trace))
        with self.assertRaises(ValueError):dom_cohort_summary(trace,True)
        for index,item in enumerate(trace):item['report']['domCohort']={'supported':True,'observed':256,'alive':256-index*128,'connected':0}
        self.assertEqual(dom_cohort_summary(trace,True)['last']['alive'],128)
        with self.assertRaises(ValueError):dom_cohort_summary(trace)
        for key,value in [('supported',False),('observed',255),('alive',257),('connected',129),('alive',False)]:
            invalid=copy.deepcopy(trace);invalid[1]['report']['domCohort'][key]=value
            with self.assertRaises(ValueError):dom_cohort_summary(invalid,True)
        invalid=copy.deepcopy(trace);invalid[0]['report']['domCohort']['alive']=0
        with self.assertRaises(ValueError):dom_cohort_summary(invalid,True)
        for item in trace:item['report']['domCohort']={'supported':False,'observed':0,'alive':None,'connected':None}
        self.assertFalse(dom_cohort_summary(trace,True)['supported'])
        trace[1]['report']['domCohort']['alive']=0
        with self.assertRaises(ValueError):dom_cohort_summary(trace,True)
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='offline',dom_cohort=True)

    def test_image_cohort_requires_independent_receipts_and_safe_scope(self):
        import copy
        trace=self.checkpoints()
        for item in trace:item['report']['domCohort']={'supported':True,'observed':256,'alive':0,'connected':0}
        with self.assertRaises(ValueError):dom_cohort_summary(trace,True,'imageCohort')
        for item in trace:item['report']['imageCohort']={'supported':True,'observed':256,'alive':200,'connected':0}
        self.assertEqual(dom_cohort_summary(trace,True,'imageCohort')['last']['alive'],200)
        self.assertEqual(dom_cohort_summary(trace,True)['last']['alive'],0)
        with self.assertRaises(ValueError):dom_cohort_summary(trace,False,'imageCohort')
        invalid=copy.deepcopy(trace);invalid[-1]['report']['imageCohort']['alive']=257
        with self.assertRaises(ValueError):dom_cohort_summary(invalid,True,'imageCohort')
        for kwargs in [{'dom_cohort':False},{'dom_cohort':True,'scenario':'stability-live'},
                       {'dom_cohort':True,'workflow':True},{'dom_cohort':True,'preview_mode':'lease-only'},
                       {'dom_cohort':True,'web_cache_probe':True}]:
            with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,image_cohort=True,**{'scenario':'stability',**kwargs})

    def test_disabled_previews_require_same_baseline_zero_activity_and_explicit_scope(self):
        import copy
        trace=self.lifecycle()
        self.assertIsNone(preview_mode_summary(trace,'normal'))
        with self.assertRaises(ValueError):preview_mode_summary(trace,'placeholder')
        baseline=dict(ipcAcquireRequests=12,ipcReleaseRequests=12,ipcPriorityRequests=0,offlineSvgReads=8,offlineJpegReads=0)
        for item in trace:
            item['report'].update(previewMode='placeholder',previewDisabledBaseline=baseline,maxDecoded=0)
            item['report']['resourceStats'].update(baseline,activeLeases=0,readSlotsInUse=0)
        result=summarize_stability(trace,[],60,160,preview_mode='placeholder')
        self.assertEqual(result['preview_mode']['post_disable_preview_requests'],0)
        self.assertIsNone(result['offline_format'])
        with self.assertRaises(ValueError):preview_mode_summary(trace,'normal')
        for key,value in [('ipcAcquireRequests',13),('activeLeases',1),('offlineSvgReads',9),('readSlotsInUse',False)]:
            invalid=copy.deepcopy(trace);invalid[1]['report']['resourceStats'][key]=value
            with self.assertRaises(ValueError):preview_mode_summary(invalid,'placeholder')
        for key,value in [('maxDecoded',1),('previewMode','normal'),('previewDisabledBaseline',None),('live',{})]:
            invalid=copy.deepcopy(trace);invalid[1]['report'][key]=value
            with self.assertRaises(ValueError):preview_mode_summary(invalid,'placeholder')
        for scenario in ('offline','live','stability-live','stability-live-grid'):
            with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario=scenario,preview_mode='placeholder')
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='stability',workflow=True,preview_mode='placeholder')

    def test_lease_only_requires_ipc_activity_without_any_image_reads(self):
        import copy
        trace=self.lifecycle()
        baseline=dict(ipcAcquireRequests=12,ipcReleaseRequests=12,ipcPriorityRequests=0,offlineSvgReads=8,offlineJpegReads=0)
        for index,item in enumerate(trace):
            item['report'].update(previewMode='lease-only',previewDisabledBaseline=baseline,maxDecoded=0,maxMounted=28)
            item['report']['resourceStats'].update(baseline,activeLeases=28,readSlotsInUse=0,
                ipcAcquireRequests=100+index*100,ipcReleaseRequests=72+index*100)
        result=summarize_stability(trace,[],60,160,preview_mode='lease-only')
        self.assertEqual(result['preview_mode']['observed_acquire_requests'],188)
        for key,value in [('offlineSvgReads',9),('offlineJpegReads',1),('activeLeases',29),('activeLeases',0),('ipcAcquireRequests',12)]:
            invalid=copy.deepcopy(trace);invalid[1]['report']['resourceStats'][key]=value
            with self.assertRaises(ValueError):preview_mode_summary(invalid,'lease-only')
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='stability-live',preview_mode='lease-only')

    def test_live_grid_identities_require_same_bounded_dataset_and_complete_monotonic_decode(self):
        import copy
        trace=self.checkpoints()
        for index,item in enumerate(trace):
            item['report']['liveGrid']={'posts':300,'pagesRead':13,'connection':'api','preparationMs':1000,
                'decodeObservation':'decode-ready-and-dom','postIds':list(range(1,301)),'decodedPostIds':list(range(1,151 if index==0 else 301))}
        self.assertEqual(live_grid_summary(trace,True)['posts'],300)
        summary=summarize_stability(trace,[],60,160,offline_preview_format=None,live_grid=True)
        self.assertEqual(len(summary['live_grid']['decodedPostIds']),300)
        with self.assertRaises(ValueError):live_grid_summary(trace,False)
        for key,value in [('postIds',[1]*300),('postIds',list(range(1,300))+[False]),
                          ('decodedPostIds',list(range(1,300))),('decodedPostIds',list(range(2,302))),
                          ('preparationMs',float('nan')),('pagesRead',12),('connection','webpage'),('posts',True)]:
            invalid=copy.deepcopy(trace);invalid[1]['report']['liveGrid'][key]=value
            with self.assertRaises(ValueError):live_grid_summary(invalid,True)
        invalid=copy.deepcopy(trace);invalid[0]['report']['liveGrid']['decodedPostIds']=[1,2,3]
        invalid[1]['report']['liveGrid']['decodedPostIds']=[1,2]
        with self.assertRaises(ValueError):live_grid_summary(invalid,True)
        invalid=copy.deepcopy(trace);invalid[1]['report']['liveGrid']['preparationMs']=1001
        with self.assertRaises(ValueError):live_grid_summary(invalid,True)
        with self.assertRaises(ValueError):live_grid_summary(self.checkpoints(),True)
        with self.assertRaises(ValueError):run_performance(Path('/missing'),Path('/missing'),160,scenario='stability-live-grid',workflow=True)

    def test_jpeg_summary_and_live_scope_rejection_are_checked_before_process_launch(self):
        trace=self.checkpoints()
        for index,item in enumerate(trace):
            item['report']['resourceStats']={'offlineSvgReads':0,'offlineJpegReads':index+1}
        summary=summarize_stability(trace,[],60,160,offline_preview_format='jpeg')
        self.assertEqual(summary['offline_format']['actual'],'jpeg')
        self.assertIsNone(summarize_stability(trace,[],60,160,offline_preview_format=None)['offline_format'])
        for scenario in ('offline','live','stability-live'):
            with self.assertRaisesRegex(ValueError,'仅用于离线'):
                run_performance(Path('/missing'),Path('/missing'),160,scenario=scenario,offline_preview_format='jpeg')

    def test_offline_format_requires_actual_reads_and_preserves_old_unknown(self):
        trace=self.lifecycle()
        self.assertIsNone(offline_format_summary(trace,'svg')['actual'])
        self.assertIsNone(offline_format_summary(trace,None))
        with self.assertRaises(ValueError): offline_format_summary(trace,'jpeg')
        for index,item in enumerate(trace):
            item['report']['resourceStats'].update(offlineSvgReads=0,offlineJpegReads=index+1)
        self.assertEqual(offline_format_summary(trace,'jpeg')['actual'],'jpeg')
        for key,value in [('offlineSvgReads',1),('offlineJpegReads',False),('offlineJpegReads',0),('offlineJpegReads',None)]:
            original=trace[1]['report']['resourceStats'][key]
            trace[1]['report']['resourceStats'][key]=value
            with self.assertRaises(ValueError): offline_format_summary(trace,'jpeg')
            trace[1]['report']['resourceStats'][key]=original
        with self.assertRaises(ValueError): offline_format_summary(trace,'svg')
        for value in (False, [], ''):
            invalid=self.lifecycle();invalid[0]['report']['resourceStats']=value
            with self.assertRaises(ValueError): offline_format_summary(invalid,'svg')

    def test_preview_ipc_counters_preserve_old_unknown_and_reject_reset_partial_or_false_values(self):
        trace=self.lifecycle()
        self.assertIsNone(preview_ipc_summary(trace)['ipcAcquireRequests']['observed_delta'])
        for index,checkpoint in enumerate(trace):checkpoint['report']['resourceStats']['ipcAcquireRequests']=100+index*10
        result=preview_ipc_summary(trace)['ipcAcquireRequests']
        self.assertEqual(result,{'first_checkpoint':100,'last_checkpoint':110,'observed_delta':10})
        for value in (None,False,-1,99,2**64):
            trace[1]['report']['resourceStats']['ipcAcquireRequests']=value
            with self.assertRaises(ValueError):preview_ipc_summary(trace)

    def test_memory_categories_parse_only_fixed_values_without_paths_or_unknown_zero(self):
        result=parse_rollup('123-456 rw-p /private/credential\nPss: 100 kB\nPss_Anon: 80 kB\nPss_File: 20 kB\nPss_Shmem: 0 kB\nOther: 99 kB\n')
        self.assertEqual(result['pss_bytes'],102400)
        self.assertEqual(result['pss_anon_bytes'],81920)
        self.assertEqual(result['pss_shmem_bytes'],0)
        self.assertIsNone(result['anonymous_bytes'])
        self.assertNotIn('Other',result)
        self.assertNotIn('/private/credential',str(result))

    def test_memory_categories_do_not_accept_duplicates_negative_wrong_units_or_oversized_input(self):
        for raw in ('Pss: -1 kB','Pss: 1 MB','Pss: 1 kB\nPss: 2 kB',
                    'Pss: 9999999999999999999999 kB','Pss: 1 kB\n'+'x'*32768):
            self.assertIsNone(parse_rollup(raw)['pss_bytes'])

    def test_memory_inspection_binds_binary_and_keeps_only_its_tree_and_missing_values(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'measured-release';binary.write_text('fixed')
            self.fake_process(root,100,1,1000);self.fake_process(root,101,100,1010)
            self.fake_process(root,102,1,1020)
            (root/'100/exe').symlink_to(binary)
            (root/'101/smaps_rollup').unlink()
            result=inspect_memory(100,binary,root)
            self.assertEqual({row['pid'] for row in result['processes']},{100,101})
            child=next(row for row in result['processes'] if row['pid']==101)
            self.assertFalse(child['rollup_available'])
            self.assertIsNone(child['pss_anon_bytes'])
            other=root/'other';other.write_text('other')
            with self.assertRaises(ValueError):inspect_memory(100,other,root)

    def lifecycle(self):
        trace=self.checkpoints()
        for checkpoint in trace:
            start=checkpoint['report']['phases'][0]['timestampsMs'][0]
            checkpoint['report']['instrumentation']='full'
            checkpoint['report']['queueSamples']=[
                {'point':'scroll','timestampMs':start,'tasks':5,'waiting':1,'running':4,
                 'ready':0,'cancelledRunning':1,'frameScheduled':False},
                {'point':'settled','timestampMs':start+30000,'tasks':0,'waiting':0,'running':0,
                 'ready':0,'cancelledRunning':0,'frameScheduled':False}]
            checkpoint['report']['resourceStats']={'readSlotsInUse':0,'networkActive':0}
        return trace

    def test_queue_lifecycle_separates_cancelled_running_and_old_unknown(self):
        result=queue_lifecycle_summary(self.lifecycle())
        self.assertEqual(result['settled_checkpoints'],2)
        self.assertEqual(result['sampled_queue_peaks']['cancelledRunning'],1)
        self.assertEqual(result['checkpoint_read_peaks']['readSlotsInUse'],0)
        self.assertIsNone(result['checkpoint_read_peaks']['sharedReadsActive'])
        old=queue_lifecycle_summary(self.checkpoints())
        self.assertEqual(old['unmeasured_checkpoints'],2)
        self.assertIsNone(old['sampled_queue_peaks']['tasks'])
        self.assertIsNone(old['ipc_callbacks']['settled_peak'])
        trace=self.lifecycle()
        for checkpoint in trace:
            checkpoint['report']['queueSamples'][0]['ipcCallbacks']=8
            checkpoint['report']['queueSamples'][-1]['ipcCallbacks']=0
        result=queue_lifecycle_summary(trace)
        self.assertEqual(result['ipc_callbacks']['sampled_peak'],8)
        self.assertEqual(result['ipc_callbacks']['settled_peak'],0)

    def test_queue_lifecycle_rejects_partition_cancelled_counts_non_idle_and_untrusted_fields(self):
        import copy
        valid=self.lifecycle()
        for key,value in (('tasks',257),('tasks',False),('tasks',4),('running',5),
                          ('cancelledRunning',5),('frameScheduled',True),('timestampMs',-1),
                          ('timestampMs',float('nan')),('resource','private-url')):
            trace=copy.deepcopy(valid);trace[0]['report']['queueSamples'][0][key]=value
            with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        trace=copy.deepcopy(valid);trace[0]['report']['queueSamples'][-1]['point']='scroll'
        with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        trace=copy.deepcopy(valid);trace[0]['report']['queueSamples'].reverse()
        with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        trace=copy.deepcopy(valid);trace[0]['report']['queueSamples']*=33
        with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        trace=copy.deepcopy(valid);trace[0]['report']['queueSamples']=None
        with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        for value in (True,-1,33):
            trace=copy.deepcopy(valid);trace[0]['report']['resourceStats']['readSlotsInUse']=value
            with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        for value in ([],False,'private-body'):
            trace=copy.deepcopy(valid);trace[0]['report']['resourceStats']=value
            with self.assertRaises(ValueError):queue_lifecycle_summary(trace)
        for value in (False,-1,65537):
            trace=copy.deepcopy(valid);trace[0]['report']['queueSamples'][0]['ipcCallbacks']=value
            with self.assertRaises(ValueError):queue_lifecycle_summary(trace)

    def test_instrumentation_modes_require_matching_receipts_and_cannot_change_midrun(self):
        self.assertIsNone(instrumentation_receipt(None))
        self.assertEqual(instrumentation_receipt('light','light'),'light')
        for value in (None,True,'full','unknown'):
            with self.assertRaises(ValueError):instrumentation_receipt(value,'light')
        trace=self.lifecycle()
        self.assertEqual(summarize_stability(trace,[],60,160)['instrumentation'],'full')
        trace[1]['report']['instrumentation']='light'
        with self.assertRaises(ValueError):summarize_stability(trace,[],60,160)

    def test_process_phase_trends_exclude_startup_and_do_not_merge_reused_pid(self):
        trace=self.checkpoints()
        def row(time,start,value):
            return {'utc_epoch_ms':time,'process_samples':[{'pid':10,'start_ticks':start,'role':'webview',
                    'pss_bytes':value,'cpu_percent_one_core':None}]}
        rows=[row(100000,1,999999),row(100150,1,100),row(130001,1,None),row(160001,2,200)]
        result=summarize_process_phases(trace,rows)
        self.assertEqual(len(result['processes']),2)
        first,second=result['processes']
        self.assertEqual(first['segments'][0]['pss_median_bytes'],100)
        self.assertEqual(first['segments'][0]['missing_pss_samples'],1)
        self.assertEqual(first['absent_segments'],1)
        self.assertEqual(second['segments'][0]['pss_median_bytes'],200)
        self.assertIsNone(first['pss_trends']['whole']['slope_bytes_per_minute'])
        self.assertEqual(summarize_process_phases(trace,[])['processes'],[])

    def test_native_cache_model_cannot_be_assumed_from_requested_option(self):
        self.assertIsNone(cache_model_receipt(None))
        receipt={'requested':'document-browser','actual':'document-browser'}
        self.assertEqual(cache_model_receipt(receipt,'document-browser'),receipt)
        for value in (None,[],{'requested':'document-browser','actual':'web-browser'},
                      {'requested':'default','actual':'document-browser'},
                      {**receipt,'url':'https://example.invalid/private'}):
            with self.assertRaises(ValueError):cache_model_receipt(value,'document-browser')
        trace=self.checkpoints()
        for checkpoint in trace:checkpoint['report']['cacheModel']=receipt
        self.assertEqual(summarize_stability(trace,[],60,160,cache_model='document-browser')['cache_model'],receipt)
        trace[1]['report']['cacheModel']=None
        with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,cache_model='document-browser')

    def test_process_summary_separates_reused_pid_and_preserves_unavailable_pss(self):
        def process(start,pss):
            return {'pid':10,'start_ticks':start,'role':'webview','rss_bytes':200,'pss_bytes':pss,'cpu_percent_one_core':None}
        rows=[{'utc_epoch_ms':0,'process_samples':[process(1,100)]},
              {'utc_epoch_ms':60000,'process_samples':[process(1,150)]},
              {'utc_epoch_ms':120000,'process_samples':[process(2,None)]},
              {'utc_epoch_ms':180000,'process_samples':None}]
        result=summarize_processes(rows)
        self.assertEqual(len(result['processes']),2)
        self.assertEqual(result['processes'][0]['pss_delta_bytes'],50)
        self.assertIsNone(result['processes'][1]['peak_pss_bytes'])
        self.assertEqual(result['processes'][1]['missing_pss_samples'],1)
        self.assertEqual(result['missing_detail_samples'],1)
        self.assertEqual(summarize_processes([{'utc_epoch_ms':0}])['missing_detail_samples'],1)

    def test_partial_tree_keeps_readable_process_pss_and_only_fixed_roles(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory)
            self.fake_process(root,100,1,1000);self.fake_process(root,101,100,1010)
            path=root/'101/stat';path.write_text(path.read_text().replace('(child)','(WebKitWebProces)'))
            (root/'101/smaps_rollup').unlink()
            tree,total=sample_tree(100,set(),root)
            self.assertIsNone(total)
            self.assertEqual(tree[(100,1000)]['role'],'app')
            self.assertEqual(tree[(100,1000)]['pss_bytes'],123*1024)
            self.assertEqual(tree[(101,1010)]['role'],'webview')
            self.assertIsNone(tree[(101,1010)]['pss_bytes'])

    def test_segment_gaps_include_actions_without_treating_them_as_scrolling_frames(self):
        rows=self.workflow()
        summary=summarize_stability(rows,[],60,160,True)
        gap=summary['between_segments']['gaps'][0]
        first=rows[0]['report']
        duration=sum(item['finishedMs']-item['startedMs'] for item in first['interactions'])
        total=rows[1]['report']['phases'][0]['timestampsMs'][0]-first['phases'][0]['timestampsMs'][-1]
        self.assertEqual(gap['recorded_action_ms'],duration)
        self.assertEqual(gap['total_ms'],total)
        self.assertEqual(gap['outside_recorded_actions_ms'],total-duration)
        self.assertEqual(summary['between_segments']['count'],1)
        self.assertEqual(summary['segments'][0]['max_ms'],29984)

    def test_truncated_or_invalid_receipts_do_not_discard_valid_samples(self):
        import json
        report={"passed":False,"stage":"initial-grid-preview-failed","phases":[]}
        rows=["unrelated output",'M1_STABILITY {"index":',
              'M1_PERFORMANCE []','M1_PERFORMANCE {"passed":true,"stage":"complete","phases":[{}]}',
              'M1_PERFORMANCE '+json.dumps(report),
              'M1_STABILITY '+json.dumps({"index":1,"report":report})]
        reports,checkpoints,invalid=parse_measurement_receipts(rows)
        self.assertEqual(invalid,3)
        self.assertEqual(reports,[report])
        self.assertEqual(checkpoints,[{"index":1,"report":report}])
        for frames in ([1,1],[1,float('nan')],[True,2]):
            value={**report,"phases":[{"name":"segment-1","timestampsMs":frames}]}
            self.assertEqual(parse_measurement_receipts(['M1_PERFORMANCE '+json.dumps(value)])[2],1)

    @patch('measure_performance.inspect_frontend', return_value={'bridge':True,'domCohort':True,'imageReady':True})
    def test_ordinary_or_incomplete_measurement_binary_is_rejected_before_launch(self, inspect):
        with tempfile.TemporaryDirectory() as directory:
            binary=Path(directory)/'release'
            for content in (b'',b'ordinary-release',b'M1_STABILITY '):
                binary.write_bytes(content)
                with self.assertRaises(ValueError):require_measurement_binary(binary,False)
            inspect.assert_not_called()
            binary.write_bytes(b'M1_PERFORMANCE '+PREFLIGHT_PROTOCOL.encode())
            require_measurement_binary(binary,False)
            with self.assertRaises(ValueError):require_measurement_binary(binary,True)
            binary.write_bytes(b'M1_PERFORMANCE \0M1_STABILITY '+PREFLIGHT_PROTOCOL.encode())
            require_measurement_binary(binary,True)
            inspect.return_value['domCohort']=False
            with self.assertRaises(ValueError):require_measurement_binary(binary,True,dom_cohort=True)
            inspect.return_value['domCohort']=True
            with self.assertRaises(ValueError):require_measurement_binary(binary,True,native_frames=True)
            with self.assertRaises(ValueError):require_measurement_binary(binary,True,web_cache_probe=True)
            binary.write_bytes(binary.read_bytes()+b'__ANIMEWALLPAPER_DOM_COHORT__ read_native_frame_history measurement_native_frame_trace')
            require_measurement_binary(binary,True,dom_cohort=True,native_frames=True)
            with self.assertRaises(ValueError):require_measurement_binary(binary,True,dom_cohort=True,image_cohort=True)
            binary.write_bytes(binary.read_bytes()+b' ANIMEWALLPAPER_IMAGE_COHORT_V1')
            require_measurement_binary(binary,True,dom_cohort=True,image_cohort=True)
            binary.write_bytes(binary.read_bytes()+b' clear_measurement_web_cache')
            require_measurement_binary(binary,True,web_cache_probe=True)
            inspect.return_value['bridge']=False
            with self.assertRaises(ValueError):require_measurement_binary(binary,False)

    def test_frontend_preflight_is_bounded_and_does_not_create_runtime(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'probe';sentinel=root/'runtime'
            def fixture(body):
                binary.write_text('#!'+sys.executable+'\n# '+PREFLIGHT_PROTOCOL+'\n'+body)
                binary.chmod(0o700)
            receipt={'protocol':PREFLIGHT_PROTOCOL,'frontend':{'bridge':True,'domCohort':True,'imageReady':True},'error':None}
            fixture('print('+repr(json.dumps(receipt))+')')
            self.assertTrue(inspect_frontend(binary)['bridge'])
            cases=['not-json','{"protocol":"wrong","protocol":"'+PREFLIGHT_PROTOCOL+'"}',json.dumps({**receipt,'error':'asset_budget'}),json.dumps({**receipt,'frontend':{'bridge':1,'domCohort':True,'imageReady':True}}),json.dumps({**receipt,'extra':True})]
            for content in cases:
                fixture('print('+repr(content)+')')
                with self.assertRaises(ValueError):inspect_frontend(binary)
            for body in ["print('x'*9000)","import time; time.sleep(5)","import sys; sys.exit(2)","import sys; print('diagnostic',file=sys.stderr)"]:
                fixture(body)
                with self.assertRaises(ValueError):inspect_frontend(binary,timeout=0.2)
            self.assertFalse(sentinel.exists())

    def test_preflight_does_not_execute_unknown_or_replaced_path(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'probe';replacement=root/'replacement';sentinel=root/'executed'
            binary.write_text('#!'+sys.executable+'\nopen('+repr(str(sentinel))+',"w").close()')
            binary.chmod(0o700)
            with patch('measurement_preflight.subprocess.Popen') as launch:
                with self.assertRaises(ValueError):inspect_frontend(binary)
                launch.assert_not_called()
            receipt={'protocol':PREFLIGHT_PROTOCOL,'frontend':{'bridge':True,'domCohort':False,'imageReady':False},'error':None}
            binary.write_text('#!'+sys.executable+'\nprint('+repr(json.dumps(receipt))+')')
            replacement.write_text('#!'+sys.executable+'\nopen('+repr(str(sentinel))+',"w").close()')
            replacement.chmod(0o700)
            original_launch=subprocess.Popen
            def swap_and_launch(*args,**kwargs):
                replacement.replace(binary)
                return original_launch(*args,**kwargs)
            with patch('measurement_preflight.subprocess.Popen',side_effect=swap_and_launch):
                self.assertTrue(inspect_frontend(binary)['bridge'])
            self.assertFalse(sentinel.exists())

    def test_preflight_dev_fd_fallback_keeps_open_file_execution(self):
        import os
        actual_isdir=os.path.isdir
        with tempfile.TemporaryDirectory() as directory:
            binary=Path(directory)/'probe'
            receipt={'protocol':PREFLIGHT_PROTOCOL,'frontend':{'bridge':True,'domCohort':False,'imageReady':False},'error':None}
            binary.write_text('#!'+sys.executable+'\nprint('+repr(json.dumps(receipt))+')');binary.chmod(0o700)
            with patch('measurement_preflight.os.path.isdir',side_effect=lambda path:False if path=='/proc/self/fd' else actual_isdir(path)):
                self.assertTrue(inspect_frontend(binary)['bridge'])

    def test_missing_frontend_is_rejected_before_desktop_or_output_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'probe';output=root/'output'
            binary.write_bytes(b'M1_PERFORMANCE '+PREFLIGHT_PROTOCOL.encode())
            with patch('measure_performance.inspect_frontend', return_value={'bridge':False,'domCohort':False,'imageReady':False}), patch('measure_performance.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'前端测量桥'):
                    run_performance(binary,output,160)
                desktop.assert_not_called()
                self.assertFalse(output.exists())

    def test_binary_replaced_during_freeze_never_reaches_gui_or_runtime(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);binary=root/'probe';output=root/'output'
            binary.write_bytes(b'M1_PERFORMANCE '+PREFLIGHT_PROTOCOL.encode())
            def swapped_copy(source,target):Path(target).write_bytes(b'ordinary-release')
            with patch('measure_performance.inspect_frontend',return_value={'bridge':True,'domCohort':True,'imageReady':True}), \
                    patch('measure_performance.require_unlocked_desktop'),patch('measure_performance.shutil.copy2',side_effect=swapped_copy), \
                    patch('measure_performance.collect') as environment,patch('measure_performance.subprocess.Popen') as launch:
                with self.assertRaisesRegex(ValueError,'测量回执入口'):run_performance(binary,output,160)
                environment.assert_not_called();launch.assert_not_called()
                self.assertFalse((output/'data').exists())

    def test_memory_trend_units_constant_and_insufficient_samples(self):
        self.assertIsNone(memory_trend([(0,100)])['slope_bytes_per_minute'])
        fit=memory_trend([(index*30000,100+index*5) for index in range(6)])
        self.assertEqual(fit['slope_bytes_per_minute'],10)
        self.assertEqual(fit['r_squared'],1)
        self.assertEqual(memory_trend([(index*30000,100) for index in range(6)])['slope_bytes_per_minute'],0)
        with self.assertRaises(ValueError):memory_trend([(0,index) for index in range(6)])
    def test_disk_sampling_excludes_instrumentation_and_preserves_unavailable_directories(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);runtime=root/'runtime';runtime.mkdir()
            for name in ('cache','data','config'):(runtime/name).mkdir()
            (root/'webview.log').write_bytes(b'x'*100)
            (runtime/'cache/image.jpg').write_bytes(b'jpeg')
            snapshot=sample_runtime_disk(runtime)
            self.assertEqual(snapshot['cache'],{'bytes':4,'files':1})
            self.assertEqual(snapshot['data'],{'bytes':0,'files':0})
            (runtime/'cache/link').symlink_to(root/'webview.log')
            (runtime/'config').rmdir()
            snapshot=sample_runtime_disk(runtime)
            self.assertIsNone(snapshot['cache']);self.assertIsNone(snapshot['config'])

    def test_workflow_database_requires_completed_views_restored_favorites_and_no_sync_queue(self):
        import sqlite3
        with tempfile.TemporaryDirectory() as directory:
            runtime=Path(directory)
            path=runtime/'data/io.github.ChasYuan.animewallpaper/wallpaper.sqlite3'
            path.parent.mkdir(parents=True)
            with closing(sqlite3.connect(path)) as db, db:
                db.executescript('CREATE TABLE local_favorites(id); CREATE TABLE view_history(id); CREATE TABLE search_history(id); CREATE TABLE sync_operations(id); INSERT INTO view_history VALUES(1); INSERT INTO search_history VALUES(1);')
            self.assertTrue(inspect_workflow_database(runtime,False)['passed'])
            self.assertFalse(inspect_workflow_database(runtime,True)['passed'])
            with closing(sqlite3.connect(path)) as db, db:
                db.execute('INSERT INTO search_history VALUES(2)')
                db.execute('INSERT INTO local_favorites VALUES(1)')
            self.assertFalse(inspect_workflow_database(runtime,True)['passed'])
            with closing(sqlite3.connect(path)) as db, db:
                db.execute('DELETE FROM local_favorites')
                db.execute('INSERT INTO sync_operations VALUES(1)')
            self.assertFalse(inspect_workflow_database(runtime,True)['passed'])
            with closing(sqlite3.connect(path)) as db, db: db.execute('DELETE FROM sync_operations')
            self.assertTrue(inspect_workflow_database(runtime,True)['passed'])

    def test_missing_workflow_database_is_not_created_by_verification(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(FileNotFoundError):inspect_workflow_database(Path(directory),False)
            self.assertEqual(list(Path(directory).iterdir()),[])

    def checkpoints(self):
        return [{"index": index, "report": {"passed":True,"stage":"checkpoint",
                 "viewportWidth":1000,"viewportHeight":400,"timeOriginMs":100000,
                 "phases":[{"name":f"segment-{index}","timestampsMs":[offset,offset+16,offset+30000]}]}}
                for index,offset in ((1,100),(2,30200))]

    def test_stability_missing_duplicate_short_hidden_or_out_of_order_is_rejected(self):
        import copy
        valid = self.checkpoints()
        invalid = [valid[:1],valid+valid[:1],list(reversed(valid))]
        for field,value in (("passed",False),("viewportHeight",0),("stage","complete")):
            trace=copy.deepcopy(valid);trace[1]["report"][field]=value;invalid.append(trace)
        for timestamps in ([30200,30216,60199],[100,116,30100],[30200,30200,60200],
                           [30200,float("nan"),60200],[False,16,30000]):
            trace=copy.deepcopy(valid);trace[1]["report"]["phases"][0]["timestampsMs"]=timestamps;invalid.append(trace)
        for trace in invalid:
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160)

    def test_stability_pss_missing_samples_retained_and_budget_not_inferred(self):
        samples=[{"elapsed_ms":index*1000,"utc_epoch_ms":100100+index*1000,"pss_sum_bytes":None if index==30 else 100+index}
                 for index in range(61)]
        summary=summarize_stability(self.checkpoints(),samples,60,160)
        self.assertEqual(summary["frames_duration_ms"],60000)
        self.assertEqual(summary["checkpoint_count"],2)
        self.assertEqual(summary["pss_trend"]["missing_samples"],1)
        self.assertEqual(summary["pss_trend"]["delta_bytes"],46)
        self.assertFalse(summary["budget_frozen"])
        empty=summarize_stability(self.checkpoints(),[],60,160)
        self.assertIsNone(empty["pss_trend"]["delta_bytes"])

    def test_stability_duration_is_bounded_and_does_not_accept_boolean(self):
        for seconds in (True,0,59,61,1830,60.0):
            with self.assertRaises(ValueError):summarize_stability(self.checkpoints(),[],seconds,160)

    def test_stability_origin_change_and_invalid_origin_are_rejected(self):
        for origin in (None,False,0,float("nan"),100001):
            trace=self.checkpoints();trace[1]["report"]["timeOriginMs"]=origin
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160)

    def workflow(self):
        trace=self.checkpoints()
        for segment in trace:
            end=segment["report"]["phases"][0]["timestampsMs"][-1]
            segment["report"]["interactions"]=[{"name":name,"startedMs":end+offset*10,
                                                 "finishedMs":end+(offset+1)*10}
                for offset,name in enumerate(("viewer-open","favorite-add","favorite-remove","viewer-close"))]
            segment["report"]["longTasks"]={"supported":False,"count":None,"maxDurationMs":None}
            if segment['index']==1:
                segment['report']['interactions'].append({'name':'query-refresh','startedMs':end+40,'finishedMs':end+50})
        return trace

    def test_workflow_records_real_completed_action_counts_without_freezing_budget(self):
        summary=summarize_stability(self.workflow(),[],60,160,True)
        self.assertEqual(summary["interactions"]["favorite-remove"],{"count":2,"p95_ms":10,"p99_ms":10,"max_ms":10})
        self.assertEqual(summary["interactions"]["query-refresh"]["count"],1)

    def test_action_frames_keep_legacy_unknown_and_short_actions_without_fake_intervals(self):
        trace=self.workflow()
        summary=summarize_stability(trace,[],60,160,True)
        self.assertEqual(summary['action_frames']['viewer-open']['unmeasured_actions'],2)
        self.assertIsNone(summary['action_frames']['viewer-open']['max_silence_ms'])
        for checkpoint in trace:
            for item in checkpoint['report']['interactions']:
                item.update(timestampsMs=[],visible=True,completed=True)
        summary=summarize_stability(trace,[],60,160,True)
        observed=summary['action_frames']['viewer-open']
        self.assertEqual(observed['callback_count'],0)
        self.assertEqual(observed['max_silence_ms'],10)
        self.assertIsNone(observed['interval_p99_ms'])
        for checkpoint in trace:
            item=checkpoint['report']['interactions'][0]
            item['timestampsMs']=[item['startedMs']+2,item['startedMs']+8]
        observed=summarize_stability(trace,[],60,160,True)['action_frames']['viewer-open']
        self.assertEqual(observed['callback_count'],4)
        self.assertEqual(observed['interval_count'],2)
        self.assertEqual(observed['interval_max_ms'],6)
        self.assertEqual(observed['max_silence_ms'],6)

    def test_action_frames_reject_nonfinite_outside_ordered_bounded_or_partial_observations(self):
        import copy
        valid=self.workflow()
        item=valid[0]['report']['interactions'][0]
        item.update(timestampsMs=[item['startedMs']+2,item['startedMs']+8],visible=True,completed=True)
        changes=[('timestampsMs',None),('timestampsMs',[item['startedMs']-1]),
                 ('timestampsMs',[item['finishedMs']+1]),('timestampsMs',[float('nan')]),
                 ('timestampsMs',[True]),('timestampsMs',[item['startedMs']]*5001),
                 ('timestampsMs',[item['startedMs']+8,item['startedMs']+2]),
                 ('timestampsMs',[item['startedMs']+2]*2),('visible',False),('visible',1),('completed',False)]
        for key,value in changes:
            trace=copy.deepcopy(valid);trace[0]['report']['interactions'][0][key]=value
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True)
        trace=copy.deepcopy(valid);del trace[0]['report']['interactions'][0]['completed']
        with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True)

    def test_coverage_requires_bounded_monotonic_counts_and_completed_page_actions(self):
        def coverage_trace():
            trace=self.workflow()
            for index,segment in enumerate(trace):
                segment['report']['coverage']={'goal':48,'decodedPosts':48,'pageChanges':1}
                if index==0:
                    end=segment['report']['interactions'][-1]['finishedMs']
                    segment['report']['interactions'].append({'name':'page-next','startedMs':end,'finishedMs':end+10})
            return trace
        summary=summarize_stability(coverage_trace(),[],60,160,True,48)
        self.assertEqual(summary['preview_coverage'],{'goal':48,'decodedPosts':48,'pageChanges':1})
        for key,value in (('goal',300),('decodedPosts',47),('decodedPosts',True),('decodedPosts',2001),('pageChanges',0),('pageChanges',3)):
            trace=coverage_trace();trace[1]['report']['coverage'][key]=value
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True,48)
        trace=coverage_trace();trace[0]['report']['interactions'].pop()
        with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True,48)
        for value in (None,[],True,{'goal':48,'decodedPosts':48,'pageChanges':1,'postIds':[1,2]}):
            trace=coverage_trace();trace[0]['report']['coverage']=value
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True,48)
        with self.assertRaises(ValueError):summarize_stability(self.workflow(),[],60,160,True,300)

    def test_workflow_missing_reordered_overlapping_or_nonfinite_actions_are_rejected(self):
        traces=[]
        for field,value in (("startedMs",0),("finishedMs",float("nan")),("finishedMs",False),
                            ("finishedMs",100000),("name","source-write")):
            trace=self.workflow();trace[0]["report"]["interactions"][0][field]=value;traces.append(trace)
        trace=self.workflow();trace[0]["report"]["interactions"].pop();traces.append(trace)
        trace=self.workflow();trace[0]["report"]["interactions"].reverse();traces.append(trace)
        trace=self.workflow();trace[0]["report"]["interactions"]=[None];traces.append(trace)
        for trace in traces:
            with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True)

    def test_unsupported_long_tasks_are_unknown_and_cannot_be_fabricated_as_zero(self):
        trace=self.workflow()
        summary=summarize_stability(trace,[],60,160,True)
        self.assertEqual(summary['long_tasks'],{'supported':False,'count':None,'max_duration_ms':None})
        trace[0]['report']['longTasks']['count']=0
        with self.assertRaises(ValueError):summarize_stability(trace,[],60,160,True)
        for segment in trace:segment['report']['longTasks']={'supported':True,'count':1,'maxDurationMs':51}
        self.assertEqual(summarize_stability(trace,[],60,160,True)['long_tasks']['count'],2)

    def test_snapshot_metrics_record_operation_scope_and_retain_short_sample_limit(self):
        metrics={"framesMs":[0,16,32,48,64,80],"operations":[{"name":"backup","startedMs":16,"finishedMs":48}],"width":733,"height":507,"dpr":1.5}
        summary=summarize_snapshot_metrics(metrics,160)
        self.assertEqual(summary["operations"][0]["duration_ms"],32)
        self.assertEqual(summary["operations"][0]["frames"]["interval_count"],2)
        self.assertTrue(summary["operations"][0]["insufficient_frame_samples"])
        self.assertEqual(summary["overall_frames"]["p95_ms"],16)
    def test_snapshot_invalid_operations_and_nonfinite_frames_never_become_valid_timing(self):
        metrics={"framesMs":[0,16,32],"operations":[{"name":"restore","startedMs":0,"finishedMs":32}]}
        for frames in ([],[0],[0,0],[0,16,15],[0,float("nan")],[-1,15],[False,16]):
            with self.assertRaises(ValueError):summarize_snapshot_metrics({**metrics,"framesMs":frames},160)
        for change in ({"startedMs":float("inf"),"finishedMs":float("inf")},{"name":"private-path"},{"startedMs":True},{"startedMs":33},{"finishedMs":60001}):
            with self.assertRaises(ValueError):summarize_snapshot_metrics({**metrics,"operations":[{**metrics["operations"][0],**change}]},160)
    def test_snapshot_missing_and_oversized_operation_sets_are_rejected(self):
        for metrics in (None,{}, {"framesMs":[0,16],"operations":[]},{"framesMs":[0,16],"operations":[{"name":"backup","startedMs":0,"finishedMs":16}]*17}):
            with self.assertRaises(ValueError):summarize_snapshot_metrics(metrics,160)
    def fake_process(self, root, pid, parent, start):
        directory = root / str(pid)
        directory.mkdir(exist_ok=True)
        fields = ["S", str(parent)] + ["0"] * 20
        fields[19], fields[21] = str(start), "2"
        (directory / "stat").write_text(f"{pid} (child) " + " ".join(fields))
        (directory / "smaps_rollup").write_text("Pss: 123 kB\n")

    def test_tree_includes_grandchildren_but_not_unrelated_processes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for pid, parent in ((100, 1), (101, 100), (102, 101), (200, 1)):
                self.fake_process(root, pid, parent, pid * 10)
            tree, pss = sample_tree(100, set(), root)
        self.assertEqual(set(tree), {(100, 1000), (101, 1010), (102, 1020)})
        self.assertEqual(pss, 3 * 123 * 1024)

    def test_reparented_child_is_tracked_and_pid_reuse_is_excluded(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            known = {(101, 1010), (102, 1020)}
            self.fake_process(root, 100, 1, 1000)
            self.fake_process(root, 101, 1, 1010)
            self.fake_process(root, 102, 1, 9999)
            (root / "101" / "smaps_rollup").unlink()
            tree, pss = sample_tree(100, known, root)
        self.assertEqual(set(tree), {(100, 1000), (101, 1010)})
        self.assertIsNone(pss)  # 缺失 PSS 不报告为零或不完整求和。

    def test_percentile_and_empty(self):
        self.assertIsNone(percentile([], .95))
        self.assertEqual(percentile(list(range(1, 101)), .95), 95)

    def test_regular_and_missed_callbacks(self):
        regular = summarize_frames([0, 10, 20, 30], 100)
        self.assertEqual(regular["over_1_5_budget"], 0)
        self.assertEqual(regular["estimated_missed_callbacks"], 0)
        missed = summarize_frames([0, 10, 40, 50], 100)
        self.assertEqual(missed["p99_ms"], 30)
        self.assertEqual(missed["over_1_5_budget"], 1)
        self.assertEqual(missed["estimated_missed_callbacks"], 2)

    def test_invalid_trace(self):
        for trace in ([0, 0], [10, 0], [0, float("nan")],[-1,15],[False,16],[0,"16"]):
            with self.assertRaises(ValueError):
                summarize_frames(trace, 60)
        self.assertEqual(summarize_frames([0], 60)["interval_count"], 0)

    def test_invalid_display_mode_and_long_callback_count(self):
        for hz in (0,False,float("nan"),float("inf"),1001):
            with self.assertRaises(ValueError):summarize_frames([0,16],hz)
        self.assertEqual(summarize_frames([0,16,66,117],60)["over_50_ms"],1)

    def test_stat_with_spaces_and_parentheses(self):
        fields = ["S", "123"] + ["0"] * 20
        fields[11], fields[12], fields[19], fields[21] = "20", "30", "456", "2"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "stat"
            path.write_text("42 (WebKit (child)) " + " ".join(fields))
            stat = read_stat(path)
        self.assertEqual(stat["ppid"], 123)
        self.assertEqual(stat["ticks"], 50)
        self.assertEqual(stat["start"], 456)
        self.assertGreater(stat["rss_bytes"], 0)


if __name__ == "__main__":
    unittest.main()
