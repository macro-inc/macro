import { describe, expect, it } from 'vitest';
import {
  canvasPixelBudget,
  PHONE_MAX_OUTPUT_SCALE,
  pagesToRelease,
  pdfRenderBudget,
  platformCapReached,
  TOUCH_RENDERED_PAGES,
} from './render-budget';

const range = (from: number, to: number) =>
  Array.from({ length: to - from + 1 }, (_, index) => from + index);

/** Reads a document page by page, as pdf.js draws it, releasing what the budget says. */
function readThrough(pages: number, limit: number) {
  let drawn: number[] = [];
  let most = 0;
  for (let top = 1; top < pages; top++) {
    const visible = new Set([top, top + 1]);
    drawn = [...new Set([...drawn, top, top + 1, Math.min(top + 2, pages)])];
    const released = pagesToRelease(drawn, visible, limit);
    drawn = drawn.filter((page) => !released.includes(page));
    most = Math.max(most, drawn.length);
  }
  return { drawn, most };
}

describe('pdfRenderBudget', () => {
  it('keeps a few pages on touch devices and caps the density on phones only', () => {
    expect(pdfRenderBudget({ touch: false, phone: false })).toEqual({
      maxRenderedPages: undefined,
      maxOutputScale: undefined,
    });
    expect(pdfRenderBudget({ touch: true, phone: false })).toEqual({
      maxRenderedPages: TOUCH_RENDERED_PAGES,
      maxOutputScale: undefined,
    });
    expect(pdfRenderBudget({ touch: true, phone: true })).toEqual({
      maxRenderedPages: TOUCH_RENDERED_PAGES,
      maxOutputScale: PHONE_MAX_OUTPUT_SCALE,
    });
  });
});

describe('pagesToRelease', () => {
  it('reading a long document on a touch device never keeps more than the budget', () => {
    const { drawn, most } = readThrough(164, TOUCH_RENDERED_PAGES);
    expect(most).toBe(TOUCH_RENDERED_PAGES);
    expect(drawn).toEqual(range(159, 164));
  });

  it('keeps the visible pages and the nearest ones, the later page on a tie', () => {
    expect(
      pagesToRelease(range(1, 20), new Set([10, 11]), TOUCH_RENDERED_PAGES)
    ).toEqual([14, 7, 15, 6, 16, 5, 17, 4, 18, 3, 19, 2, 20, 1]);
  });

  it('never keeps fewer than twice the visible pages plus one', () => {
    const visible = new Set(range(5, 9));
    const released = pagesToRelease(range(1, 20), visible, 3);
    expect(20 - released.length).toBe(11);
    for (const page of visible) expect(released).not.toContain(page);
    expect(released).not.toContain(10);
    expect(released).not.toContain(4);
  });

  it('releases nothing while no page is visible', () => {
    expect(pagesToRelease(range(1, 20), new Set(), 6)).toEqual([]);
  });
});

describe('canvasPixelBudget', () => {
  const page = { width: 393, height: 509 };

  it('fits a page at the capped scale, whatever the zoom', () => {
    for (const zoom of [1, 1.5, 2]) {
      const viewport = { width: page.width * zoom, height: page.height * zoom };
      const budget = canvasPixelBudget(viewport, 2, 0);
      expect(
        Math.sqrt(budget / (viewport.width * viewport.height))
      ).toBeCloseTo(2);
    }
  });

  it('stays under the platform cap, past which pdf.js stretches the canvas', () => {
    const zoomed = { width: page.width * 4, height: page.height * 4 };
    expect(canvasPixelBudget(zoomed, 2, 5_242_880)).toBe(5_242_880);
    expect(canvasPixelBudget(page, 2, 5_242_880)).toBeCloseTo(
      page.width * page.height * 4
    );
  });
});

describe('platformCapReached', () => {
  const page = { width: 393, height: 509 };

  it('counts only the platform cap, so a zoom under it draws the page again', () => {
    expect(platformCapReached(page, 2, 5_242_880)).toBe(false);
    const zoomed = { width: page.width * 3, height: page.height * 3 };
    expect(platformCapReached(zoomed, 2, 5_242_880)).toBe(true);
    expect(platformCapReached(zoomed, 2, 0)).toBe(false);
  });
});
