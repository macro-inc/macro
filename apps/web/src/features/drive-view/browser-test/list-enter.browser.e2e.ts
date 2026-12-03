import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/drive-view/browser-test/list-enter.html';

// A cold Vite cache reloads the fixture once it has bundled its dependencies:
// load it to completion first, so no test runs across that reload.
test.beforeAll(async ({ browser }) => {
  const page = await browser.newPage();
  await page.goto(fixture);
  const grid = page.getByRole('grid', { name: 'Drive files' });
  await expect(grid).toBeVisible({ timeout: 60000 });
  await page.waitForLoadState('networkidle');
  await page.reload();
  await expect(grid).toBeVisible();
  await page.close();
});

async function open(page: Page) {
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture, { waitUntil: 'networkidle' });
  if (pageErrors.length) throw new Error(pageErrors.join('\n'));

  const grid = page.getByRole('grid', { name: 'Drive files' });
  await expect(grid).toHaveAttribute('aria-activedescendant', 'Budget 2026');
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

test('Enter on the tutorial plays it, and on its Dismiss dismisses it', async ({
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
