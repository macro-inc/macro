import { describe, expect, it } from 'vitest';
import { moveItem } from '../tab-order';

describe('moveItem', () => {
  const list = ['a', 'b', 'c', 'd'] as const;

  it('moves an item forward', () => {
    expect(moveItem(list, 0, 2)).toEqual(['b', 'c', 'a', 'd']);
  });

  it('moves an item backward', () => {
    expect(moveItem(list, 3, 1)).toEqual(['a', 'd', 'b', 'c']);
  });

  it('moves to the ends', () => {
    expect(moveItem(list, 1, 0)).toEqual(['b', 'a', 'c', 'd']);
    expect(moveItem(list, 1, 3)).toEqual(['a', 'c', 'd', 'b']);
  });

  it('clamps a target past either end', () => {
    expect(moveItem(list, 0, 99)).toEqual(['b', 'c', 'd', 'a']);
    expect(moveItem(list, 3, -5)).toEqual(['d', 'a', 'b', 'c']);
  });

  it('returns the same list when nothing moves', () => {
    expect(moveItem(list, 2, 2)).toBe(list);
    expect(moveItem(list, -1, 2)).toBe(list);
    expect(moveItem(list, 4, 0)).toBe(list);
    expect(moveItem([], 0, 0)).toEqual([]);
  });
});
