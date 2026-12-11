import { describe, expect, it } from 'vitest';
import {
  fitHoverMenuLevel,
  hoverMenuLayout,
  MAX_HOVER_MENU_LEVEL,
} from './hover-menu-layout';

describe('hoverMenuLayout', () => {
  it('keeps everything on the toolbar at level 0', () => {
    const layout = hoverMenuLayout(0, 3);
    expect([...layout.overflow]).toEqual([]);
    expect(layout.quickReactions).toBe(3);
    expect(layout.timestamp).toBe(true);
  });

  it('moves copy, edit and delete into the menu first', () => {
    const layout = hoverMenuLayout(1, 3);
    expect([...layout.overflow].sort()).toEqual(
      ['copy-link', 'copy-message-text', 'delete', 'edit'].sort()
    );
    expect(layout.quickReactions).toBe(3);
    expect(layout.timestamp).toBe(true);
  });

  it('then moves task and chat, keeping reactions and time', () => {
    const layout = hoverMenuLayout(2, 3);
    expect(layout.overflow.has('create-task')).toBe(true);
    expect(layout.overflow.has('chat')).toBe(true);
    expect(layout.quickReactions).toBe(3);
    expect(layout.timestamp).toBe(true);
  });

  it('then trims quick reactions to one, whatever their count', () => {
    expect(hoverMenuLayout(3, 3).quickReactions).toBe(1);
    expect(hoverMenuLayout(3, 5).quickReactions).toBe(1);
    expect(hoverMenuLayout(3, 0).quickReactions).toBe(0);
    expect(hoverMenuLayout(3, 3).timestamp).toBe(true);
  });

  it('drops the time last', () => {
    expect(hoverMenuLayout(4, 3).timestamp).toBe(false);
  });
});

describe('fitHoverMenuLevel', () => {
  const widths = [440, 360, 300, 240, 200];
  const measure = (level: number) => widths[level]!;

  it('picks the first level that fits the available width', () => {
    expect(fitHoverMenuLevel(measure, 600)).toBe(0);
    expect(fitHoverMenuLevel(measure, 440)).toBe(0);
    expect(fitHoverMenuLevel(measure, 439)).toBe(1);
    expect(fitHoverMenuLevel(measure, 304)).toBe(2);
    expect(fitHoverMenuLevel(measure, 240)).toBe(3);
  });

  it('stops at the last level when nothing fits', () => {
    expect(fitHoverMenuLevel(measure, 100)).toBe(MAX_HOVER_MENU_LEVEL);
  });
});
