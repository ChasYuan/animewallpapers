"""验证像素验收不会把隐藏、错色或畸形几何记为通过；不需要GUI/Pillow。"""
import copy
import unittest
import tempfile
from pathlib import Path
from unittest.mock import patch
from measure_render_validation import pixel_comparison,SAMPLES,viewer_options,run,reference_limits,memory_summary


def receipt():
    return {'capture':'viewer','width':320,'height':180,'bytes':1,'sha256':'0'*64,
            'geometry':dict(x=0,y=0,width=320,height=180,viewportWidth=320,viewportHeight=180,
                            clipX=0,clipY=0,clipWidth=320,clipHeight=180,dpr=1)}


class PixelTests(unittest.TestCase):
    def test_only_original_jpeg_reference_budget_increases(self):
        self.assertEqual(reference_limits('original','JPEG'),(16*1024*1024,6144,24*1024*1024))
        for kind,format in [('sample','JPEG'),('jpeg','JPEG'),('original','PNG'),('preview','JPEG')]:self.assertEqual(reference_limits(kind,format),(8*1024*1024,4096,16*1024*1024))
    def test_missing_memory_is_unknown_and_never_complete(self):
        self.assertIsNone(memory_summary([])['peak_pss_bytes']);self.assertFalse(memory_summary([])['complete_pss'])
        rows=[{'elapsed_ms':0,'pss_bytes':100,'rss_bytes':200,'processes':[{}]},{'elapsed_ms':200,'pss_bytes':None,'rss_bytes':300,'processes':[{}]}]
        self.assertEqual(memory_summary(rows)['peak_pss_bytes'],100);self.assertFalse(memory_summary(rows)['complete_pss']);self.assertEqual(memory_summary(rows)['missing_pss_samples'],1)
        self.assertTrue(memory_summary(rows[:1])['complete_pss'])
    def test_variant_parameters_reject_invalid_or_implicit_network_scope(self):
        viewer_options('original',1270411,'png')
        viewer_options('jpeg',1270411,'jpeg')
        for kind,post,format in ((None,1,'jpeg'),(None,None,'png'),('original',True,'png'),
            ('original',0,'png'),('sample',1,'png'),('jpeg',1,'png'),('preview',1,'jpeg')):
            with self.assertRaises(ValueError):viewer_options(kind,post,format)

    def test_old_render_artifact_never_starts_new_variant_workflow(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);binary=root/'old';output=root/'output'
            binary.write_bytes(b'M2_RENDER_CAPTURE capture_render_validation')
            with patch('measure_render_validation.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'missing_render_validation_build'):
                    run(binary,output,variant='original',post_id=1270411,image_format='png')
                desktop.assert_not_called();self.assertFalse(output.exists())
            binary.write_bytes(b'M2_RENDER_CAPTURE capture_render_validation ANIMEWALLPAPER_VIEWER_VARIANT_SMOKE_V1')
            with patch('measure_render_validation.require_unlocked_desktop') as desktop:
                with self.assertRaisesRegex(ValueError,'missing_render_validation_build'):run(binary,output,variant='original',post_id=1270585)
                desktop.assert_not_called()

    def reader(self,scale=1):
        points={(round(u*320*scale),round(v*180*scale)):color for u,v,color in SAMPLES}
        def read(point):
            return next((color for (x,y),color in points.items() if abs(point[0]-x)<=1 and abs(point[1]-y)<=1),(0,0,0))
        return read

    def test_known_svg_points_and_scaled_pixels_match(self):
        self.assertTrue(pixel_comparison(receipt(),self.reader())['passed'])
        value=receipt();value.update(width=640,height=360)
        value['geometry']['dpr']=2
        self.assertTrue(pixel_comparison(value,self.reader(2))['passed'])

    def test_hidden_blank_wrong_color_and_partial_coverage_fail(self):
        for color in ((23,37,48),(255,255,255),(0,0,0),(212,232,246)):
            self.assertFalse(pixel_comparison(receipt(),lambda _:color)['passed'])
        value=receipt();value['geometry']['clipWidth']=70
        self.assertFalse(pixel_comparison(value,self.reader())['passed'])

    def test_nonfinite_bool_unknown_and_distorted_geometry_reject(self):
        for changes in ({'width':True},{'width':0},{'width':4097},{'height':1800}):
            with self.assertRaises(ValueError):pixel_comparison({**receipt(),**changes},self.reader())
        for changes in ({'x':float('nan')},{'height':0},{'x':True},{'arbitraryPath':'bad'}):
            value=copy.deepcopy(receipt());value['geometry'].update(changes)
            with self.assertRaises(ValueError):pixel_comparison(value,self.reader())

    def test_live_reference_rejects_hidden_wrong_or_flat_source(self):
        def expected(u,v):return (round(30+200*u),round(50+100*v),round(80+150*u*v))
        def pixels(point):return expected(point[0]/320,point[1]/180)
        self.assertTrue(pixel_comparison(receipt(),pixels,expected)['passed'])
        self.assertFalse(pixel_comparison(receipt(),lambda _:(23,37,48),expected)['passed'])
        self.assertFalse(pixel_comparison(receipt(),lambda _:(255,255,255),expected)['passed'])
        self.assertFalse(pixel_comparison(receipt(),lambda _:(23,37,48),lambda u,v:(23,37,48))['passed'])
        value=receipt();value['geometry']['clipWidth']=35
        self.assertFalse(pixel_comparison(value,pixels,expected)['passed'])


if __name__=='__main__':unittest.main()
