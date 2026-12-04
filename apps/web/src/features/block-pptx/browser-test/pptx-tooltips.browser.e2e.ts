import { expect, type Locator, type Page, test } from '@playwright/test';

const DECK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(DECK)}`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  await expect(page.getByTestId('pptx-loading')).toHaveCount(0);
}

/** Hovers past the tooltip delay and checks that nothing appeared. */
async function expectNoTooltip(page: Page, target: Locator) {
  await target.hover();
  await page.waitForTimeout(1200);
  await expect(page.getByRole('tooltip')).toHaveCount(0);
}

test('the editor shows no tooltips outside the ribbon', async ({ page }) => {
  await open(page);
  const rail = page.getByTestId('pptx-slide-rail');
  const thumbnail = page.getByTestId('pptx-thumbnail').nth(1);
  await thumbnail.hover();
  const actions = thumbnail.locator('..');
  await expectNoTooltip(
    page,
    actions.getByRole('button', { name: 'Duplicate slide' })
  );
  await expectNoTooltip(
    page,
    actions.getByRole('button', { name: 'Delete slide' })
  );
  await expectNoTooltip(
    page,
    rail.getByRole('button', { name: 'New slide' })
  );
  await expectNoTooltip(page, page.getByTestId('pptx-present'));
  await expectNoTooltip(page, page.getByTestId('pptx-view-sorter'));

  // No native tooltips either, except the ribbon's own.
  const titled = await page
    .getByTestId('pptx-editor')
    .evaluate((editor) =>
      [...editor.querySelectorAll('[title]')]
        .filter((el) => !el.closest('[data-testid="pptx-toolbar"]'))
        .map((el) => el.outerHTML.slice(0, 120))
    );
  expect(titled).toEqual([]);
});
