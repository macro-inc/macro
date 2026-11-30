import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createStickyDisplacement } from './create-sticky-displacement';

describe.each([
  { width: 600, spacer: 0, tabsHeight: 48 },
  { width: 720, spacer: 4, tabsHeight: 48 },
  { width: 1224, spacer: 8, tabsHeight: 48 },
  { width: 1441, spacer: 12, tabsHeight: 64 },
])('Changes toolbar geometry at $width px', ({ width, spacer, tabsHeight }) => {
  it('scrolls naturally to the pinned tabs and paints only after displacement', () => {
    const scroller = document.createElement('div');
    const marker = document.createElement('div');
    const toolbar = document.createElement('div');
    toolbar.style.position = 'sticky';
    // The inset is the measured tab row, not the responsive spacer below it.
    toolbar.style.top = `${tabsHeight}px`;
    scroller.append(marker, toolbar);
    document.body.append(scroller);
    const viewportTop = 100;
    const border = 2;
    const pinnedBottom = viewportTop + border + tabsHeight;
    let naturalTop = pinnedBottom + 120 + spacer;
    let paintedTop = naturalTop;
    Object.defineProperty(scroller, 'clientTop', { value: border });
    scroller.getBoundingClientRect = () =>
      new DOMRect(0, viewportTop, width, 600);
    marker.getBoundingClientRect = () => new DOMRect(0, naturalTop, width, 0);
    toolbar.getBoundingClientRect = () => new DOMRect(0, paintedTop, width, 48);
    const root = createRoot((dispose) => ({
      dispose,
      stuck: createStickyDisplacement(
        () => toolbar,
        () => scroller,
        () => marker,
        () => []
      ),
    }));
    try {
      expect(root.stuck()).toBe(false);
      naturalTop = pinnedBottom + 1;
      paintedTop = naturalTop;
      scroller.dispatchEvent(new Event('scroll'));
      expect(root.stuck()).toBe(false);
      // Equality at natural rest is not sticky displacement.
      naturalTop = pinnedBottom;
      paintedTop = naturalTop;
      scroller.dispatchEvent(new Event('scroll'));
      expect(root.stuck()).toBe(false);
      naturalTop = pinnedBottom - 1;
      paintedTop = pinnedBottom;
      scroller.dispatchEvent(new Event('scroll'));
      expect(root.stuck()).toBe(true);
      // The sticky parent's bottom constraint can move the bar off its inset.
      paintedTop = pinnedBottom - 4;
      scroller.dispatchEvent(new Event('scroll'));
      expect(root.stuck()).toBe(false);
      root.dispose();
      naturalTop = pinnedBottom + 120;
      scroller.dispatchEvent(new Event('scroll'));
      expect(root.stuck()).toBe(false);
    } finally {
      root.dispose();
      scroller.remove();
    }
  });
});

it('uses the phone pager inset rather than a desktop tab height', () => {
  const scroller = document.createElement('div');
  const marker = document.createElement('div');
  const toolbar = document.createElement('div');
  toolbar.style.position = 'sticky';
  toolbar.style.top = '104px';
  scroller.append(marker, toolbar);
  document.body.append(scroller);
  let naturalTop = 220;
  let paintedTop = 220;
  scroller.getBoundingClientRect = () => new DOMRect(0, 100, 390, 600);
  marker.getBoundingClientRect = () => new DOMRect(0, naturalTop, 390, 0);
  toolbar.getBoundingClientRect = () => new DOMRect(0, paintedTop, 390, 48);
  const root = createRoot((dispose) => ({
    dispose,
    stuck: createStickyDisplacement(
      () => toolbar,
      () => scroller,
      () => marker,
      () => []
    ),
  }));
  try {
    expect(root.stuck()).toBe(false);
    naturalTop = 203;
    paintedTop = 204;
    scroller.dispatchEvent(new Event('scroll'));
    expect(root.stuck()).toBe(true);
    toolbar.style.top = '120px';
    window.dispatchEvent(new Event('resize'));
    expect(root.stuck()).toBe(false);
  } finally {
    root.dispose();
    scroller.remove();
  }
});
