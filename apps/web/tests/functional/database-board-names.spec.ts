import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/database-board-names/index.html';

async function open(page: Page, view?: 'table' | 'timeline') {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(view ? `${fixture}?view=${view}` : fixture);
}

test("a person's card controls say the person's name, not their avatar's initials", async ({
  page,
}) => {
  await open(page);
  for (const control of ['Open', 'Move', 'Drag']) {
    await expect(
      page.getByRole('button', {
        name: `${control} Ada Lovelace`,
        exact: true,
      })
    ).toBeVisible();
  }
});

test("a moved person's card is announced by the person's name", async ({
  page,
}) => {
  await open(page);
  await page.getByRole('button', { name: 'Move Ada Lovelace' }).click();
  await page.getByRole('menuitem', { name: 'Done' }).click();
  await expect(
    page.getByRole('status').filter({ hasText: 'moved to' })
  ).toMatchAriaSnapshot('- status: Ada Lovelace moved to Done.');
});

test("a person's table row opens by the person's name", async ({ page }) => {
  await open(page, 'table');
  for (const name of ['Ada Lovelace', 'Grace Hopper']) {
    await expect(
      page.getByRole('button', { name: `Open ${name}`, exact: true })
    ).toBeAttached();
  }
});

test("a person's timeline bar, undated chip and menus say the person's name", async ({
  page,
}) => {
  await open(page, 'timeline');
  const bar = page.locator('[data-gantt-bar]', { hasText: 'Ada Lovelace' });
  await expect(
    bar.getByRole('button', { name: 'Ada Lovelace', exact: true })
  ).toHaveAccessibleDescription(/^\w{3} \d+, \d{4} → /);
  // The bar is too short for the name, so it shows it beside itself.
  await expect(bar.locator('[data-gantt-bar-beside]')).toContainText(
    'Ada Lovelace'
  );
  await expect(
    page.getByRole('button', { name: 'Grace Hopper No dates', exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Show timeline items' }).click();
  // The bar keeps the same name, so look for the item in the sidebar.
  await expect(
    page
      .locator('[data-gantt-label]')
      .getByRole('button', { name: 'Ada Lovelace', exact: true })
  ).toBeVisible();
  // Touch devices show each bar's menu button.
  await page.evaluate(() => {
    document.documentElement.dataset.touchDevice = 'true';
  });
  for (const name of ['Ada Lovelace', 'Grace Hopper']) {
    await expect(
      page.getByRole('button', {
        name: `More actions for ${name}`,
        exact: true,
      })
    ).toBeVisible();
  }
});
