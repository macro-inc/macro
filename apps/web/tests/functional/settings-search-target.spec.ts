import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/settings-search-target/index.html';

async function openFixture(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
}

test('keeps the focused add-domain input in view when an async skeleton above it collapses', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  await page
    .getByRole('button', { name: 'Collapse member access skeleton' })
    .click();
  await expect(page.getByTestId('member-access-skeleton')).toHaveCount(0);

  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
  await expect(
    page.locator('[data-settings-target="blocked-domains"] h2')
  ).toBeInViewport();
});

test('keeps the focused add-domain input in view when sections above and rows inside it grow', async ({
  page,
}) => {
  await openFixture(page, 1280, 560);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  await page.getByRole('button', { name: 'Grow sections above input' }).click();
  await expect(page.getByTestId('member-access-list')).toBeVisible();

  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
});

test('stops re-scrolling and clears the target once the user scrolls', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();

  const scroller = page.locator('[data-settings-page]');
  const box = await scroller.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await page.mouse.wheel(0, 500);

  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  const scrolledTop = await scroller.evaluate((el) => el.scrollTop);
  expect(scrolledTop).toBeGreaterThan(0);

  await page
    .getByRole('button', { name: 'Collapse member access skeleton' })
    .click();
  await expect(page.getByTestId('member-access-skeleton')).toHaveCount(0);

  const afterCollapseTop = await scroller.evaluate((el) => el.scrollTop);
  expect(afterCollapseTop).toBe(scrolledTop);
});

test('clears the target when superseded by a search result, after timeout, or on unmount', async ({
  page,
}) => {
  await page.clock.install();
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();

  // Picking a search result while the reveal window is active wins.
  await page
    .getByRole('button', { name: 'Pick My blocked domains search hit' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect(
    page.locator('[data-settings-target="my-blocked-domains"]')
  ).toBeFocused();

  // Opening with a target again clears once the 4s reveal window ends,
  // and a later search result wins without reverting.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  await expect(input).toBeFocused();
  await page.clock.fastForward(4000);
  await expect(page.getByTestId('target-state')).toHaveText('cleared');

  await page
    .getByRole('button', { name: 'Pick Default stages search hit' })
    .click();
  const stages = page.locator(
    '[data-settings-target="default-stages-for-new-pipelines"]'
  );
  await expect(stages).toBeFocused();
  await expect(stages).toBeInViewport();

  // Unmounting the consuming page clears the target immediately.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  await expect(input).toBeFocused();
  await page.getByRole('button', { name: 'Unmount page' }).click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
});
