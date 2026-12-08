import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validImportReview, favoriteImportError } from '../src/lib/favorite-import.ts';
import { invoke } from '../src/lib/desktop.ts';
import { text } from '../src/lib/text.ts';

test('导入审阅只接受完整摘要与5000条内准确非负计数',()=>{
  const review={digest:'a'.repeat(64),total:3,existing:1,added:2};
  assert.equal(validImportReview(review),true);
  assert.equal(validImportReview({...review,total:0,existing:0,added:0}),true);
  assert.equal(validImportReview({...review,total:5000,existing:5000,added:0}),true);
  for(const value of [null,{}, {...review,digest:'A'.repeat(64)},{...review,digest:'a'.repeat(63)},
    {...review,total:5001,added:5000},{...review,total:3.5},{...review,total:NaN},
    {...review,existing:-1,added:4},{...review,existing:'1'},{...review,added:1},
    {...review,extra:'untrusted'},{...review,total:undefined}])assert.equal(validImportReview(value),false);
});

test('只读重审允许已有条数变化，必须绑定同一原文摘要和总条数',()=>{
  const original={digest:'a'.repeat(64),total:3,existing:0,added:3};
  assert.equal(validImportReview({...original,existing:3,added:0},original),true);
  assert.equal(validImportReview({...original,digest:'b'.repeat(64)},original),false);
  assert.equal(validImportReview({...original,total:2,added:2},original),false);
});

test('提交未知与只读失败文案分开，不回显错误原文或声称未提交',()=>{
  for(const value of [null,'private path',new Error('private'),{code:'contract',message:'private'}]) {
    assert.equal(favoriteImportError(value),text.favoriteImportReadFailed);
    assert.equal(favoriteImportError(value,true),text.favoriteImportUnknown);
  }
  assert.equal(favoriteImportError({code:'import_changed'}),text.favoriteImportChanged);
  assert.equal(favoriteImportError({code:'import_format',message:'private'}),text.favoriteImportInvalid);
  assert.equal(favoriteImportError({code:'import_limit'}),text.favoriteImportCapacity);
});

test('desktop.invoke 放行最高 16 MiB 收藏导入文本并保留普通命令 16 KiB 上限', async () => {
  const calls: { command: string; args?: Record<string, unknown> }[] = [];
  const previous = (globalThis as { window?: unknown }).window;
  (globalThis as { window?: unknown }).window = {
    animeDesktop: {
      version: 1,
      invoke: async (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args });
        return { ok: true };
      },
    },
  };
  try {
    const bigJson = JSON.stringify({ items: 'x'.repeat(64 * 1024) });
    await invoke('preview_favorite_import', { json: bigJson });
    assert.equal(calls.at(-1)?.command, 'preview_favorite_import');
    assert.equal(calls.at(-1)?.args?.json, bigJson);
    await invoke('import_local_favorites', { json: bigJson, expected: { digest: 'a'.repeat(64), total: 1, existing: 0, added: 1 } });
    assert.equal(calls.at(-1)?.command, 'import_local_favorites');
    await assert.rejects(invoke('list_posts', { pad: 'x'.repeat(20 * 1024) }), { code: 'invalid_input' });
    await assert.rejects(invoke('preview_favorite_import', { json: 'x'.repeat(16 * 1024 * 1024 + 1) }), { code: 'invalid_input' });
  } finally {
    if (previous === undefined) delete (globalThis as { window?: unknown }).window;
    else (globalThis as { window?: unknown }).window = previous;
  }
});
