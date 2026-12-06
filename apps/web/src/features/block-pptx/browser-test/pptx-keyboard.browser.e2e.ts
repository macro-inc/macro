import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

/** The test id of the focused element, or its tag. */
function focused(page: Page) {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    return el?.dataset.testid ?? el?.tagName.toLowerCase() ?? null;
  });
}

test('Tab from the page moves focus into the editor', async ({ page }) => {
  await open(page);
  await page.evaluate(() => (document.activeElement as HTMLElement)?.blur());
  // The fixture's deck picker comes first, then the ribbon's tabs.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  expect(await focused(page)).toBe('pptx-tab-home');
  await expect(page.getByTestId('pptx-selection')).toHaveCount(0);
});

test('Tab walks the shapes and then leaves the stage', async ({ page }) => {
  await open(page);
  const shapes = await page.evaluate(
    async () =>
      (await window.pptxFixture.engine()?.outline())?.slides[0].shapes.length ??
      0
  );
  expect(shapes).toBeGreaterThan(1);
  await page.getByTestId('pptx-stage').focus();
  for (let i = 0; i < shapes; i++) {
    await page.keyboard.press('Tab');
    expect(await focused(page), `after Tab ${i + 1}`).toBe('pptx-stage');
  }
  // Past the last shape, Tab moves on and drops the selection.
  await page.keyboard.press('Tab');
  expect(await focused(page)).not.toBe('pptx-stage');
  // Shift+Tab comes back to the stage; walking back from the last shape,
  // past the first it leaves backwards.
  await page.keyboard.press('Shift+Tab');
  expect(await focused(page)).toBe('pptx-stage');
  for (let i = 0; i < shapes; i++) {
    await page.keyboard.press('Shift+Tab');
    expect(await focused(page)).toBe('pptx-stage');
  }
  await page.keyboard.press('Shift+Tab');
  expect(await focused(page)).not.toBe('pptx-stage');
});

test('F6 moves between the ribbon, slides, stage, notes and status bar', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-stage').focus();
  await page.keyboard.press('F6');
  expect(await focused(page)).toBe('pptx-notes');
  await page.keyboard.press('F6');
  expect(
    await page.evaluate(
      () => !!document.activeElement?.closest('[data-testid="pptx-status-bar"]')
    )
  ).toBe(true);
  await page.keyboard.press('F6');
  expect(await focused(page)).toBe('pptx-tab-home');
  await page.keyboard.press('F6');
  expect(await focused(page)).toBe('pptx-slide-list');
  await page.keyboard.press('F6');
  expect(await focused(page)).toBe('pptx-stage');
  await page.keyboard.press('Shift+F6');
  await page.keyboard.press('Shift+F6');
  expect(await focused(page)).toBe('pptx-tab-home');
});

test('Closing a dialog or the show returns focus to what opened it', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-smartart').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('pptx-smartart-dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-smartart-dialog')).toHaveCount(0);
  await expect.poll(() => focused(page)).toBe('pptx-insert-smartart');

  await page.getByTestId('pptx-present').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('pptx-slideshow')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-slideshow')).toHaveCount(0);
  await expect.poll(() => focused(page)).toBe('pptx-present');
});
