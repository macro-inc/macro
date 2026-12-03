import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/drive-view/browser-test/list-enter.html';

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

async function open(page: Page) {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture, { waitUntil: 'networkidle' });

  const grid = page.getByRole('grid', { name: 'Drive files' });
  // The first load of a fresh Vite server transforms the app's modules.
  await expect(grid).toHaveAttribute('aria-activedescendant', 'Budget 2026', {
    timeout: 45000,
  });
  return {
    grid,
    opened: page.getByTestId('opened'),
    location: page.getByTestId('location'),
    tutorial: page.getByTestId('tutorial'),
  };
}

test('Enter from the list opens the highlighted file', async ({ page }) => {
  const { grid, opened } = await open(page);

  await grid.focus();
  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
});

test("Enter on a row's checkbox that a click left focused still opens the file", async ({
  page,
}) => {
  const { opened } = await open(page);
  const checkbox = page.getByRole('checkbox').first();

  await checkbox.click();
  await expect(checkbox).toBeFocused();
  await expect(page.getByTestId('checked')).toHaveText('Budget 2026');

  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
  await expect(page.getByTestId('checked')).toHaveText('Budget 2026');
});

test('after a tab is clicked, Down moves into the list and Enter opens the file it lands on', async ({
  page,
}) => {
  const { grid, opened, location } = await open(page);

  await page.getByRole('button', { name: 'Recent' }).click();
  await expect(location).toHaveText('tab:recent');

  await page.keyboard.press('ArrowDown');
  await expect(grid).toBeFocused();
  await expect(grid).toHaveAttribute('aria-activedescendant', 'Hiring plan');

  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Hiring plan');
  await expect(location).toHaveText('tab:recent');
});

test('after a tab is clicked, an arrow at the end of the list still moves into it', async ({
  page,
}) => {
  const { grid, opened } = await open(page);

  await page.getByRole('button', { name: 'Recent' }).click();
  await page.keyboard.press('ArrowUp');
  await expect(grid).toBeFocused();
  await expect(grid).toHaveAttribute('aria-activedescendant', 'Budget 2026');

  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
});

test('Enter on a tab or a folder selects it, as a click does', async ({
  page,
}) => {
  const { opened, location } = await open(page);

  await page.getByRole('button', { name: 'Shared with me' }).focus();
  await page.keyboard.press('Enter');
  await expect(location).toHaveText('tab:shared');

  await page.getByRole('button', { name: 'Guides' }).focus();
  await page.keyboard.press('Enter');
  await expect(location).toHaveText('folder:guides');
  await expect(opened).toBeEmpty();
});

for (const name of [
  'Filter files',
  'Sort files',
  'New file or folder in Drive',
]) {
  test(`Enter on ${name} opens its menu`, async ({ page }) => {
    const { opened } = await open(page);
    const trigger = page.getByRole('button', { name });

    await trigger.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('menu')).toBeVisible();
    await expect(opened).toBeEmpty();

    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toBeHidden();
    await expect(trigger).toBeFocused();
  });
}

test('Enter on Search Drive opens its field', async ({ page }) => {
  const { opened } = await open(page);

  await page.getByRole('button', { name: 'Search Drive' }).focus();
  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('searchbox', { name: 'Search Drive' })
  ).toBeFocused();
  await expect(opened).toBeEmpty();
});

test('Shift+Enter leaves a tab to itself, and opens a new split from a row', async ({
  page,
}) => {
  const { opened, location } = await open(page);

  await page.getByRole('button', { name: 'Recent' }).focus();
  await page.keyboard.press('Shift+Enter');
  await expect(location).toHaveText('tab:recent');
  await expect(opened).toBeEmpty();

  await page.getByRole('checkbox').first().click();
  await page.keyboard.press('Shift+Enter');
  await expect(opened).toHaveText('Budget 2026 in a new split');
});

test('Enter on Try again, inside the grid, retries', async ({ page }) => {
  const { opened } = await open(page);

  await page.getByRole('button', { name: 'Try again' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('retries')).toHaveText('1');
  await expect(opened).toBeEmpty();
});

test('Enter on the tutorial row, inside the grid, plays it, and on its Dismiss dismisses it', async ({
  page,
}) => {
  const { opened, tutorial } = await open(page);

  await page
    .getByRole('button', { name: /Learn how to use Macro Drive/ })
    .focus();
  await page.keyboard.press('Enter');
  await expect(tutorial).toHaveText('playing');

  await page.getByRole('button', { name: 'Dismiss' }).focus();
  await page.keyboard.press('Enter');
  await expect(tutorial).toHaveText('dismissed');
  await expect(opened).toBeEmpty();
});
