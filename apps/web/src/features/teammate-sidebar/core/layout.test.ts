import { describe, expect, it } from 'vitest';
import { TEAMMATE_SIDEBAR_LAYOUT, teammateSidebarWidth } from './layout';

describe('teammateSidebarWidth', () => {
  it('opens at the default width until the person drags it', () => {
    expect(teammateSidebarWidth(undefined)).toBe(TEAMMATE_SIDEBAR_LAYOUT.width);
  });

  it('keeps a dragged width within the bounds', () => {
    expect(teammateSidebarWidth(420)).toBe(420);
    expect(teammateSidebarWidth(100)).toBe(TEAMMATE_SIDEBAR_LAYOUT.min);
    expect(teammateSidebarWidth(2000)).toBe(TEAMMATE_SIDEBAR_LAYOUT.max);
  });

  it('reads a stored value that is not a number as no choice', () => {
    expect(teammateSidebarWidth(Number.NaN)).toBe(
      TEAMMATE_SIDEBAR_LAYOUT.width
    );
  });
});
