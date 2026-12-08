import { expect, type Page, test } from '@playwright/test';

// 48 slides: far more than the rail shows at once.
const LONG_DECK = 'wild/apachecon-performance-tuning-mac2008.pptx';
const SLIDES = 48;
/** Wider renders are the slide on stage; narrower ones are thumbnails. */
const STAGE_MIN_WIDTH = 600;

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(LONG_DECK)}`);
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(SLIDES);
}

/** Slide indexes the editor has rendered thumbnails of. */
function thumbnailsRendered(page: Page): Promise<number[]> {
  return page.evaluate(
    (stage) => [
      ...new Set(
        window.pptxFixture
          .renders()
          .filter((r) => r.width < stage)
          .map((r) => r.index)
      ),
    ],
    STAGE_MIN_WIDTH
  );
}

test('the rail renders thumbnails as they scroll near, not all at once', async ({
  page,
}) => {
  await open(page);
  await expect
    .poll(async () => (await thumbnailsRendered(page)).includes(0))
    .toBe(true);
  // Give the background queue time to run anything else it was given.
  await page.waitForTimeout(1500);
  const first = await thumbnailsRendered(page);
  expect(first.length).toBeLessThan(SLIDES / 2);
  expect(first).not.toContain(SLIDES - 1);

  await page.getByTestId('pptx-thumbnail').last().scrollIntoViewIfNeeded();
  await expect
    .poll(async () => (await thumbnailsRendered(page)).includes(SLIDES - 1))
    .toBe(true);
});

test('a reordered slide keeps its thumbnail and the moved rows render', async ({
  page,
}) => {
  await open(page);
  const thumbs = page.getByTestId('pptx-thumbnail');
  await expect
    .poll(async () => (await thumbnailsRendered(page)).includes(3))
    .toBe(true);
  const ids = () =>
    page.evaluate(async () =>
      ((await window.pptxFixture.engine()?.outline())?.slides ?? []).map(
        (s) => s.id
      )
    );
  const before = await ids();
  await thumbs.nth(1).dragTo(thumbs.nth(4));
  await expect.poll(ids).not.toEqual(before);
  const after = await ids();
  expect(after.indexOf(before[1] ?? -1)).toBeGreaterThan(1);
  // Every row in view still shows a drawn thumbnail after the move.
  await expect
    .poll(() =>
      thumbs.nth(1).evaluate((button) => {
        const canvas = button.querySelector('canvas');
        const ctx = canvas?.getContext('2d');
        if (!canvas || !ctx) return 0;
        const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
        let inked = 0;
        for (let i = 3; i < data.length; i += 4)
          if ((data[i] ?? 0) > 0) inked++;
        return inked;
      })
    )
    .toBeGreaterThan(0);
});
