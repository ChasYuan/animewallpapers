import { test } from 'node:test';
import assert from 'node:assert/strict';
import { canViewImage, canViewSample, imageViewIssue, clampView, fittedSize, fitView, maxZoomFor, panBy, wheelZoom, zoomAt } from '../src/lib/viewer.ts';
import type { ImageVariant } from '../src/lib/contracts.ts';

test('查看不可用原因与既有预算共用判定，不把可保存误判为可查看', () => {
  const valid:ImageVariant={kind:'original',format:'jpg',width:4962,height:3508,sizeBytes:9343190,downloadAvailable:true};
  assert.equal(imageViewIssue([],'original'),'missing');
  assert.equal(imageViewIssue([valid],'original'),null);
  for(const [patch,issue] of [[{format:null},'metadata'],[{format:'gif'},'format'],[{width:null},'metadata'],[{sizeBytes:NaN},'metadata'],[{height:0},'metadata'],[{height:1.5},'metadata'],[{width:16385},'budget'],[{width:6144,height:6144},'budget'],[{sizeBytes:100*1024*1024+1},'budget'],[{downloadAvailable:false},'unavailable']] as const) {
    const candidate={...valid,...patch};assert.equal(imageViewIssue([candidate],'original'),issue);assert.equal(canViewImage([candidate],'original'),false);
  }
  assert.equal(imageViewIssue([{...valid,downloadAvailable:false},valid],'original'),null);
  assert.equal(imageViewIssue([{...valid,kind:'jpeg'}],'jpeg'),'budget');
});

test('明确高清Sample入口只接受已验证JPEG与有界完整尺寸／字节', () => {
  const sample: ImageVariant = {kind:'sample',format:'jpg',width:1500,height:1000,sizeBytes:200000,downloadAvailable:true};
  assert.equal(canViewSample([sample]),true);
  for (const invalid of [{...sample,kind:'original' as const},{...sample,downloadAvailable:false},{...sample,format:'png'},{...sample,width:null},{...sample,height:0},{...sample,width:4097},{...sample,sizeBytes:8*1024*1024+1},{...sample,sizeBytes:NaN},{...sample,width:1500.5}]) assert.equal(canViewSample([invalid]),false);
});
test('专用JPEG与原文件分别检查已验证能力，PNG仅用于原文件并使用原图预算', () => {
  const original: ImageVariant={kind:'original',format:'png',width:2200,height:1384,sizeBytes:1767407,downloadAvailable:true};
  assert.equal(canViewImage([{...original,format:'jpg',sizeBytes:9*1024*1024}],'original'),true);
  assert.equal(canViewImage([original],'original'),true);
  assert.equal(canViewImage([original],'jpeg'),false);
  assert.equal(canViewImage([{...original,kind:'jpeg'}],'jpeg'),false);
  assert.equal(canViewImage([{...original,kind:'jpeg',format:'jpg'}],'jpeg'),true);
  assert.equal(canViewImage([{...original,format:'jpg'}],'original'),true);
  for (const change of [{width:16385},{height:16385},{sizeBytes:100*1024*1024+1},{downloadAvailable:false},
    {format:'gif'},{format:null},{width:null},{height:-1},{sizeBytes:Infinity}]) {
    assert.equal(canViewImage([{...original,...change}],'original'),false);
  }
});
test('JPEG与PNG原文件开放32MiB／16384／32Mi像素，旧格式与变体预算保持',()=>{
 const original: ImageVariant={kind:'original',format:'jpg',width:4962,height:3508,sizeBytes:9343190,downloadAvailable:true};
 assert.equal(canViewImage([original],'original'),true);
 assert.equal(canViewImage([{...original,width:6144,height:4096,sizeBytes:16*1024*1024}],'original'),true);
 for(const change of [{width:16385,height:1},{width:8192,height:4097},{sizeBytes:100*1024*1024+1},{downloadAvailable:false}])assert.equal(canViewImage([{...original,...change}],'original'),false);
 for(const kind of ['sample','jpeg'] as const)assert.equal(canViewImage([{...original,kind}],kind),false);
 assert.equal(canViewImage([{...original,width:4096,height:4096,sizeBytes:8*1024*1024,format:'png'}],'original'),true);
});

