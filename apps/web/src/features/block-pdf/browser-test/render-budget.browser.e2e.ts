import { expect, type Page, test } from '@playwright/test';
import type { PdfProbe } from './render-budget';

declare global {
  interface Window {
    __pdf: PdfProbe;
  }
}

/** Pages a touch device keeps drawn: what is on screen and a few around it. */
const TOUCH_RENDERED_PAGES = 6;

const pdf = (page: Page) => ({
  pages: () => page.evaluate(() => window.__pdf.pages),
  drawn: () => page.evaluate(() => window.__pdf.drawn()),
  density: (pageNumber: number) =>
    page.evaluate((number) => window.__pdf.density(number), pageNumber),
  scrollToPage: (pageNumber: number) =>
    page.evaluate((number) => window.__pdf.scrollToPage(number), pageNumber),
  zoomIn: (steps: number) =>
    page.evaluate((count) => window.__pdf.zoomIn(count), steps),
  heldDetachedTextSpans: () =>
    page.evaluate(() => window.__pdf.heldDetachedTextSpans()),
  canvasWidth: async (pageNumber: number) =>
    (await page.evaluate(
      (number) => window.__pdf.canvasWidth(number),
      pageNumber
    )) ?? 0,
});

const openPdf = async (page: Page) => {
  await page.goto('/render-budget.html');
  await page.waitForFunction(() => window.__pdf !== undefined);
  await expect.poll(() => pdf(page).density(1)).not.toBeNull();
  return pdf(page);
};

test('reading through a long PDF keeps only a few pages drawn, and the first page draws again on the way back', async ({
  page,
}) => {
  const viewer = await openPdf(page);
  let most = 0;
  for (
    let pageNumber = 2;
    pageNumber <= (await viewer.pages());
    pageNumber += 2
  ) {
    await viewer.scrollToPage(pageNumber);
    await expect.poll(() => viewer.density(pageNumber)).not.toBeNull();
    most = Math.max(most, (await viewer.drawn()).length);
  }
  // The page drawn ahead of the scroll may still be finishing.
  expect(most).toBeLessThanOrEqual(TOUCH_RENDERED_PAGES + 1);
  expect(await viewer.drawn()).not.toContain(1);

  await viewer.scrollToPage(1);
  await expect.poll(() => viewer.density(1)).not.toBeNull();
  await expect(
    page.locator('.page[data-page-number="1"] .textLayer span').first()
  ).toBeAttached();
});

test('pages released while reading let go of their text layers', async ({
  page,
}) => {
  const viewer = await openPdf(page);
  for (
    let pageNumber = 2;
    pageNumber <= (await viewer.pages());
    pageNumber += 2
  ) {
    await viewer.scrollToPage(pageNumber);
    await expect.poll(() => viewer.density(pageNumber)).not.toBeNull();
  }
  const session = await page.context().newCDPSession(page);
  await session.send('HeapProfiler.collectGarbage');
  // Each page has 40 lines of text; a page released this instant may still be held.
  expect(await viewer.heldDetachedTextSpans()).toBeLessThan(80);
});

test('pages draw at no more than 2 canvas pixels per CSS pixel', async ({
  page,
}) => {
  const viewer = await openPdf(page);
  const expected = Math.min(
    await page.evaluate(() => window.devicePixelRatio),
    2
  );
  expect(await viewer.density(1)).toBeCloseTo(expected, 1);
});

test('on a phone, zooming in draws the page again larger, at 2x or the canvas cap', async ({
  page,
}, testInfo) => {
  // A tablet's page already fills iOS's canvas cap at 2x; zooming stretches it.
  test.skip(testInfo.project.name !== 'phone', 'phones only');
  const viewer = await openPdf(page);
  const before = await viewer.canvasWidth(1);
  // One jump well past the zoom at which 2x would pass iOS's 5.24 MP canvas cap.
  await viewer.zoomIn(12);
  await expect.poll(() => viewer.canvasWidth(1)).toBeGreaterThan(before * 1.4);
  await expect.poll(() => viewer.density(1)).toBeGreaterThan(1.4);
  expect(await viewer.density(1)).toBeLessThanOrEqual(2.01);
});
