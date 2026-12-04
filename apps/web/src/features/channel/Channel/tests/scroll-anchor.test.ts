import type { VirtualItem } from '@tanstack/solid-virtual';
import { describe, expect, it } from 'vitest';
import { pickScrollAnchor } from '../scroll-anchor';

const row = (key: string, start: number, size = 100): VirtualItem => ({
  key,
  index: 0,
  start,
  end: start + size,
  size,
  lane: 0,
});

// message-a | activity-1 activity-2 (in view) | message-b
const ROWS = [
  row('message-a', 0),
  row('activity-1', 100),
  row('activity-2', 200),
  row('message-b', 330),
];
const VIEWPORT = { top: 120, bottom: 300 };
const isMessage = (key: string) => key.startsWith('message-');
const visible = ROWS.filter(
  (item) => item.end > VIEWPORT.top && item.start < VIEWPORT.bottom
);

describe('pickScrollAnchor', () => {
  it('anchors on the first anchorable row in view', () => {
    const rows = [row('message-a', 0), row('message-b', 100)];
    expect(
      pickScrollAnchor(rows, () => rows, { top: 50, bottom: 300 }, isMessage)
        ?.key
    ).toBe('message-a');
  });

  it('anchors on the nearest message when only other rows are in view', () => {
    // message-a ends 20px above the view, message-b starts 30px below it.
    expect(
      pickScrollAnchor(visible, () => ROWS, VIEWPORT, isMessage)?.key
    ).toBe('message-a');
    expect(
      pickScrollAnchor(
        visible,
        () => ROWS,
        { top: 160, bottom: 320 },
        isMessage
      )?.key
    ).toBe('message-b');
  });

  it('has no anchor when no row is anchorable', () => {
    expect(
      pickScrollAnchor(
        visible,
        () => ROWS,
        VIEWPORT,
        () => false
      )
    ).toBeUndefined();
  });
});
