import { describe, expect, it } from 'vitest';
import { readDesignNotes, STICKY_FILLS, STICKY_INK } from './design-notes';

describe('readDesignNotes', () => {
  it('sets a title in its own size, colour and widest run', () => {
    expect(
      readDesignNotes({
        heading: {
          kind: 'title1',
          text: 'Recording control',
          x: 0,
          y: -300,
          maxW: 2160,
        },
        small: { kind: 'title1', text: 'Small', size: 's', color: 'red' },
      })
    ).toEqual([
      {
        kind: 'title',
        text: 'Recording control',
        x: 0,
        y: -300,
        fontSize: 72,
        maxWidth: 2160,
        italic: false,
        color: undefined,
      },
      {
        kind: 'title',
        text: 'Small',
        x: 0,
        y: 0,
        fontSize: 14,
        maxWidth: undefined,
        italic: false,
        color: '#C62828',
      },
    ]);
  });

  it('makes a note without a kind a sticky note on its paper', () => {
    expect(
      readDesignNotes({
        plain: { text: 'Yellow\nby default', x: 2240, y: 0, w: 400 },
        styled: { text: 'Big', fill: 'blue', size: 20, bold: true },
      })
    ).toEqual([
      {
        kind: 'sticky',
        text: 'Yellow\nby default',
        x: 2240,
        y: 0,
        width: 400,
        fontSize: 14,
        bold: false,
        italic: false,
        fill: STICKY_FILLS.yellow,
        color: STICKY_INK,
      },
      {
        kind: 'sticky',
        text: 'Big',
        x: 0,
        y: 0,
        width: 240,
        fontSize: 20,
        bold: true,
        italic: false,
        fill: STICKY_FILLS.blue,
        color: STICKY_INK,
      },
    ]);
  });

  it('leaves out drawings, empty notes and colours it does not know', () => {
    const notes = readDesignNotes({
      box: { kind: 'rect', text: 'Drawn by hand' },
      empty: { text: '  ' },
      odd: { text: 'Odd', fill: 'constructor', size: 'huge' },
    });
    expect(notes).toHaveLength(1);
    expect(notes[0]).toMatchObject({
      fill: STICKY_FILLS.yellow,
      fontSize: 14,
    });
  });
});
