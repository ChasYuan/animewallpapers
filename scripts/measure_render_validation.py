"""独立XDG离线查看器合成像素验收；不采集整个桌面。"""
import argparse
from contextlib import closing
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import statistics
import subprocess
import time

from check_desktop import require_unlocked_desktop

SAMPLES = ((.10,.25,(212,232,246)),(.50,.15,(212,232,246)),(.75,50/180,(156,199,231)),
           (.30,.85,(123,169,200)),(.60,.95,(123,169,200)),(.08,.55,(212,232,246)),
           (.90,.90,(123,169,200)),(.90,.30,(212,232,246)))
GEOMETRY = {'x','y','width','height','viewportWidth','viewportHeight','clipX','clipY','clipWidth','clipHeight','dpr'}

def reference_limits(kind,image_format):
    large=kind=='original' and image_format=='JPEG'
    return ((16 if large else 8)*1024*1024,6144 if large else 4096,(24 if large else 16)*1024*1024)

def memory_summary(samples):
    complete=bool(samples) and all(row['pss_bytes'] is not None and row['processes'] for row in samples)
    intervals=[after['elapsed_ms']-before['elapsed_ms'] for before,after in zip(samples,samples[1:])]
    return {'target_interval_ms':200,'observed_interval_median_ms':statistics.median(intervals) if intervals else None,'samples':len(samples),'complete_pss':complete,'missing_pss_samples':sum(row['pss_bytes'] is None for row in samples),
            'peak_pss_bytes':max((row['pss_bytes'] for row in samples if row['pss_bytes'] is not None),default=None),
            'peak_rss_bytes':max((row['rss_bytes'] for row in samples),default=None),'duration_ms':samples[-1]['elapsed_ms'] if samples else 0,
            'scope':'Short functional workflow process tree only; includes diagnostic reference reread/capture; not a hard memory quota or sustained browsing/competition budget.'}


def pixel_comparison(receipt, read_pixel, reference=None):
    """只在源SVG明确的平坦色块取3×3中位数，跳过被视口／舞台裁切的位置。"""
    if not isinstance(receipt,dict) or set(receipt)!={'capture','width','height','bytes','sha256','geometry'}:
        raise ValueError('invalid_capture_receipt')
    width,height=receipt['width'],receipt['height'];box=receipt['geometry']
    if type(width) is not int or type(height) is not int or not 0<width<=4096 or not 0<height<=4096 \
            or not isinstance(box,dict) or set(box)!=GEOMETRY \
            or any(type(value) not in (int,float) or not math.isfinite(value) or abs(value)>16384 for value in box.values()) \
            or any(box[key]<=0 for key in ('width','height','viewportWidth','viewportHeight','clipWidth','clipHeight')):
        raise ValueError('invalid_capture_geometry')
    sx=sy=box['dpr']
    if not .5<=sx<=4 or abs(width-box['viewportWidth']*sx)>2 or abs(height-box['viewportHeight']*sy)>2:
        raise ValueError('invalid_capture_scale')
    matches=[]
    points=SAMPLES if reference is None else [(u/10,v/10,None) for u in range(1,10) for v in range(1,10)]
    for u,v,color in points:
        x,y=box['x']+u*box['width'],box['y']+v*box['height']
        if not max(0,box['clipX'])+3<x<min(box['viewportWidth'],box['clipX']+box['clipWidth'])-3 \
                or not max(0,box['clipY'])+3<y<min(box['viewportHeight'],box['clipY']+box['clipHeight'])-3:
            continue
        px,py=round(x*sx),round(y*sy)
        if not 1<=px<width-1 or not 1<=py<height-1: continue
        pixels=[read_pixel((px+dx,py+dy)) for dx in (-1,0,1) for dy in (-1,0,1)]
        actual=tuple(int(statistics.median(pixel[channel] for pixel in pixels)) for channel in range(3))
        if reference is not None:color=reference(u,v)
        error=max(abs(a-b) for a,b in zip(actual,color))
        matches.append({'source':[u,v],'pixel':[px,py],'expected':list(color),'actual':list(actual),'max_error':error})
    if reference is None:
        return {'passed':len(matches)>=4 and all(item['max_error']<=6 for item in matches),
                'sample_count':len(matches),'matches':matches}
    errors=sorted(item['max_error'] for item in matches)
    mean=statistics.mean(errors) if errors else None
    p90=errors[math.ceil(.9*len(errors))-1] if errors else None
    contrast=max(statistics.pstdev(item['expected'][channel] for item in matches) for channel in range(3)) if matches else 0
    return {'passed':len(matches)>=16 and contrast>=12 and mean<=15 and p90<=40,
            'sample_count':len(matches),'mean_max_error':mean,'p90_max_error':p90,'source_contrast':contrast,'matches':matches}


