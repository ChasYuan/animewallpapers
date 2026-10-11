import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseTagSearch, formatTagSearch } from '../src/lib/search.ts';

test('标签与排除规范化、去重和空查询', () => {
  assert.deepEqual(parseTagSearch(' tattoo  -scenic tattoo '), { tags: ['tattoo'], excludedTags: ['scenic'] });
  assert.equal(formatTagSearch(parseTagSearch('b a')), 'a b');
  assert.deepEqual(parseTagSearch('  '), { tags: [], excludedTags: [] });
});
test('阻止分级覆盖、特殊语法、冲突和未验证组合', () => {
  for (const input of ['rating:explicit', '-rating:safe', 'foo*', '~foo', 'a -a', 'a b c', '-', '--foo', 'a\\b', '"foo"']) assert.throws(() => parseTagSearch(input));
});
test('Unicode、括号与标签字节边界', () => {
  assert.equal(parseTagSearch('fortune×world abby_(wuthering_waves)').tags.length, 2);
  assert.equal(parseTagSearch('a'.repeat(128)).tags[0].length, 128);
  assert.throws(() => parseTagSearch('猫'.repeat(43)));
});
