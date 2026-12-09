/**
 * How much of a PDF a viewer keeps drawn. Each drawn page holds a canvas of
 * (CSS size × output scale)² pixels plus its text and overlay layers. pdf.js
 * keeps 20 drawn pages at the screen's full pixel density, about 8 MB a page
 * on a 3x phone, which iOS charges to the WebContent process it kills under
 * memory pressure.
 */
export type PdfRenderBudget = {
  /** Drawn pages kept, those on screen included; pdf.js's own 20 when absent. */
  maxRenderedPages?: number;
  /** Canvas pixels per CSS pixel, per axis; the screen's density when absent. */
  maxOutputScale?: number;
};

/**
 * pdf.js's `RenderingStates.INITIAL`, a page view with nothing drawn. The
 * fork's viewer bundle keeps `RenderingStates` internal, though its types
 * export it.
 */
export const PAGE_NOT_DRAWN = 0;

/** Pages kept drawn on touch devices: what is on screen and a little around it. */
export const TOUCH_RENDERED_PAGES = 6;
/** A phone's canvases are drawn at 2x at most; text stays sharp at reading size. */
export const PHONE_MAX_OUTPUT_SCALE = 2;

/** The budget for a device. A phone is a touch device too. */
export function pdfRenderBudget(device: {
  touch: boolean;
  phone: boolean;
}): PdfRenderBudget {
  return {
    maxRenderedPages: device.touch ? TOUCH_RENDERED_PAGES : undefined,
    maxOutputScale: device.phone ? PHONE_MAX_OUTPUT_SCALE : undefined,
  };
}

/**
 * The drawn pages to release so that at most `limit` stay drawn, keeping
 * every visible page and the pages nearest them. Like pdf.js, never fewer
 * than twice the visible pages plus one, so the page drawn ahead of a scroll
 * survives. On a tie the later page stays, since reading goes forward.
 */
export function pagesToRelease(
  rendered: readonly number[],
  visible: ReadonlySet<number>,
  limit: number
): number[] {
  if (visible.size === 0) return [];
  const first = Math.min(...visible);
  const last = Math.max(...visible);
  const keep = Math.max(limit, 2 * visible.size + 1) - visible.size;
  const distance = (page: number) =>
    page < first ? first - page : page > last ? page - last : 0;
  return rendered
    .filter((page) => !visible.has(page))
    .sort((a, b) => distance(a) - distance(b) || b - a)
    .slice(Math.max(keep, 0));
}

/**
 * The canvas pixels a page of this CSS size may use at `maxOutputScale`,
 * under the platform's own cap (`0` or less means none). pdf.js lowers a
 * canvas's output scale until it fits.
 */
export function canvasPixelBudget(
  viewport: { width: number; height: number },
  maxOutputScale: number,
  platformMaxPixels: number
): number {
  const budget = viewport.width * viewport.height * maxOutputScale ** 2;
  return platformMaxPixels > 0 ? Math.min(platformMaxPixels, budget) : budget;
}

/**
 * Whether the platform's cap, not `maxOutputScale`, limited a page of this
 * CSS size. pdf.js marks any page drawn below the screen's density as
 * restricted and then only stretches it on a later zoom past the cap; a page
 * held back by our own scale must draw again instead, as it would at 2x.
 */
export function platformCapReached(
  viewport: { width: number; height: number },
  maxOutputScale: number,
  platformMaxPixels: number
): boolean {
  return (
    platformMaxPixels > 0 &&
    viewport.width * viewport.height * maxOutputScale ** 2 >= platformMaxPixels
  );
}