def audit_capture(root,receipt,reference=None,reference_kind=None):
    from PIL import Image,ImageFilter
    name=receipt.get('capture')
    if name not in ('grid','viewer','sample','jpeg','original','zoom','hidden','returned'): raise ValueError('invalid_capture_name')
    path=root/(name+'.png')
    if path.is_symlink() or not path.is_file() or not 0<path.stat().st_size<=64*1024*1024:
        raise ValueError('invalid_capture_file')
    body=path.read_bytes()
    if len(body)!=receipt.get('bytes') or hashlib.sha256(body).hexdigest()!=receipt.get('sha256'):
        raise ValueError('capture_changed')
    with Image.open(path) as image:
        if image.format!='PNG' or image.mode!='RGB' or image.size!=(receipt['width'],receipt['height']):
            raise ValueError('invalid_capture_image')
        image.load()
        expected=None
        if reference is not None:
            box=receipt['geometry'];sx=sy=box['dpr']
            # 与截图相同显示尺寸的参考正文；只在有限采样点比较，不做屏幕抓取。
            target_width=round(box['width']*sx);target_height=round(box['height']*sy)
            if not 0<target_width<=8192 or not 0<target_height<=8192 or target_width*target_height>32*1024*1024:raise ValueError('reference_resize_budget')
            with Image.open(reference) as source:
                _,dimension,pixels=reference_limits(reference_kind,source.format)
                if source.format not in ('JPEG','PNG') or max(source.size)>dimension or source.width*source.height>pixels:
                    raise ValueError('invalid_reference_image')
                resized=source.convert('RGB').resize((target_width,target_height),Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(1))
            image=image.filter(ImageFilter.GaussianBlur(1))
            def expected(u,v):
                x,y=round(u*target_width),round(v*target_height)
                pixels=[resized.getpixel((min(target_width-1,max(0,x+dx)),min(target_height-1,max(0,y+dy)))) for dx in (-1,0,1) for dy in (-1,0,1)]
                return tuple(int(statistics.median(pixel[channel] for pixel in pixels)) for channel in range(3))
        compared=pixel_comparison(receipt,image.getpixel,expected)
    return {'receipt':receipt,'comparison':compared}


def viewer_options(variant,post_id,image_format):
    if variant is None:
        if post_id is not None or image_format!='jpeg':raise ValueError('variant_required')
        return
    if variant not in ('sample','jpeg','original') or type(post_id) is not int or not 1<=post_id<=9007199254740991 \
            or image_format not in ('jpeg','png') or image_format=='png' and variant!='original':
        raise ValueError('invalid_viewer_variant')


def require_render_binary(binary,variant=None):
    # 旧产物只读拒绝，避免未知场景误开日常窗口。
    with binary.open('rb') as source:
        import mmap
        with mmap.mmap(source.fileno(),0,access=mmap.ACCESS_READ) as data:
            if any(data.find(marker)<0 for marker in (b'M2_RENDER_CAPTURE ',b'capture_render_validation')+((b'ANIMEWALLPAPER_VIEWER_VARIANT_SMOKE_V2',) if variant else ())):
                raise ValueError('missing_render_validation_build')


