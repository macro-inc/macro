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

test('wide Companies column header arrows match the Sort menu icons across directions and reload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 720, height: 700 });
  await page.goto(fixture);

  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  const customerHeader = page.getByRole('button', { name: 'Customer' });
  const customerArrow = customerHeader.locator(
    'svg[data-macro-icon="arrow-down"]'
  );
  const lastInteractionHeader = page.getByRole('button', {
    name: 'Last Interaction',
  });
  const lastInteractionArrow = lastInteractionHeader.locator(
    'svg[data-macro-icon="arrow-down"]'
  );

  // Default: Last Interaction newest first (descending) -> down arrow;
  // inactive Customer previews ascending (A to Z) -> up arrow on hover/focus.
  await expect(customerHeader).toBeVisible();
  await expect(lastInteractionArrow).toHaveCSS('rotate', 'none');
  await expect(customerArrow).toHaveCSS('rotate', '180deg');

  // Reversing Last Interaction sorts oldest first (ascending) -> up arrow.
  await lastInteractionHeader.click();
  await expect(rows).toHaveText(['Alpha', 'Zebra', 'Beta']);
  await expect(lastInteractionArrow).toHaveCSS('rotate', '180deg');

  // First click on Customer sorts A to Z (ascending) -> up arrow, matching A to Z in the Sort menu;
  // inactive Last Interaction previews descending (newest first) -> down arrow.
  await customerHeader.click();
  await expect(rows).toHaveText(['Alpha', 'Beta', 'Zebra']);
  await expect(customerArrow).toHaveCSS('rotate', '180deg');
  await expect(lastInteractionArrow).toHaveCSS('rotate', 'none');

  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await expect(
    page
      .getByRole('menuitem', { name: 'A to Z' })
      .locator('svg[data-macro-icon="sort-ascending"]')
  ).toBeVisible();
  await expect(
    page
      .getByRole('menuitem', { name: 'Z to A' })
      .locator('svg[data-macro-icon="sort-descending"]')
  ).toBeVisible();
  await page.keyboard.press('Escape');

  // Second click on Customer sorts Z to A (descending) -> down arrow, matching Z to A in the Sort menu.
  await customerHeader.click();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);
  await expect(customerArrow).toHaveCSS('rotate', 'none');

  await page.reload();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);
  await expect(customerArrow).toHaveCSS('rotate', 'none');
});

test('wide People column header arrows match the Sort menu icons', async ({
  page,
}) => {
  await page.setViewportSize({ width: 720, height: 700 });
  await page.goto(`${fixture}?tab=people`);

  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  const personHeader = page.getByRole('button', { name: 'Person' });
  const personArrow = personHeader.locator('svg[data-macro-icon="arrow-down"]');
  const lastContactedHeader = page.getByRole('button', {
    name: 'Last contacted',
  });
  const lastContactedArrow = lastContactedHeader.locator(
    'svg[data-macro-icon="arrow-down"]'
  );

  await expect(lastContactedArrow).toHaveCSS('rotate', 'none');
  await expect(personArrow).toHaveCSS('rotate', '180deg');

  await personHeader.click();
  await expect(rows).toHaveText(['Alice', 'Bob', 'Zoe']);
  await expect(personArrow).toHaveCSS('rotate', '180deg');
  await expect(lastContactedArrow).toHaveCSS('rotate', 'none');

  await personHeader.click();
  await expect(rows).toHaveText(['Zoe', 'Bob', 'Alice']);
  await expect(personArrow).toHaveCSS('rotate', 'none');

  await page.getByRole('button', { name: 'Sort', exact: true }).click();
  await expect(
    page
      .getByRole('menuitem', { name: 'A to Z' })
      .locator('svg[data-macro-icon="sort-ascending"]')
  ).toBeVisible();
  await expect(
    page
      .getByRole('menuitem', { name: 'Z to A' })
      .locator('svg[data-macro-icon="sort-descending"]')
  ).toBeVisible();
  await page.keyboard.press('Escape');

  await lastContactedHeader.click();
  await expect(rows).toHaveText(['Bob', 'Zoe', 'Alice']);
  await expect(lastContactedArrow).toHaveCSS('rotate', 'none');
  await lastContactedHeader.click();
  await expect(rows).toHaveText(['Alice', 'Zoe', 'Bob']);
  await expect(lastContactedArrow).toHaveCSS('rotate', '180deg');
});

test('phone Filters drawer shows ascending and descending icons and keeps Z to A across reload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${fixture}?phone=1`);

  const rows = page
    .getByRole('list', { name: 'Sorted records' })
    .getByRole('listitem');
  await page.getByRole('button', { name: 'Open filters' }).click();

  const aToZ = page.getByRole('radio', { name: 'A to Z' });
  const zToA = page.getByRole('radio', { name: 'Z to A' });
  await expect(
    aToZ.locator('svg[data-macro-icon="sort-ascending"]')
  ).toBeVisible();
  await expect(
    zToA.locator('svg[data-macro-icon="sort-descending"]')
  ).toBeVisible();

  await zToA.click();
  await expect(zToA).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Close filters' }).click();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);

  await page.reload();
  await expect(rows).toHaveText(['Zebra', 'Beta', 'Alpha']);
});
