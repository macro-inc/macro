import type { TextLayoutInfo, TextPos } from '@core/pptx-engine/types';
import { describe, expect, it } from 'vitest';
import {
  caretSegment,
  extendSelection,
  lineEdge,
  lineIndexOf,
  moveHorizontal,
  moveParagraph,
  moveVertical,
  moveWord,
  paragraphAt,
  positionAt,
  selectionQuads,
  textInRange,
  wordAt,
} from './caret';

/** "Hello world" wrapped after "Hello ", then an empty paragraph. 10pt per char. */
const layout: TextLayoutInfo = {
  transform: [1, 0, 0, 1, 100, 200],
  size: [200, 100],
  paragraphs: ['Hello world', ''],
  lines: [
    {
      paragraph: 0,
      top: 0,
      baseline: 12,
      bottom: 15,
      textTop: 0,
      textBottom: 15,
      stops: [0, 1, 2, 3, 4, 5, 6].map((i) => ({ index: i, x: 5 + i * 10 })),
    },
    {
      paragraph: 0,
      top: 15,
      baseline: 27,
      bottom: 30,
      textTop: 15,
      textBottom: 30,
      stops: [6, 7, 8, 9, 10, 11].map((i) => ({
        index: i,
        x: 5 + (i - 6) * 10,
      })),
    },
    {
      paragraph: 1,
      top: 30,
      baseline: 42,
      bottom: 45,
      textTop: 30,
      textBottom: 45,
      stops: [{ index: 0, x: 5 }],
    },
  ],
  styles: [],
};

describe('caret placement', () => {
  it('puts a wrapped line end on the next line', () => {
    expect(lineIndexOf(layout, { paragraph: 0, offset: 6 })).toBe(1);
    expect(lineIndexOf(layout, { paragraph: 0, offset: 5 })).toBe(0);
    expect(lineIndexOf(layout, { paragraph: 0, offset: 11 })).toBe(1);
    expect(lineIndexOf(layout, { paragraph: 1, offset: 0 })).toBe(2);
  });

  it('maps positions to slide-space segments and back', () => {
    expect(caretSegment(layout, { paragraph: 0, offset: 2 })).toEqual([
      { x: 125, y: 200 },
      { x: 125, y: 215 },
    ]);
    expect(positionAt(layout, { x: 127, y: 205 })).toEqual({
      paragraph: 0,
      offset: 2,
    });
    expect(positionAt(layout, { x: 1000, y: 220 })).toEqual({
      paragraph: 0,
      offset: 11,
    });
    expect(positionAt(layout, { x: 0, y: 900 })).toEqual({
      paragraph: 1,
      offset: 0,
    });
  });
});

describe('caret movement', () => {
  it('crosses paragraph boundaries horizontally', () => {
    expect(moveHorizontal(layout, { paragraph: 0, offset: 11 }, 1)).toEqual({
      paragraph: 1,
      offset: 0,
    });
    expect(moveHorizontal(layout, { paragraph: 1, offset: 0 }, -1)).toEqual({
      paragraph: 0,
      offset: 11,
    });
    expect(moveHorizontal(layout, { paragraph: 0, offset: 0 }, -1)).toEqual({
      paragraph: 0,
      offset: 0,
    });
  });

  it('moves by words', () => {
    expect(moveWord(layout, { paragraph: 0, offset: 0 }, 1)).toEqual({
      paragraph: 0,
      offset: 5,
    });
    expect(moveWord(layout, { paragraph: 0, offset: 5 }, 1)).toEqual({
      paragraph: 0,
      offset: 11,
    });
    expect(moveWord(layout, { paragraph: 0, offset: 11 }, -1)).toEqual({
      paragraph: 0,
      offset: 6,
    });
  });

  it('keeps the goal column vertically', () => {
    const down = moveVertical(layout, { paragraph: 0, offset: 3 }, 1);
    expect(down.pos).toEqual({ paragraph: 0, offset: 9 });
    const up = moveVertical(layout, down.pos, -1, down.goalX);
    expect(up.pos).toEqual({ paragraph: 0, offset: 3 });
    expect(moveVertical(layout, { paragraph: 0, offset: 3 }, -1).pos).toEqual({
      paragraph: 0,
      offset: 0,
    });
  });

  it('finds line edges and words', () => {
    expect(lineEdge(layout, { paragraph: 0, offset: 2 }, true)).toEqual({
      paragraph: 0,
      offset: 5,
    });
    expect(lineEdge(layout, { paragraph: 0, offset: 8 }, false)).toEqual({
      paragraph: 0,
      offset: 6,
    });
    expect(wordAt(layout, { paragraph: 0, offset: 8 })).toEqual([
      { paragraph: 0, offset: 6 },
      { paragraph: 0, offset: 11 },
    ]);
  });
});

