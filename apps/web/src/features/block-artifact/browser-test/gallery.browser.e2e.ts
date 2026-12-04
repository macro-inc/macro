import { expect, type Page, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.ARTIFACTS_GALLERY_SCREENSHOT_DIR;

const list = (page: Page, id: string) =>
  page.locator(`[data-artifacts-list="${id}"]`);
const cards = (page: Page) => page.locator('main [class*="grid-cols"] > *');

async function shoot(page: Page, name: string) {
  if (SCREENSHOT_DIR) {
    await page.screenshot({ path: `${SCREENSHOT_DIR}/${name}.png` });
  }
}

for (const theme of ['dark', 'light'] as const) {
  test(`lists are sidebar rows with counts, beside the cards (${theme})`, async ({
    page,
  }) => {
    await page.goto(`/?theme=${theme}`);
    const sidebar = page.getByRole('navigation', { name: 'Show' });
    await expect(sidebar).toBeVisible();
    await expect(list(page, 'all')).toHaveAttribute('aria-current', 'page');
    await expect(list(page, 'all')).toContainText('7');
    await expect(list(page, 'yours')).toContainText('3');
    await expect(list(page, 'shared')).toContainText('4');
    await expect(list(page, 'team')).toContainText('3');
    await expect(cards(page)).toHaveCount(7);
    // Every card's picture is drawn.
    await expect(page.locator('main img')).toHaveCount(7);

    // No tabs above the grid: the lists are the sidebar's.
    await expect(page.getByRole('tablist')).toHaveCount(0);
    await shoot(page, `all-${theme}`);

    await list(page, 'shared').click();
    await expect(list(page, 'shared')).toHaveAttribute('aria-current', 'page');
    await expect(cards(page)).toHaveCount(4);
    await expect(
      page.getByRole('heading', { name: 'Shared with you' })
    ).toBeVisible();
    await shoot(page, `shared-${theme}`);
  });
}

test('the grid starts just under the header, with no gap above it', async ({
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('main img')).toHaveCount(7);
  // The header's controls end where the header does, less its own padding.
  const search = await page
    .getByRole('button', { name: 'Search artifacts' })
    .boundingBox();
  const picture = await page.locator('main img').first().boundingBox();
  const gap =
    (picture?.y ?? Number.NaN) - ((search?.y ?? 0) + (search?.height ?? 0));
  expect(gap).toBeGreaterThanOrEqual(0);
  expect(gap).toBeLessThanOrEqual(16);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test('search narrows the cards; New asks an agent', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Search artifacts' }).click();
  await page.keyboard.type('metrics');
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).first()).toContainText('Weekly metrics');

  await page.getByRole('button', { name: 'Ask an agent' }).click();
  await expect(page.getByLabel('Opened')).toHaveText('ask-agent');
});

test('the loading skeleton lays its cards out as the grid does', async ({
  page,
}) => {
  await page.goto('/?state=loading');
  const skeleton = page.getByRole('status', { name: 'Artifacts' });
  await expect(skeleton).toBeVisible();
  const tops = await skeleton
    .locator('[class*="grid-cols"] > *')
    .evaluateAll((cards) =>
      cards.slice(0, 3).map((card) => card.getBoundingClientRect().top)
    );
  // Three across at this width, as the cards are.
  expect(new Set(tops).size).toBe(1);
  await shoot(page, 'loading');

  await page.goto('/?state=empty');
  await expect(list(page, 'all')).toContainText('0');
  await shoot(page, 'empty');
});
