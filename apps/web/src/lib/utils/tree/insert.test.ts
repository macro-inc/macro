import { describe, expect, it } from 'vitest';
import { subtreeEndIndex } from './insert';

// a > (a1 > a1x, a2), b
const ROWS = [
  { id: 'a', depth: 0 },
  { id: 'a1', depth: 1 },
  { id: 'a1x', depth: 2 },
  { id: 'a2', depth: 1 },
  { id: 'b', depth: 0 },
];
describe('subtreeEndIndex', () => {
  it('ends a subtree at the next row that is not nested under the row', () => {
    expect(subtreeEndIndex(ROWS, 0)).toBe(4);
    expect(subtreeEndIndex(ROWS, 1)).toBe(3);
  });

  it('ends at the next row for a row with nothing under it, and at the end of the list', () => {
    expect(subtreeEndIndex(ROWS, 2)).toBe(3);
    expect(subtreeEndIndex(ROWS, 4)).toBe(5);
  });
});
