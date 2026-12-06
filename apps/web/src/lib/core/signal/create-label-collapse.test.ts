import { describe, expect, it } from 'vitest';
import {
  changesContent,
  collapseUntilFits,
  restoreWhileFits,
} from './create-label-collapse';

describe('collapseUntilFits', () => {
  const fitAt = (needed: number) => {
    let current = 0;
    const applied: number[] = [];
    const count = collapseUntilFits(
      3,
      (next) => {
        current = next;
        applied.push(next);
      },
      () => current >= needed
    );
    return { count, applied, current };
  };

  it('keeps every label when the row already fits', () => {
    expect(fitAt(0)).toEqual({ count: 0, applied: [0], current: 0 });
  });

  it('collapses one label at a time until the row fits', () => {
    expect(fitAt(2)).toEqual({ count: 2, applied: [0, 1, 2], current: 2 });
  });

  it('collapses every label when even that does not fit', () => {
    expect(fitAt(9)).toEqual({ count: 3, applied: [0, 1, 2, 3], current: 3 });
  });
});

describe('restoreWhileFits', () => {
  // Widths each label adds back when shown, in a row with `room` to spare.
  const restore = (room: number, widths: Record<string, number>) => {
    let shown = new Set<string>();
    const result = restoreWhileFits(
      Object.keys(widths),
      (next) => {
        shown = new Set(next);
      },
      () => [...shown].reduce((sum, id) => sum + widths[id], 0) <= room
    );
    return { result: [...result].sort(), shown: [...shown].sort() };
  };

  it('brings back the latest collapse first while the row fits', () => {
    expect(restore(100, { a: 60, b: 50, c: 80 })).toEqual({
      result: ['c'],
      shown: ['c'],
    });
  });

  it('keeps trying earlier ones after a later one does not fit', () => {
    expect(restore(100, { a: 40, b: 50, c: 120 })).toEqual({
      result: ['a', 'b'],
      shown: ['a', 'b'],
    });
  });

  it('brings back nothing when there is no room', () => {
    expect(restore(0, { a: 10 })).toEqual({ result: [], shown: [] });
  });
});

describe('changesContent', () => {
  const changes = (change: (row: HTMLElement) => void) => {
    const row = document.createElement('div');
    row.append(document.createElement('button'), document.createTextNode(''));
    const observer = new MutationObserver(() => {});
    observer.observe(row, { childList: true, subtree: true });
    change(row);
    const records = observer.takeRecords();
    observer.disconnect();
    return records.some(changesContent);
  };

  it('ignores the empty text node a portal leaves as it opens and closes', () => {
    expect(changes((row) => row.append(document.createTextNode('')))).toBe(
      false
    );
    expect(changes((row) => row.lastChild?.remove())).toBe(false);
    expect(changes((row) => row.append(document.createComment('')))).toBe(
      false
    );
  });

  it('reports controls and text that come and go', () => {
    expect(changes((row) => row.append(document.createElement('span')))).toBe(
      true
    );
    expect(changes((row) => row.firstChild?.remove())).toBe(true);
    expect(changes((row) => row.append(document.createTextNode('New')))).toBe(
      true
    );
  });
});
