import { expect, it } from 'vitest';
import { deepEqual, keepEqualItems } from './compareUtils';

it('compares dates by the instant they hold', () => {
  expect(
    deepEqual(
      { viewedAt: new Date('2026-09-26T12:00:00Z') },
      { viewedAt: new Date('2026-09-26T12:00:00Z') }
    )
  ).toBe(true);
  expect(
    deepEqual(
      { viewedAt: new Date('2026-09-26T12:00:00Z') },
      { viewedAt: new Date('2026-09-27T12:00:00Z') }
    )
  ).toBe(false);
  expect(
    deepEqual(
      { viewedAt: new Date('2026-09-26T12:00:00Z') },
      { viewedAt: '2026-09-26T12:00:00.000Z' }
    )
  ).toBe(false);
});

it('compares maps and sets by their contents', () => {
  expect(deepEqual(new Map([['a', 1]]), new Map([['a', 1]]))).toBe(true);
  expect(deepEqual(new Map([['a', 1]]), new Map([['a', 2]]))).toBe(false);
  expect(deepEqual(new Map([['a', 1]]), new Map())).toBe(false);
  expect(deepEqual(new Set(['a']), new Set(['a']))).toBe(true);
  expect(deepEqual(new Set(['a']), new Set(['b']))).toBe(false);
  expect(deepEqual(new Map(), {})).toBe(false);
});

it('keeps equal items and the list that holds only them', () => {
  const first = { id: 'a', name: 'General', tags: ['x'] };
  const second = { id: 'b', name: 'Random', tags: [] };
  const previous = [first, second];

  const copies = [
    { id: 'a', name: 'General', tags: ['x'] },
    { id: 'b', name: 'Random', tags: [] },
  ];
  expect(keepEqualItems(previous, copies)).toBe(previous);

  const renamed = { id: 'b', name: 'Renamed', tags: [] };
  const next = keepEqualItems(previous, [{ ...first }, renamed]);
  expect(next).not.toBe(previous);
  expect(next[0]).toBe(first);
  expect(next[1]).toBe(renamed);

  expect(keepEqualItems(previous, [second, first])).toEqual([second, first]);
  expect(keepEqualItems(previous, [second, first])).not.toBe(previous);
});
