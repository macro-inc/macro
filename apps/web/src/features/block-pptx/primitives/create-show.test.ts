import type { DeckOutline } from '@core/pptx-engine/types';
import { createComputed, createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { formatElapsed } from '../components/presenter-view';
import { createShow } from './create-show';

const deck = (hidden: boolean[]): DeckOutline =>
  ({
    width: 960,
    height: 540,
    masters: [],
    slides: hidden.map((h, index) => ({
      id: 256 + index,
      index,
      layout: 'Blank',
      background: { kind: 'none', own: false },
      hidden: h,
      shapes: [],
    })),
    layouts: [],
    themeColors: [],
    tableStyles: [],
  }) as DeckOutline;

const key = (k: string) => new KeyboardEvent('keydown', { key: k });

/** Draws the current slide at once, as the show canvas reports it. */
const drawing = (show: ReturnType<typeof createShow>) => {
  createComputed(() => show.shown(show.index()));
  return show;
};

describe('slide show', () => {
  it('skips hidden slides, ends, and exits past the end', () => {
    const onExit = vi.fn();
    createRoot((dispose) => {
      const show = drawing(
        createShow({
          deck: () => deck([false, true, false]),
          start: 0,
          onExit,
        })
      );
      show.go(1);
      expect(show.index()).toBe(2);
      show.go(1);
      expect(show.ended()).toBe(true);
      show.go(-1);
      expect(show.ended()).toBe(false);
      show.go(1);
      show.go(1);
      expect(onExit).toHaveBeenCalledWith(2);
      dispose();
    });
  });

  it('jumps to a typed slide number and toggles black and white', () => {
    createRoot((dispose) => {
      const show = drawing(
        createShow({
          deck: () => deck([false, false, false, false]),
          start: 0,
          onExit: () => {},
        })
      );
      expect(show.onKey(key('3'))).toBe(true);
      show.onKey(key('Enter'));
      expect(show.index()).toBe(2);
      show.onKey(key('b'));
      expect(show.screen()).toBe('black');
      show.onKey(key('w'));
      expect(show.screen()).toBe('white');
      show.onKey(key('ArrowLeft'));
      expect(show.screen()).toBe('slide');
      expect(show.index()).toBe(1);
      expect(show.onKey(key('x'))).toBe(false);
      dispose();
    });
  });

  it('follows links to slides, jumps, and addresses', () => {
    const onExit = vi.fn();
    createRoot((dispose) => {
      const show = createShow({
        deck: () => deck([false, true, false, false]),
        start: 0,
        onExit,
      });
      // A link to a hidden slide shows it, as in PowerPoint.
      expect(show.follow('#slide=257')).toBeUndefined();
      expect(show.index()).toBe(1);
      // Next and previous skip hidden slides, like the show keys.
      show.follow('#previousslide');
      expect(show.index()).toBe(0);
      show.follow('#nextslide');
      expect(show.index()).toBe(2);
      show.follow('#lastslideviewed');
      expect(show.index()).toBe(0);
      show.follow('#lastslide');
      expect(show.index()).toBe(3);
      show.follow('#nextslide');
      expect(show.ended()).toBe(true);
      expect(show.follow('https://macro.com')).toBe('https://macro.com');
      expect(show.follow('javascript:alert(1)')).toBeUndefined();
      expect(onExit).not.toHaveBeenCalled();
      show.follow('#endshow');
      expect(onExit).toHaveBeenCalledWith(3);
      dispose();
    });
  });

  it('holds a move pressed before the slide is drawn until it is', () => {
    createRoot((dispose) => {
      const show = createShow({
        deck: () => deck([false, false, false]),
        start: 0,
        onExit: () => {},
      });
      // Next before the first slide is drawn waits for it, so the
      // transition into the second slide starts from the first.
      show.go(1);
      expect(show.index()).toBe(0);
      show.shown(0);
      expect(show.index()).toBe(1);
      // A second press while a slide still draws goes on at once.
      show.go(1);
      expect(show.index()).toBe(1);
      show.go(1);
      expect(show.index()).toBe(2);
      // A jump drops a waiting move.
      show.shown(2);
      show.go(-1);
      expect(show.index()).toBe(1);
      show.go(1);
      show.onKey(key('Home'));
      show.shown(0);
      expect(show.index()).toBe(0);
      dispose();
    });
  });

  it('formats the presenter timer', () => {
    expect(formatElapsed(65_000)).toBe('01:05');
    expect(formatElapsed(3_725_000)).toBe('1:02:05');
  });
});
