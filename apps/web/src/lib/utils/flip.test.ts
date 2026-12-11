import { describe, expect, it } from 'vitest';
import { flipDestinations, flipOffsets } from './flip';

describe('flipOffsets', () => {
  it('starts an element that moved at its old position', () => {
    const first = new Map([['row', { x: 10, y: 100 }]]);
    const last = new Map([['row', { x: 10, y: 144 }]]);

    expect([...flipOffsets(first, last)]).toEqual([['row', { x: 0, y: -44 }]]);
  });

  it('leaves out an element that is new, gone, or where it was', () => {
    const first = new Map([
      ['gone', { x: 0, y: 0 }],
      ['still', { x: 0, y: 44 }],
    ]);
    const last = new Map([
      ['still', { x: 0.2, y: 44 }],
      ['new', { x: 0, y: 88 }],
    ]);

    expect(flipOffsets(first, last).size).toBe(0);
  });

  it('offsets an element inside a keyed element only by what it moved inside it', () => {
    // The row went down one row, and its content one indent step in.
    const first = new Map([
      ['row', { x: 0, y: 100 }],
      ['row:content', { x: 40, y: 110 }],
    ]);
    const last = new Map([
      ['row', { x: 0, y: 144 }],
      ['row:content', { x: 68, y: 154, parentKey: 'row' }],
    ]);

    expect([...flipOffsets(first, last)]).toEqual([
      ['row', { x: 0, y: -44 }],
      ['row:content', { x: -28, y: 0 }],
    ]);
  });

  it('offsets an element fully when the element it sits in was not there before', () => {
    const first = new Map([['content', { x: 40, y: 110 }]]);
    const last = new Map([
      ['row', { x: 0, y: 144 }],
      ['content', { x: 40, y: 154, parentKey: 'row' }],
    ]);

    expect([...flipOffsets(first, last)]).toEqual([
      ['content', { x: 0, y: -44 }],
    ]);
  });
});

describe('flipDestinations', () => {
  it('measures an element inside a keyed element from that element', () => {
    const last = new Map([
      ['row', { x: 0, y: 144 }],
      ['row:content', { x: 68, y: 154, parentKey: 'row' }],
    ]);

    expect([...flipDestinations(last)]).toEqual([
      ['row', { x: 0, y: 144 }],
      ['row:content', { x: 68, y: 10 }],
    ]);
  });

  it('gives the same destination to content whose row alone moved', () => {
    const content = (rowY: number) =>
      flipDestinations(
        new Map([
          ['row', { x: 0, y: rowY }],
          ['row:content', { x: 68, y: rowY + 10, parentKey: 'row' }],
        ])
      ).get('row:content');

    expect(content(188)).toEqual(content(144));
  });
});