test('适应尺寸保持真实预览比例，隐藏／非法尺寸不产生变换', () => {
  assert.deepEqual(fittedSize({ width: 320, height: 180 }, { width: 800, height: 600 }), { width: 800, height: 450 });
  assert.deepEqual(fittedSize({ width: 180, height: 320 }, { width: 800, height: 600 }), { width: 337.5, height: 600 });
  for (const value of [0, -1, NaN, Infinity]) {
    const fitted = fittedSize({ width: value, height: 100 }, { width: 800, height: 600 });
    assert.deepEqual(fitted, { width: 0, height: 0 });
    assert.deepEqual(zoomAt(fitView(), 3, { x: 50, y: 0 }, fitted, { width: 800, height: 600 }), fitView());
  }
});

test('缩放保留指针下的图片坐标，缩小到适应时归中', () => {
  const viewport = { width: 800, height: 600 };
  const fitted = { width: 800, height: 450 };
  const point = { x: 100, y: 80 };
  const view = zoomAt(fitView(), 2, point, fitted, viewport);
  assert.equal((point.x - view.x) / view.zoom, point.x);
  assert.equal((point.y - view.y) / view.zoom, point.y);
  assert.deepEqual(zoomAt(view, 1, point, fitted, viewport), fitView());
  assert.equal(zoomAt(view, 1000, point, fitted, viewport).zoom, 4);
});

test('平移被图片边界约束，未填满的轴居中，往返移动不漂移', () => {
  const viewport = { width: 800, height: 600 };
  const fitted = { width: 800, height: 450 };
  const start = { zoom: 2, x: 0, y: 0 };
  assert.deepEqual(panBy(start, { x: 10000, y: -10000 }, fitted, viewport), { zoom: 2, x: 400, y: -150 });
  const moved = panBy(start, { x: 30, y: -40 }, fitted, viewport);
  assert.deepEqual(panBy(moved, { x: -30, y: 40 }, fitted, viewport), start);
  assert.deepEqual(panBy({ zoom: 1.25, x: 0, y: 0 }, { x: 1000, y: 100 }, fitted, viewport), { zoom: 1.25, x: 100, y: 0 });
  assert.deepEqual(panBy(fitView(), { x: 100, y: 100 }, fitted, viewport), fitView());
});

test('窗口变化、极端缩放及非有限偏移仍满足图像边界', () => {
  for (const image of [{ width: 320, height: 180 }, { width: 180, height: 320 }]) {
    for (const viewport of [{ width: 800, height: 600 }, { width: 200, height: 120 }, { width: 1300, height: 900 }]) {
      const fitted = fittedSize(image, viewport);
      for (const zoom of [-100, 1, 1.5, 4, 100, Infinity, NaN]) {
        const view = clampView({ zoom, x: 1e10, y: -1e10 }, fitted, viewport);
        assert.ok(view.zoom >= 1 && view.zoom <= 4);
        assert.ok(Math.abs(view.x) <= Math.max(0, (fitted.width * view.zoom - viewport.width) / 2));
        assert.ok(Math.abs(view.y) <= Math.max(0, (fitted.height * view.zoom - viewport.height) / 2));
      }
      assert.deepEqual(clampView({ zoom: 1, x: NaN, y: Infinity }, fitted, viewport), fitView());
    }
  }
});

test('像素／行／页滚轮归一化，极端输入不会越过缩放限额', () => {
  assert.equal(wheelZoom(2, -16, 0, 600), wheelZoom(2, -1, 1, 600));
  assert.equal(wheelZoom(2, 60, 0, 600), wheelZoom(2, 0.1, 2, 600));
  assert.ok(wheelZoom(1, -1, 0, 600) > 1);
  assert.equal(wheelZoom(4, -10000, 0, 600), 4);
  assert.equal(wheelZoom(1, 10000, 0, 600), 1);
  assert.equal(wheelZoom(2, NaN, 0, 600), 2);
});

test('动态最大缩放允许超长原图放大到 1:1 像素且上限为 16 倍', () => {
  const viewport = { width: 1200, height: 800 };
  const tall = { width: 2000, height: 8000 };
  const fitted = fittedSize(tall, viewport);
  assert.equal(maxZoomFor(tall, fitted), 10);
  assert.equal(zoomAt(fitView(), 12, { x: 0, y: 0 }, fitted, viewport, 10).zoom, 10);
  assert.equal(maxZoomFor({ width: 16000, height: 16000 }, fittedSize({ width: 16000, height: 16000 }, { width: 400, height: 400 })), 16);
  assert.equal(maxZoomFor({ width: 800, height: 600 }, fittedSize({ width: 800, height: 600 }, viewport)), 4);
});
