import { type Browser, expect, type Page, test } from '@playwright/test';

async function openPanel(browser: Browser, query = '') {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
  });
  const page = await context.newPage();
  // The panel needs no backend: anything else the page asks for is refused.
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await page.route(
    (url) =>
      url.origin !== origin ||
      /^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname),
    (route) => route.fulfill({ status: 404, body: '' })
  );
  await page.goto(`/tests/ui/database/filter-panel.html${query}`);
  await expect(page.getByRole('region', { name: 'Filter' })).toBeVisible({
    timeout: 60_000,
  });
  await page.evaluate(() => document.fonts.ready);
  return { context, page };
}

async function saved(page: Page) {
  return JSON.parse(
    (await page.locator('output[aria-label="Saved filter"]').textContent()) ??
      'null'
  );
}

test('a group says Where once and is headed by its own match', async ({
  browser,
}) => {
  const { context, page } = await openPanel(browser, '?filter=group');
  const panel = page.getByRole('region', { name: 'Filter' });
  await expect(panel.getByText('Where', { exact: true })).toHaveCount(1);

  const group = panel.getByRole('group', { name: 'Filter group' });
  await expect(group.getByText('Where', { exact: true })).toHaveCount(0);
  await expect(
    group.getByRole('button', { name: 'Match conditions in group' })
  ).toHaveText(/Any of/);

  // Each condition in the group keeps its remove button on its own row.
  for (const index of [0, 1]) {
    const property = await group
      .getByRole('button', { name: 'Filter property' })
      .nth(index)
      .boundingBox();
    const remove = await group
      .getByRole('button', { name: 'Remove filter' })
      .nth(index)
      .boundingBox();
    expect(Math.abs((remove?.y ?? 0) - (property?.y ?? 0))).toBeLessThan(8);
  }

  await group.getByRole('button', { name: 'Remove group' }).click();
  await expect(group).toHaveCount(0);
  expect(await saved(page)).toEqual({
    conjunction: 'and',
    conditions: [
      {
        kind: 'condition',
        column: 'stage',
        test: { kind: 'options', operator: 'isAnyOf', options: ['demo'] },
      },
    ],
  });
  await context.close();
});

test('removing a row by keyboard keeps focus in the panel', async ({
  browser,
}) => {
  const { context, page } = await openPanel(browser, '?filter=group');
  const panel = page.getByRole('region', { name: 'Filter' });
  const addCondition = panel
    .getByRole('button', { name: 'Add condition' })
    .last();

  await panel.getByRole('button', { name: 'Remove filter' }).first().focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByText('Where', { exact: true })).toHaveCount(1);
  await expect(addCondition).toBeFocused();

  await panel.getByRole('button', { name: 'Remove group' }).focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('group', { name: 'Filter group' })).toHaveCount(
    0
  );
  await expect(addCondition).toBeFocused();

  await addCondition.press('Enter');
  await panel.getByRole('button', { name: 'Clear filters' }).focus();
  await page.keyboard.press('Enter');
  await expect(
    panel.getByRole('button', { name: 'Clear filters' })
  ).toHaveCount(0);
  await expect(addCondition).toBeFocused();
  await context.close();
});

test('the add-group button names the group it adds', async ({ browser }) => {
  const { context, page } = await openPanel(browser, '?filter=group');
  const panel = page.getByRole('region', { name: 'Filter' });
  await expect(
    panel.getByRole('button', { name: 'Add “any of” group' })
  ).toBeVisible();

  await panel.getByRole('button', { name: 'Match conditions with' }).click();
  await page.getByRole('option', { name: 'Or' }).click();
  await expect(
    panel.getByRole('button', { name: 'Add “all of” group' })
  ).toBeVisible();

  await panel.getByRole('button', { name: 'Add “all of” group' }).click();
  const groups = panel.getByRole('group', { name: 'Filter group' });
  await expect(groups).toHaveCount(2);
  await expect(
    groups.last().getByRole('button', { name: 'Match conditions in group' })
  ).toHaveText(/All of/);
  await context.close();
});

test('options pick like every filter menu, with Only', async ({ browser }) => {
  const { context, page } = await openPanel(browser, '?filter=group');
  await page.getByRole('button', { name: 'Filter value' }).click();
  const items = page.getByRole('menuitemcheckbox');
  await expect(items).toHaveCount(4);
  await expect(items.locator('[data-multiselect-checkbox]')).toHaveCount(4);
  await expect(items.filter({ hasText: 'Demo' })).toHaveAttribute(
    'aria-checked',
    'true'
  );

  // Enter on a checked option keeps it once and closes the menu.
  await items.filter({ hasText: 'Demo' }).focus();
  await page.keyboard.press('Enter');
  await expect(items).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Filter value' })).toHaveText(
    'Demo'
  );
  expect((await saved(page))?.conditions[0].test.options).toEqual(['demo']);

  // Space toggles in place. A menu item under a resting pointer takes focus.
  await page.getByRole('button', { name: 'Filter value' }).click();
  await page.mouse.move(0, 0);
  await items.filter({ hasText: 'Customer' }).focus();
  await page.keyboard.press('Space');
  await expect
    .poll(async () => (await saved(page))?.conditions[0].test.options)
    .toEqual(['demo', 'customer']);
  await expect(items.filter({ hasText: 'Customer' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(items).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Filter value' })).toHaveText(
    'Demo, Customer'
  );

  await page.getByRole('button', { name: 'Filter value' }).click();
  await items.filter({ hasText: 'Lead' }).hover();
  await page.getByRole('button', { name: 'Select only Lead' }).click();
  await expect
    .poll(async () => (await saved(page))?.conditions[0].test.options)
    .toEqual(['lead']);
  await context.close();
});

test('labels, fields and buttons share one type size', async ({ browser }) => {
  const { context, page } = await openPanel(browser, '?filter=group');
  const panel = page.getByRole('region', { name: 'Filter' });
  const sizes = await Promise.all(
    [
      panel.getByText('Where', { exact: true }),
      panel.getByRole('button', { name: 'Filter property' }).first(),
      panel.getByRole('button', { name: 'Filter value' }),
      panel.getByRole('textbox', { name: 'Filter value' }),
      panel.getByRole('spinbutton', { name: 'Filter value' }),
      panel.getByRole('button', { name: 'Match conditions in group' }),
      panel.getByRole('button', { name: 'Add condition' }).last(),
      panel.getByRole('button', { name: 'Clear filters' }),
    ].map((locator) =>
      locator.evaluate((element) => getComputedStyle(element).fontSize)
    )
  );
  expect(new Set(sizes)).toEqual(new Set(['14px']));
  await context.close();
});