def run(binary,output,live=False,variant=None,post_id=None,image_format='jpeg',sample_memory=False):
    viewer_options(variant,post_id,image_format)
    if variant is not None:live=True
    binary=binary.resolve(strict=True)
    require_render_binary(binary,variant)
    from PIL import __version__ as pillow_version
    desktop=require_unlocked_desktop()
    output=output.resolve();output.mkdir(parents=True,exist_ok=False)
    fixed=output/'measured-release';shutil.copy2(binary,fixed)
    sampler=output/'sampler';sampler.mkdir()
    sources={}
    for name in ('measure_render_validation.py','check_desktop.py','webview-render-validation.js','webview-viewer-variant-smoke.js')+(('measure_performance.py',) if sample_memory else ()):
        source=Path(__file__).resolve().parent/name;target=sampler/name
        shutil.copy2(source,target);sources[name]=hashlib.sha256(target.read_bytes()).hexdigest()
    implementation={}
    for name in ('src-tauri/src/resources.rs','src-tauri/src/resources/viewer.rs','src-tauri/src/render_validation.rs',
                 'src-tauri/src/providers/sample.rs','src/lib/ImageViewer.svelte','src/lib/Preview.svelte','src/lib/viewer.ts',
                 'src-tauri/Cargo.toml','src-tauri/Cargo.lock'):
        source=Path(__file__).resolve().parents[1]/name;target=output/'implementation'/name
        target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(source,target)
        implementation[name]=hashlib.sha256(target.read_bytes()).hexdigest()
    env=os.environ.copy();env.update(ANIMEWALLPAPER_SMOKE='viewer-variant' if variant else 'viewer-render-live' if live else 'viewer-render',GDK_BACKEND='x11',WEBKIT_DISABLE_DMABUF_RENDERER='1')
    if variant:env.update(ANIMEWALLPAPER_SMOKE_VIEWER_VARIANT=variant,ANIMEWALLPAPER_SMOKE_VIEWER_POST=str(post_id))
    for key in ('DATA','CONFIG','CACHE','STATE'):env['XDG_'+key+'_HOME']=str(output/key.lower())
    report={'schema_version':1,'variant':variant,'post_id':post_id,'image_format':image_format,'passed':False,'desktop':desktop,'binary_sha256':hashlib.sha256(fixed.read_bytes()).hexdigest(),'sampler_sources':sources,'implementation_sources':implementation,
            'pillow_version':pillow_version,'comparison_method':('81 source points; Lanczos reference resize; Gaussian radius 1 on both images; 3x3 median; min16/contrast12/mean15/p90max40; hidden must fail' if live else 'fixed SVG flat colors; 3x3 median; minimum4; maximum channel error6; hidden must fail'),
            'scope':('Safe live '+str(variant)+' against reread validated resource; local favorite fixture added then removed' if variant else 'Safe live preview/Sample against reread validated resource' if live else 'offline SVG')+'; WebKit visible-region composited pixels, not compositor/display presentation or physical input'}
    with (output/'webview.log').open('w+') as log:
        process=subprocess.Popen([str(fixed)],stdout=log,stderr=subprocess.STDOUT,env=env,start_new_session=True)
        memory=[]
        try:
            if sample_memory:
                from measure_performance import sample_tree
                known=set();started=time.monotonic()
                while process.poll() is None and time.monotonic()-started<60:
                    tree,pss=sample_tree(process.pid,known)
                    if not tree and process.poll() is not None:break
                    memory.append({'elapsed_ms':(time.monotonic()-started)*1000,'pss_bytes':pss,'rss_bytes':sum(row['rss_bytes'] for row in tree.values()),
                                   'processes':[{'pid':pid,'start_ticks':start,'role':row['role'],'rss_bytes':row['rss_bytes'],'pss_bytes':row['pss_bytes'],'cpu_ticks':row['ticks']} for (pid,start),row in tree.items()]})
                    time.sleep(.2)
                if process.poll() is None:report['timed_out']=True
            else:
                try:process.wait(timeout=60)
                except subprocess.TimeoutExpired:report['timed_out']=True
        finally:
            try:os.killpg(process.pid,signal.SIGTERM)
            except ProcessLookupError:pass
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
        log.seek(0);lines=log.readlines()
    if sample_memory:
        (output/'memory-samples.json').write_text(json.dumps(memory,indent=2)+'\n');report['memory']=memory_summary(memory)
    try:
        rows=[json.loads(line.removeprefix('M0_SMOKE ')) for line in lines if line.startswith('M0_SMOKE ')]
        captures=[json.loads(line.removeprefix('M2_RENDER_CAPTURE ')) for line in lines if line.startswith('M2_RENDER_CAPTURE ')]
        references=[json.loads(line.removeprefix('M2_RENDER_REFERENCE ')) for line in lines if line.startswith('M2_RENDER_REFERENCE ')]
        if process.returncode!=0 or len(rows)!=1 or rows[0].get('passed') is not True or rows[0].get('stage')!=('viewer-variant-complete' if variant else 'render-complete'):
            raise ValueError('render_workflow_failed')
        high_kind=variant or 'sample'
        names=(['viewer',high_kind] if variant else ['grid','viewer']+(['sample'] if live else []))+['zoom','hidden','returned']
        if [value.get('capture') for value in captures]!=names:
            raise ValueError('unexpected_capture_set')
        databases=list((output/'data').glob('*/wallpaper.sqlite3'))
        if len(databases)!=1: raise ValueError('unexpected_database')
        root=databases[0].parent/'render-validation'
        high_reference=high_kind+'-source.'+('png' if image_format=='png' else 'jpg') if variant in ('jpeg','original') else 'sample.jpg'
        expected_files=[name+'.png' for name in names]+(['preview.jpg',high_reference] if live else [])
        if root.is_symlink() or sorted(path.name for path in root.iterdir())!=sorted(expected_files):
            raise ValueError('unexpected_capture_files')
        if live:
            if [value.get('kind') for value in references]!=['preview',high_kind] or references[0]['postId']!=references[1]['postId']:
                raise ValueError('unexpected_reference_set')
            for reference in references:
                if set(reference)!={'kind','postId','width','height','bytes','sha256'}:raise ValueError('invalid_reference_receipt')
                if variant and reference['postId']!=post_id:raise ValueError('reference_post_changed')
                path=root/('preview.jpg' if reference['kind']=='preview' else high_reference)
                byte_limit,_,_=reference_limits(reference['kind'],'PNG' if reference['kind']!='preview' and image_format=='png' else 'JPEG')
                if path.is_symlink() or not 0<path.stat().st_size<=byte_limit:raise ValueError('invalid_reference_file')
                body=path.read_bytes()
                if len(body)!=reference['bytes'] or hashlib.sha256(body).hexdigest()!=reference['sha256']:raise ValueError('reference_changed')
                from PIL import Image
                with Image.open(path) as image:
                    if image.format!=('PNG' if reference['kind']!='preview' and image_format=='png' else 'JPEG') or image.size!=(reference['width'],reference['height']):raise ValueError('reference_dimensions_changed')
            report['references']=references
        result=[audit_capture(root,value,root/(high_reference if value['capture'] in (high_kind,'zoom','hidden') else 'preview.jpg') if live else None,high_kind if value['capture'] in (high_kind,'zoom','hidden') else 'preview') for value in captures]
        if any(not item['comparison']['passed'] for item in result if item['receipt']['capture']!='hidden'):
            report['captures']=result
            raise ValueError('render_pixels_mismatch')
        hidden=next(item['comparison'] for item in result if item['receipt']['capture']=='hidden')
        if hidden['sample_count']<4 or hidden['passed'] or not live and any(item['max_error']<=6 for item in hidden['matches']):
            raise ValueError('hidden_control_did_not_reject')
        before,after=(captures[index]['geometry'] for index in (0 if variant else 1,-1))
        zoom=next(value['geometry'] for value in captures if value['capture']=='zoom')
        zoom_base=next(value['geometry'] for value in captures if value['capture']==(high_kind if live else 'viewer'))
        if any(abs(before[key]-after[key])>1 for key in ('x','y','width','height')) \
                or any(abs(zoom[key]/zoom_base[key]-1.25)>.01 for key in ('width','height')):
            raise ValueError('render_zoom_or_return_mismatch')
        with closing(sqlite3.connect(databases[0].as_uri()+'?mode=ro',uri=True)) as connection:
            if connection.execute('PRAGMA quick_check').fetchall()!=[('ok',)] or connection.execute('PRAGMA foreign_key_check').fetchall():
                raise ValueError('database_integrity')
            counts={table:connection.execute('SELECT count(*) FROM '+table).fetchone()[0] for table in ('downloads','local_favorites','sync_operations')}
            if any(counts.values()): raise ValueError('unexpected_business_write')
        report.update(passed=True,captures=result,workflow=rows[0],duplicate_capture_refused=True,database_integrity='ok',business_counts=counts)
    except (ValueError,OSError,KeyError,TypeError) as error:
        report['failure']=str(error) if isinstance(error,ValueError) else type(error).__name__
    report['source_unchanged']=all(hashlib.sha256((Path(__file__).parent/name).read_bytes()).hexdigest()==value for name,value in sources.items()) and all(hashlib.sha256((Path(__file__).resolve().parents[1]/name).read_bytes()).hexdigest()==value for name,value in implementation.items())
    report['passed']=report['passed'] and report['source_unchanged']
    (output/'summary.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    return report


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('.tools/target/release/anime-wallpaper'))
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--live',action='store_true',help='显式匿名Safe预览/Sample及参考复读；不涉及账号')
    parser.add_argument('--variant',choices=('sample','jpeg','original'),help='显式选择已知Safe图片变体；隐含匿名live读取')
    parser.add_argument('--post-id',type=int,help='仅配合variant，按公开ID重开且强制Safe')
    parser.add_argument('--image-format',choices=('jpeg','png'),default='jpeg',help='仅原文件允许PNG，参考按实际格式独立核验')
    parser.add_argument('--sample-memory',action='store_true',help='显式每200ms记录本次进程树PSS／RSS和CPU ticks；非长期预算')
    args=parser.parse_args()
    result=run(args.binary,args.output,args.live,args.variant,args.post_id,args.image_format,args.sample_memory)
    print(json.dumps({'passed':result['passed'],'failure':result.get('failure')},ensure_ascii=False))
    raise SystemExit(0 if result['passed'] else 1)