describe('selections', () => {
  it('covers each touched line and the paragraph break', () => {
    const quads = selectionQuads(
      layout,
      { paragraph: 0, offset: 4 },
      { paragraph: 1, offset: 0 }
    );
    expect(quads).toHaveLength(2);
    expect(quads[0][0]).toEqual({ x: 145, y: 200 });
    // The last line of paragraph 0 includes a sliver for the break.
    expect(quads[1][1].x).toBe(100 + 55 + 4);
    expect(
      textInRange(
        layout,
        { paragraph: 0, offset: 4 },
        { paragraph: 1, offset: 0 }
      )
    ).toBe('o world\n');
  });

  it('draws nothing for a collapsed range', () => {
    expect(
      selectionQuads(
        layout,
        { paragraph: 0, offset: 3 },
        { paragraph: 0, offset: 3 }
      )
    ).toEqual([]);
  });
});

describe('moving by paragraph', () => {
  it('goes to the start of this paragraph, then the one before', () => {
    expect(moveParagraph(layout, { paragraph: 0, offset: 7 }, -1)).toEqual({
      paragraph: 0,
      offset: 0,
    });
    expect(moveParagraph(layout, { paragraph: 1, offset: 0 }, -1)).toEqual({
      paragraph: 0,
      offset: 0,
    });
  });
  it('goes to the start of the next paragraph, and the end after the last', () => {
    expect(moveParagraph(layout, { paragraph: 0, offset: 3 }, 1)).toEqual({
      paragraph: 1,
      offset: 0,
    });
    expect(moveParagraph(layout, { paragraph: 1, offset: 0 }, 1)).toEqual({
      paragraph: 1,
      offset: 0,
    });
  });
});

describe('selecting by word and paragraph', () => {
  it('selects the whole paragraph a position is in', () => {
    expect(paragraphAt(layout, { paragraph: 0, offset: 8 })).toEqual([
      { paragraph: 0, offset: 0 },
      { paragraph: 0, offset: 11 },
    ]);
  });

  it('grows a double-click selection by whole words in either direction', () => {
    const world: [TextPos, TextPos] = [
      { paragraph: 0, offset: 6 },
      { paragraph: 0, offset: 11 },
    ];
    expect(
      extendSelection(layout, world, { paragraph: 0, offset: 2 }, 'word')
    ).toEqual({
      anchor: { paragraph: 0, offset: 11 },
      focus: { paragraph: 0, offset: 0 },
    });
    expect(
      extendSelection(layout, world, { paragraph: 0, offset: 9 }, 'word')
    ).toEqual({ anchor: world[0], focus: world[1] });
  });

  it('grows a character drag from its anchor to the pointer', () => {
    const at = { paragraph: 0, offset: 3 };
    expect(
      extendSelection(layout, [at, at], { paragraph: 1, offset: 0 }, 'char')
    ).toEqual({ anchor: at, focus: { paragraph: 1, offset: 0 } });
    expect(
      extendSelection(layout, [at, at], { paragraph: 0, offset: 1 }, 'char')
    ).toEqual({ anchor: at, focus: { paragraph: 0, offset: 1 } });
  });

  it('grows a triple-click selection by whole paragraphs', () => {
    const first = paragraphAt(layout, { paragraph: 0, offset: 2 });
    expect(
      extendSelection(layout, first, { paragraph: 1, offset: 0 }, 'paragraph')
    ).toEqual({ anchor: first[0], focus: { paragraph: 1, offset: 0 } });
  });
});

describe('the text a line holds', () => {
  it('bounds the caret and highlight, not the line spacing above it', () => {
    const spaced: TextLayoutInfo = {
      ...layout,
      lines: [{ ...layout.lines[0], top: -10, textTop: 2, textBottom: 15 }],
    };
    expect(caretSegment(spaced, { paragraph: 0, offset: 2 })).toEqual([
      { x: 125, y: 202 },
      { x: 125, y: 215 },
    ]);
    const [quad] = selectionQuads(
      spaced,
      { paragraph: 0, offset: 0 },
      { paragraph: 0, offset: 2 }
    );
    expect(quad.map((p) => p.y)).toEqual([202, 202, 215, 215]);
  });
});

