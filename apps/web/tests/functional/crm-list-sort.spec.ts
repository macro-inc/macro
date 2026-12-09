import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/crm-list-sort/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

test('narrow Companies pane exposes Sort menu, preserves Z to A across reload and saved views, and reads legacy ids-only preferences', async ({
  page,
}) => {
  await page.setViewportSize({ width: 420, height: 700 });
  await page.goto(fixture);

  // Narrow layout (< 512px) hides column headers, leaving the Sort menu as the sort control.
  await expect(page.getByRole('button', { name: 'Customer' })).toHaveCount(0);
  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  await expect(rows).toHaveText(['Beta', 'Zebra', 'Alpha']);

  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await expect(
    page.getByRole('menuitem', { name: 'Last interaction' })
  ).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'A to Z' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Z to A' })).toBeVisible();

  await page.getByRole('menuitem', { name: 'Z to A' }).click();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);

  // Reloading keeps Z to A instead of flipping back to A to Z.
  await page.reload();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);

  // Saving a view sorted Z to A and applying it later restores Z to A.
  await page.getByRole('button', { name: 'Save view' }).click();
  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Last interaction' }).click();
  await expect(rows).toHaveText(['Beta', 'Zebra', 'Alpha']);

  await page.getByRole('button', { name: 'Apply saved view' }).click();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);

  // Legacy ids-only preference still loads A to Z.
  await page.evaluate(() => {
    localStorage.setItem(
      'macro:pref:soup:companies:sort',
      JSON.stringify(['name'])
    );
  });
  await page.reload();
  await expect(rows).toHaveText(['Alpha', 'Beta', 'Zebra']);
});

test('narrow People pane exposes Sort menu with Last contacted, A to Z, and Z to A and keeps Z to A across reload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 420, height: 700 });
  await page.goto(`${fixture}?tab=people`);

  await expect(page.getByRole('button', { name: 'Person' })).toHaveCount(0);
  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  await expect(rows).toHaveText(['Bob', 'Zoe', 'Alice']);

  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await expect(
    page.getByRole('menuitem', { name: 'Last contacted' })
  ).toBeVisible();
  await page.getByRole('menuitem', { name: 'Z to A' }).click();
  await expect(rows).toHaveText(['Zoe', 'Bob', 'Alice']);

  await page.reload();
  await expect(rows).toHaveText(['Zoe', 'Bob', 'Alice']);
});

test('wide Companies column header click toggles Z to A and keeps it after reload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 720, height: 700 });
  await page.goto(fixture);

  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  const customerHeader = page.getByRole('button', { name: 'Customer' });
  await expect(customerHeader).toBeVisible();

  await customerHeader.click();
  await expect(rows).toHaveText(['Alpha', 'Beta', 'Zebra']);

  await customerHeader.click();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);

  await page.reload();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);
});
