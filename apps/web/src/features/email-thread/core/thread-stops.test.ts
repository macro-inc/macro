// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import {
  adjacentStop,
  bottomCardIndex,
  nextThreadStop,
  shownStops,
  stepOverComposer,
  type ThreadStop,
  threadStopFromHover,
} from './thread-stops';

const message = (index: number): ThreadStop => ({ kind: 'message', index });

describe('shownStops', () => {
  it('inserts the chip after the first card when the middle is collapsed', () => {
    expect(
      shownStops({ length: 6, showMiddle: false, composerAfter: 5 })
    ).toEqual([
      { kind: 'title' },
      message(0),
      { kind: 'hidden-chip' },
      message(4),
      message(5),
      { kind: 'composer' },
    ]);
  });

  it('lists newest first from the top, the chip above the oldest card', () => {
    expect(
      shownStops({
        length: 6,
        showMiddle: false,
        composerAfter: 5,
        order: 'newest',
      })
    ).toEqual([
      { kind: 'title' },
      message(5),
      { kind: 'composer' },
      message(4),
      { kind: 'hidden-chip' },
      message(0),
    ]);
  });

  it('lands the first arrow down on the newest card when newest is first', () => {
    const stops = shownStops({ length: 3, showMiddle: true, order: 'newest' });
    expect(bottomCardIndex(stops)).toBe(0);
    expect(
      nextThreadStop({
        stops,
        keyboard: undefined,
        hover: undefined,
        dir: 'next',
      })
    ).toEqual(message(2));
    expect(adjacentStop(stops, message(2), 'next')).toEqual(message(1));
  });

  it('puts the composer after the card its reply sits in', () => {
    expect(
      shownStops({ length: 3, showMiddle: true, composerAfter: 1 })
    ).toEqual([
      { kind: 'title' },
      message(0),
      message(1),
      { kind: 'composer' },
      message(2),
    ]);
  });

  it('lists every card once the middle is open', () => {
    expect(shownStops({ length: 6, showMiddle: true })).toEqual([
      { kind: 'title' },
      message(0),
      message(1),
      message(2),
      message(3),
      message(4),
      message(5),
    ]);
  });

  it('keeps the hidden run of the opened messages and stops at mail that arrived', () => {
    expect(
      shownStops({ length: 8, openedLength: 6, showMiddle: false })
    ).toEqual([
      { kind: 'title' },
      message(0),
      { kind: 'hidden-chip' },
      message(4),
      message(5),
      message(6),
      message(7),
    ]);
  });
});

describe('adjacentStop', () => {
  const collapsed = shownStops({
    length: 6,
    showMiddle: false,
    composerAfter: 5,
  });

  it('treats the chip as the stop after the first card', () => {
    expect(adjacentStop(collapsed, message(0), 'next')).toEqual({
      kind: 'hidden-chip',
    });
    expect(adjacentStop(collapsed, { kind: 'hidden-chip' }, 'prev')).toEqual(
      message(0)
    );
  });

  it('treats the chip as the stop before the penultimate card', () => {
    expect(adjacentStop(collapsed, message(4), 'prev')).toEqual({
      kind: 'hidden-chip',
    });
    expect(adjacentStop(collapsed, { kind: 'hidden-chip' }, 'next')).toEqual(
      message(4)
    );
  });

  it('walks the last shown cards and the composer', () => {
    expect(adjacentStop(collapsed, message(4), 'next')).toEqual(message(5));
    expect(adjacentStop(collapsed, message(5), 'next')).toEqual({
      kind: 'composer',
    });
    expect(adjacentStop(collapsed, message(0), 'prev')).toEqual({
      kind: 'title',
    });
  });

  it('steps into the first revealed middle card once open', () => {
    const opened = shownStops({ length: 6, showMiddle: true });
    expect(adjacentStop(opened, message(0), 'next')).toEqual(message(1));
    expect(adjacentStop(opened, message(1), 'prev')).toEqual(message(0));
    expect(adjacentStop(opened, message(5), 'prev')).toEqual(message(4));
  });
});

describe('threadStopFromHover', () => {
  const ids = ['a', 'b', 'c'];

  it('maps a hovered card id to its index', () => {
    expect(threadStopFromHover({ kind: 'message', id: 'b' }, ids)).toEqual(
      message(1)
    );
  });

  it('maps the hidden chip and ignores unknown ids', () => {
    expect(threadStopFromHover({ kind: 'hidden-chip' }, ids)).toEqual({
      kind: 'hidden-chip',
    });
    expect(threadStopFromHover({ kind: 'message', id: 'missing' }, ids)).toBe(
      undefined
    );
    expect(threadStopFromHover(undefined, ids)).toBe(undefined);
  });
});

describe('nextThreadStop', () => {
  const stops = shownStops({
    length: 6,
    showMiddle: false,
    composerAfter: 5,
  });

  it('steps off the hovered card when nothing is keyboard-selected', () => {
    expect(
      nextThreadStop({
        stops,
        keyboard: undefined,
        hover: message(0),
        dir: 'next',
      })
    ).toEqual({ kind: 'hidden-chip' });
    expect(
      nextThreadStop({
        stops,
        keyboard: undefined,
        hover: message(0),
        dir: 'prev',
      })
    ).toEqual({ kind: 'title' });
  });

  it('prefers the keyboard cursor over hover', () => {
    expect(
      nextThreadStop({
        stops,
        keyboard: message(5),
        hover: message(0),
        dir: 'prev',
      })
    ).toEqual(message(4));
  });

  it('enters from the ends when there is no cursor and no hover', () => {
    expect(
      nextThreadStop({
        stops,
        keyboard: undefined,
        hover: undefined,
        dir: 'next',
      })
    ).toEqual(message(0));
    expect(
      nextThreadStop({
        stops,
        keyboard: undefined,
        hover: undefined,
        dir: 'prev',
      })
    ).toEqual(message(5));
  });
});

describe('stepOverComposer', () => {
  // A reply open on the middle of three messages.
  const stops = shownStops({ length: 3, showMiddle: true, composerAfter: 1 });
  const composer: ThreadStop = { kind: 'composer' };

  it.each([
    ['n', 'next', message(2)],
    ['p', 'prev', message(1)],
    [undefined, 'next', message(2)],
  ] as const)('steps a %s key over the open reply', (key, dir, landing) => {
    expect(stepOverComposer(stops, composer, dir, key)).toEqual(landing);
  });

  it.each(['ArrowDown', 'ArrowUp'])(
    'stops an %s key in the open reply',
    (key) => {
      expect(stepOverComposer(stops, composer, 'next', key)).toEqual(composer);
    }
  );

  it('leaves the reply at the end of the thread with nothing past it', () => {
    const bottom = shownStops({
      length: 2,
      showMiddle: true,
      composerAfter: 1,
    });
    expect(stepOverComposer(bottom, composer, 'next', 'n')).toBeUndefined();
  });
});
