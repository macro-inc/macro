import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/channel-loading-chrome/index.html';

test.use({
  viewport: { width: 390, height: 844 },
  isMobile: true,
  hasTouch: true,
});

function showChannel(page: Page, state: 'loading' | 'loaded') {
  return page.evaluate((next) => window.showChannel(next), state);
}

async function bottomOf(page: Page, selector: string) {
  const box = await page.locator(selector).last().boundingBox();
  if (!box) throw new Error(`${selector} has no box`);
  return box.y + box.height;
}

for (const edge of ['bottom', 'left'] as const) {
  test(`a loading channel takes the New button's spot at once (${edge} dock)`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?edge=${edge}`);
    const newButton = page.getByRole('button', { name: 'New' });
    await expect(newButton).toBeVisible();

    expect(await showChannel(page, 'loading')).toEqual({ newShown: false });
    await expect(
      page.getByRole('status', { name: 'Loading conversation' })
    ).toBeAttached();

    expect(await showChannel(page, 'loaded')).toEqual({ newShown: false });
    // Measure the composer once the chrome's enter transition settles.
    await page.evaluate(() =>
      Promise.all(
        document.getAnimations().map((animation) => animation.finished)
      )
    );
    const composer = await bottomOf(page, '[data-testid="composer"]');

    // The skeleton's composer ends where the floated one does.
    await showChannel(page, 'loading');
    await expect
      .poll(async () =>
        Math.abs(
          (await bottomOf(
            page,
            '[role="status"][aria-label="Loading conversation"] > div > .skeleton'
          )) - composer
        )
      )
      .toBeLessThanOrEqual(1);
  });
}

test('a loading call panel leaves the floating chrome alone', async ({
  page,
}) => {
  await page.goto(`${fixture}?inPlace`);
  expect(await showChannel(page, 'loading')).toEqual({ newShown: true });
  await expect(page.getByRole('button', { name: 'New' })).toBeVisible();
});
