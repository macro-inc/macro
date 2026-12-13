import { expect, it } from 'vitest';
import { sortByRecent, withRecent } from './recent-properties';

it('puts a property used again first, once', () => {
  expect(withRecent(['a', 'b', 'c'], 'c')).toEqual(['c', 'a', 'b']);
  expect(withRecent(['a', 'b'], 'z', 2)).toEqual(['z', 'a']);
});

it('lists recent properties first and keeps the rest in order', () => {
  const items = ['a', 'b', 'c', 'd'].map((id) => ({ id }));
  expect(sortByRecent(items, ['c', 'a']).map((item) => item.id)).toEqual([
    'c',
    'a',
    'b',
    'd',
  ]);
});
