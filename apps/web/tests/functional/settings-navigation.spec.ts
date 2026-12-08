import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/settings-navigation/index.html';

async function openFixture(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
}

test('closes the narrow navigation overlay and reveals the target when picking a search result', async ({
  page,
}) => {
  await openFixture(page, 390, 844);

  await page.getByRole('button', { name: 'Show navigation' }).click();
  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toBeVisible();

  await page.getByRole('searchbox').fill('blocked');
  await page.getByRole('button', { name: /^Blocked domains/ }).click();

  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toHaveCount(0);
  const target = page.locator('[data-settings-target="blocked-domains"]');
  await expect(target).toBeFocused();
  await expect(target).toBeInViewport();
});

for (const reducedMotion of ['no-preference', 'reduce'] as const) {
  test(`closes the narrow overlay on pointer section selection without click-through (${reducedMotion})`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await openFixture(page, 390, 844);

    await page.getByRole('button', { name: 'Show navigation' }).click();
    await expect(
      page.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeVisible();

    await page.getByRole('button', { name: 'CRM', exact: true }).click();

    await expect(
      page.getByRole('button', { name: 'Close navigation backdrop' })
    ).toHaveCount(0);
    await expect(
      page.getByRole('heading', { name: 'CRM', level: 1 })
    ).toBeVisible();
    await expect(page.getByText('Underneath clicks: 0')).toBeVisible();
    await expect(page.locator('[data-settings-panel]')).toBeFocused();
  });
}

test('closes the narrow overlay on keyboard section selection and keeps panel focus', async ({
  page,
}) => {
  await openFixture(page, 390, 844);

  await page.getByRole('button', { name: 'Show navigation' }).click();
  const crmButton = page.getByRole('button', { name: 'CRM', exact: true });
  await crmButton.focus();
  await page.keyboard.press('Enter');

  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toHaveCount(0);
  await expect(
    page.getByRole('heading', { name: 'CRM', level: 1 })
  ).toBeVisible();
  await expect(page.locator('[data-settings-panel]')).toBeFocused();
});

test('keeps docked navigation open on wide viewports when picking a search result or section', async ({
  page,
}) => {
  await openFixture(page, 1280, 800);

  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();

  await page.getByRole('searchbox').fill('blocked');
  await page.getByRole('button', { name: /^Blocked domains/ }).click();

  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Show navigation' })
  ).toHaveCount(0);
  await expect(
    page.locator('[data-settings-target="blocked-domains"]')
  ).toBeFocused();

  await page.getByRole('searchbox').fill('');
  await page.getByRole('button', { name: 'Account', exact: true }).click();

  await expect(
    page.getByRole('heading', { name: 'Account', level: 1 })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();
});
