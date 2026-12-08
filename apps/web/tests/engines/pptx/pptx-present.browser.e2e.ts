import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(async () => {
    const deck = await window.pptxFixture.engine()?.outline();
    if (!deck) throw new Error('No presentation is open.');
    return deck;
  });
}

/** The test id of the full-screen element, if any. */
function fullScreen(page: Page) {
  return page.evaluate(
    () =>
      (document.fullscreenElement as HTMLElement | null)?.dataset.testid ?? null
  );
}

test('Present stays full screen while the show resizes, steps, and advances', async ({
  page,
}) => {
  await open(page);
  // Slide 2's first shape builds on its own click.
  const second = (await outline(page)).slides[1];
  await page.evaluate(
    ({ slide, shapeId }) =>
      window.pptxFixture.externalEdit([
        {
          op: 'addAnimation',
          slide,
          animation: { shapeId, class: 'entrance', effect: 'fade' },
        },
      ]),
    { slide: second.id, shapeId: second.shapes[0].id }
  );
  await expect
    .poll(async () => (await outline(page)).slides[1].animations?.length ?? 0)
    .toBe(1);
  await page.getByTestId('pptx-thumbnail').nth(1).click();

  await page.getByTestId('pptx-present').click();
  const show = page.getByTestId('pptx-slideshow');
  const canvas = page.getByTestId('pptx-slideshow-canvas');
  await expect(show).toBeVisible();
  await expect(canvas).toHaveAttribute('data-slide-index', '1');
  await expect.poll(() => fullScreen(page)).toBe('pptx-slideshow');
  // Taking the show out of the document drops full screen, so watch for it.
  await page.evaluate(() => {
    const root = document.querySelector('[data-testid="pptx-slideshow"]');
    const state = window as unknown as { showDetached: boolean };
    state.showDetached = false;
    new MutationObserver(() => {
      if (!root?.isConnected) state.showDetached = true;
    }).observe(document.body, { childList: true, subtree: true });
  });
  const detached = () =>
    page.evaluate(
      () => (window as unknown as { showDetached: boolean }).showDetached
    );

  // Full screen resizes the window; the slide re-renders at the new size.
  await page.setViewportSize({ width: 1920, height: 1080 });
  await expect
    .poll(async () => (await canvas.boundingBox({ timeout: 1000 }))?.height)
    .toBeCloseTo(1080, -1);
  expect(await detached()).toBe(false);
  expect(await fullScreen(page)).toBe('pptx-slideshow');
  await expect(canvas).toHaveAttribute('data-step', '0');
  // ArrowRight plays the build, a click moves on.
  await page.keyboard.press('ArrowRight');
  await expect(canvas).toHaveAttribute('data-step', '1');
  await show.click({ position: { x: 960, y: 540 } });
  await expect(canvas).toHaveAttribute('data-slide-index', '2');
  await page.keyboard.press('ArrowRight');
  await expect(canvas).toHaveAttribute('data-slide-index', '3');
  await expect(page.getByTestId('pptx-slideshow-counter')).toHaveText('4 / 8');
  expect(await detached()).toBe(false);
  expect(await fullScreen(page)).toBe('pptx-slideshow');

  await page.keyboard.press('Escape');
  await expect(show).toHaveCount(0);
  await expect.poll(() => fullScreen(page)).toBeNull();
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
});