describe('highlights over lines whose text overlaps', () => {
  it('split the overlap between neighbouring lines', () => {
    const tall: TextLayoutInfo = {
      ...layout,
      lines: layout.lines.map((line) => ({
        ...line,
        textTop: line.top + 1,
        textBottom: line.bottom + 3,
      })),
    };
    const quads = selectionQuads(
      tall,
      { paragraph: 0, offset: 0 },
      { paragraph: 0, offset: 11 }
    );
    // Line 1's text reaches 18 and line 2's starts at 16: they meet at 17.
    // The next line isn't highlighted, so line 2 keeps its whole descent.
    expect(quads.map((q) => [q[0].y, q[2].y])).toEqual([
      [201, 217],
      [217, 233],
    ]);
  });

  it('split text that overlaps across a gap between the line boxes', () => {
    // Exact line spacing and paragraph spacing: the boxes are 1pt apart,
    // the text still overlaps by 6pt.
    const gapped: TextLayoutInfo = {
      ...layout,
      lines: [
        { ...layout.lines[0], textTop: -2, textBottom: 19 },
        {
          ...layout.lines[1],
          top: 16,
          bottom: 31,
          textTop: 13,
          textBottom: 33,
        },
      ],
    };
    const quads = selectionQuads(
      gapped,
      { paragraph: 0, offset: 0 },
      { paragraph: 0, offset: 11 }
    );
    expect(quads.map((q) => [q[0].y, q[2].y])).toEqual([
      [198, 216],
      [216, 233],
    ]);
  });

  it('never draw a strip twice when three lines overlap', () => {
    // A small middle line whose text both tall neighbours reach past.
    const line = (paragraph: number, top: number, text: [number, number]) => ({
      paragraph,
      top,
      bottom: top + 15,
      baseline: top + 12,
      textTop: text[0],
      textBottom: text[1],
      stops: [0, 1, 2].map((i) => ({ index: i, x: 5 + i * 10 })),
    });
    const three: TextLayoutInfo = {
      ...layout,
      paragraphs: ['ab', 'cd', 'ef'],
      lines: [
        line(0, 0, [-5, 26]),
        line(1, 15, [18, 22]),
        line(2, 30, [14, 50]),
      ],
    };
    const quads = selectionQuads(
      three,
      { paragraph: 0, offset: 0 },
      { paragraph: 2, offset: 2 }
    );
    // The first line's text meets the middle one's at 22; the last line's
    // reaches up past the middle line, which is covered already.
    expect(quads.map((q) => [q[0].y, q[2].y])).toEqual([
      [195, 222],
      [222, 222],
      [222, 250],
    ]);
  });

  it('split each column on its own', () => {
    // Two columns of two lines; the selection runs from the first column's
    // second line into the second column.
    const line = (paragraph: number, top: number, x: number) => ({
      paragraph,
      top,
      bottom: top + 15,
      baseline: top + 12,
      textTop: top - 1,
      textBottom: top + 18,
      stops: [0, 1, 2].map((i) => ({ index: i, x: x + i * 10 })),
    });
    const columns: TextLayoutInfo = {
      ...layout,
      paragraphs: ['ab', 'cd', 'ef', 'gh'],
      lines: [line(0, 0, 5), line(1, 15, 5), line(2, 0, 105), line(3, 15, 105)],
    };
    const quads = selectionQuads(
      columns,
      { paragraph: 1, offset: 0 },
      { paragraph: 3, offset: 2 }
    );
    // The first column's line keeps its whole extent; the second column's
    // lines meet halfway through their overlap.
    expect(quads.map((q) => [q[0].y, q[2].y])).toEqual([
      [214, 233],
      [199, 216],
      [216, 233],
    ]);
  });

  it('split lines that stack upward too', () => {
    // Mongolian-style text lists its lines from the far side, bottom first.
    const up: TextLayoutInfo = {
      ...layout,
      paragraphs: ['ab', 'cd'],
      lines: [
        {
          ...layout.lines[2],
          paragraph: 0,
          top: 15,
          bottom: 30,
          baseline: 27,
          textTop: 13,
          textBottom: 31,
          stops: [0, 1, 2].map((i) => ({ index: i, x: 5 + i * 10 })),
        },
        {
          ...layout.lines[2],
          paragraph: 1,
          top: 0,
          bottom: 15,
          baseline: 12,
          textTop: -2,
          textBottom: 17,
          stops: [0, 1, 2].map((i) => ({ index: i, x: 5 + i * 10 })),
        },
      ],
    };
    const quads = selectionQuads(
      up,
      { paragraph: 0, offset: 0 },
      { paragraph: 1, offset: 2 }
    );
    // The upper line's text reaches 17 and the lower's starts at 13: 15.
    expect(quads.map((q) => [q[0].y, q[2].y])).toEqual([
      [215, 231],
      [198, 215],
    ]);
  });
});
