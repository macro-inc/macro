import {
  computePosition,
  platform as domPlatform,
  type Platform,
  type Rect,
} from '@floating-ui/dom';
import { describe, expect, it } from 'vitest';
import {
  type HoverActionsPlacement,
  hoverActionsMiddleware,
} from './hover-actions-position';

// One coordinate space for the list content: the scroll viewport shows
// y 0..600, and the toolbar is 32px tall.
const VIEWPORT: Rect = { x: 0, y: 0, width: 500, height: 600 };
const TOOLBAR = { width: 240, height: 32 };

async function placeToolbar(
  row: Rect,
  placement: HoverActionsPlacement,
  viewport: Rect = VIEWPORT
) {
  let availableWidth = Number.POSITIVE_INFINITY;
  // The DOM platform, measuring fixed rects instead of laid-out elements.
  const platform: Platform = {
    ...domPlatform,
    getElementRects: () => ({
      reference: row,
      floating: { x: 0, y: 0, ...TOOLBAR },
    }),
    getClippingRect: () => viewport,
    getDimensions: () => TOOLBAR,
  };
  const position = await computePosition(
    document.createElement('div'),
    document.createElement('div'),
    {
      placement: 'top-end',
      platform,
      middleware: hoverActionsMiddleware(placement, viewport, (width) => {
        availableWidth = width;
      }),
    }
  );
  return {
    left: position.x,
    top: position.y,
    bottom: position.y + TOOLBAR.height,
    availableWidth,
  };
}

const rowBottom = (row: Rect) => row.y + row.height;

describe('hoverActionsMiddleware', () => {
  it('floats a grouped message toolbar above the message when its top is in view', async () => {
    const row = { x: 0, y: 200, width: 500, height: 60 };

    const toolbar = await placeToolbar(row, 'above');

    expect(toolbar.bottom).toBe(row.y);
  });

  it('centers a header message toolbar on its top edge when its top is in view', async () => {
    const row = { x: 0, y: 200, width: 500, height: 60 };

    const toolbar = await placeToolbar(row, 'straddle');

    expect(toolbar.top).toBe(row.y - TOOLBAR.height / 2);
  });

  it.each<HoverActionsPlacement>(['above', 'straddle'])(
    'keeps a %s toolbar on a tall message whose top is scrolled away, in view and off the next message',
    async (placement) => {
      // Top 300px above the viewport, bottom 100px into it.
      const row = { x: 0, y: -300, width: 500, height: 400 };

      const toolbar = await placeToolbar(row, placement);

      expect(toolbar.top).toBeGreaterThanOrEqual(VIEWPORT.y);
      expect(toolbar.bottom).toBeLessThanOrEqual(rowBottom(row));
    }
  );

  it('never moves the toolbar past the bottom of a message that is almost scrolled away', async () => {
    // Only the message's last 20px are in view: shorter than the toolbar.
    const row = { x: 0, y: -380, width: 500, height: 400 };

    const toolbar = await placeToolbar(row, 'above');

    expect(toolbar.bottom).toBeLessThanOrEqual(rowBottom(row));
  });

  it('lifts the toolbar into view, still touching its message, when the message starts at the bottom of the list', async () => {
    // Only the message's first 5px are in view.
    const row = { x: 0, y: 595, width: 500, height: 60 };

    const toolbar = await placeToolbar(row, 'straddle');

    expect(toolbar.bottom).toBeLessThanOrEqual(VIEWPORT.y + VIEWPORT.height);
    expect(toolbar.bottom).toBeGreaterThanOrEqual(row.y);
  });

  it('keeps the toolbar off the next message when a short message sits at the top of the list', async () => {
    // Shorter than the toolbar, top in view: the toolbar may lose a few px
    // at the edge, but never moves onto the next message.
    const row = { x: 0, y: 0, width: 500, height: 24 };

    const toolbar = await placeToolbar(row, 'above');

    expect(toolbar.bottom).toBeLessThanOrEqual(rowBottom(row));
  });

  it('keeps the toolbar inside a list narrower than the toolbar', async () => {
    const narrow = { x: 0, y: 0, width: 200, height: 600 };
    const row = { x: 0, y: 200, width: 200, height: 60 };

    const toolbar = await placeToolbar(row, 'above', narrow);

    expect(toolbar.left).toBeGreaterThanOrEqual(narrow.x);
    expect(toolbar.left + toolbar.availableWidth).toBeLessThanOrEqual(
      narrow.x + narrow.width
    );
  });
});
