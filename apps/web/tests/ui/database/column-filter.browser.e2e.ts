import { type Browser, expect, type Page, test } from '@playwright/test';

async function openGrid(browser: Browser, query = '') {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
  });
  const page = await context.newPage();
  // The grid needs no backend: anything else the page asks for is refused.
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await page.route(
    (url) =>
      url.origin !== origin ||
      /^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname),
    (route) => route.fulfill({ status: 404, body: '' })
  );
  await page.goto(`/tests/ui/database/column-filter.html${query}`);
  await expect(
    page.getByRole('button', { name: 'Stage column menu' })
  ).toBeVisible({ timeout: 60_000 });
  await page.evaluate(() => document.fonts.ready);
  return { context, page };
}

async function saved(page: Page) {
  return JSON.parse(
    (await page.locator('output[aria-label="Saved filter"]').textContent()) ??
      'null'
  );
}

async function openColumnFilter(page: Page, column: string) {
  await page.getByRole('button', { name: `${column} column menu` }).click();
  await page.getByRole('menuitem', { name: 'Filter' }).click();
  const panel = page.getByRole('dialog', { name: `Filter ${column}` });
  await expect(panel).toBeVisible();
  return panel;
}

test("a column's Filter opens a panel of only that column's conditions", async ({
  browser,
}) => {
  const { context, page } = await openGrid(browser);
  const panel = await openColumnFilter(page, 'Stage');
  await expect(
    panel.getByRole('button', { name: 'Filter property' })
  ).toHaveCount(0);
  await expect(
    panel.getByRole('button', { name: 'Filter condition' })
  ).toHaveText(/is any of/);
  // The new row saves nothing until it has a value.
  expect(await saved(page)).toBeNull();

  await panel.getByRole('button', { name: 'Filter value' }).click();
  await page.getByRole('menuitemcheckbox', { name: /Demo/ }).click();
  await expect
    .poll(() => saved(page))
    .toEqual({
      conjunction: 'and',
      conditions: [
        {
          kind: 'condition',
          column: 'stage',
          test: { kind: 'options', operator: 'isAnyOf', options: ['demo'] },
        },
      ],
    });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  await expect(
    page.getByRole('columnheader', { name: 'Stage, filtered' })
  ).toBeFocused();
  await expect(
    page
      .getByRole('columnheader', { name: /Stage/ })
      .getByRole('img', { name: 'Filtered' })
  ).toBeVisible();
  await expect(
    page
      .getByRole('columnheader', { name: /Owner/ })
      .getByRole('img', { name: 'Filtered' })
  ).toHaveCount(0);
  await context.close();
});

test('an Or filter stays whole and the column narrows it', async ({
  browser,
}) => {
  const { context, page } = await openGrid(browser, '?filter=or');
  const before = await saved(page);
  const panel = await openColumnFilter(page, 'Stage');
  // Changing the unfinished row's test saves nothing.
  await panel.getByRole('button', { name: 'Filter condition' }).click();
  await page.getByRole('option', { name: 'is none of' }).click();
  await panel.getByRole('button', { name: 'Filter condition' }).click();
  await page.getByRole('option', { name: 'is any of' }).click();
  expect(await saved(page)).toEqual(before);

  await panel.getByRole('button', { name: 'Filter value' }).click();
  await page.getByRole('menuitemcheckbox', { name: /Lead/ }).click();
  await expect
    .poll(() => saved(page))
    .toEqual({
      conjunction: 'and',
      conditions: [
        { kind: 'group', ...before },
        {
          kind: 'condition',
          column: 'stage',
          test: { kind: 'options', operator: 'isAnyOf', options: ['lead'] },
        },
      ],
    });
  await page.keyboard.press('Escape');

  // Owner's condition sits in the group, which the toolbar's Filter edits.
  await expect(
    page
      .getByRole('columnheader', { name: /Owner/ })
      .getByRole('img', { name: 'Filtered' })
  ).toHaveCount(0);

  await panel.getByRole('button', { name: 'Clear' }).focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => saved(page)).toEqual(before);
  await expect(
    panel.getByRole('button', { name: 'Add condition' })
  ).toBeFocused();
  await context.close();
});

test("an Or filter that tests the column keeps the column's rows together", async ({
  browser,
}) => {
  const { context, page } = await openGrid(browser, '?filter=or-stage');
  const before = await saved(page);
  const panel = await openColumnFilter(page, 'Stage');
  await expect(panel.getByRole('button', { name: 'Filter value' })).toHaveText(
    'Lead'
  );
  await panel.getByRole('button', { name: 'Add condition' }).click();
  await expect(
    panel.getByRole('button', { name: 'Filter condition' })
  ).toHaveCount(2);
  await expect(panel.getByText('Or', { exact: true })).toBeVisible();
  await expect(
    panel.getByRole('button', { name: 'Filter value' }).first()
  ).toHaveText('Lead');
  expect(await saved(page)).toEqual(before);
  await context.close();
});

test('a column whose first test needs no value opens without a row', async ({
  browser,
}) => {
  const { context, page } = await openGrid(browser);
  const panel = await openColumnFilter(page, 'Won');
  await expect(
    panel.getByRole('button', { name: 'Filter condition' })
  ).toHaveCount(0);
  expect(await saved(page)).toBeNull();

  await panel.getByRole('button', { name: 'Add condition' }).click();
  await expect(
    panel.getByRole('button', { name: 'Filter condition' })
  ).toHaveText(/is checked/);
  await expect
    .poll(() => saved(page))
    .toEqual({
      conjunction: 'and',
      conditions: [
        {
          kind: 'condition',
          column: 'won',
          test: { kind: 'checkbox', checked: true },
        },
      ],
    });
  await context.close();
});

test("a table that doesn't offer it has no Filter in its column menus", async ({
  browser,
}) => {
  const { context, page } = await openGrid(browser, '?off=1');
  await page.getByRole('button', { name: 'Stage column menu' }).click();
  await expect(
    page.getByRole('menuitem', { name: 'Sort ascending' })
  ).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Filter' })).toHaveCount(0);
  await context.close();
});
