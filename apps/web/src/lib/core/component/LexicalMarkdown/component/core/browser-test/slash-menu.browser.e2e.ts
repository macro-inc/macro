import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page, context, hasTouch }) => {
  test.skip(hasTouch, 'The slash menu is typed from a hardware keyboard');
  await context.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === 'localhost') await route.continue();
    else await route.abort();
  });
  await page.goto(
    '/src/lib/core/component/LexicalMarkdown/component/core/browser-test/slash-menu.html'
  );
});

function documentEditor(page: Page) {
  return page
    .getByTestId('document')
    .getByRole('textbox', { name: 'Document' });
}

async function openMenu(page: Page) {
  const editor = documentEditor(page);
  await editor.locator('p').last().click();
  await expect(editor).toBeFocused();
  // Start a new empty line below the text.
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('/');
  const menu = page.getByRole('listbox', { name: 'Commands' });
  await expect(menu).toBeVisible();
  return menu;
}

async function center(page: Page, row: ReturnType<Page['getByRole']>) {
  const box = await row.boundingBox();
  if (!box) throw new Error('row has no box');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

test('a pointer resting over the menu does not steal the selection', async ({
  page,
}) => {
  let menu = await openMenu(page);
  const rows = menu.getByRole('option');

  // Rest the pointer on the third row, then close the menu without moving it.
  const third = await center(page, rows.nth(2));
  await page.mouse.move(third.x, third.y, { steps: 2 });
  await expect(rows.nth(2)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await page.keyboard.press('Backspace');

  // Reopen under the still pointer: the first row stays selected.
  await page.keyboard.type('/');
  menu = page.getByRole('listbox', { name: 'Commands' });
  await expect(menu).toBeVisible();
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');

  // Filter so that a later result sits under the still pointer: Enter still
  // runs the first result.
  await page.keyboard.type('list');
  await expect(rows.first()).toHaveText(/Bullet List/);
  await expect(rows.nth(2)).toBeVisible();
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  const editor = documentEditor(page);
  await expect(editor.locator('ul > li')).toHaveCount(1);
  await expect(editor.locator('li[role="checkbox"]')).toHaveCount(0);
});

test('moving the pointer onto a row selects it', async ({ page }) => {
  const menu = await openMenu(page);
  const rows = menu.getByRole('option');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  const target = await center(page, rows.nth(3));
  await page.mouse.move(target.x, target.y, { steps: 2 });
  await expect(rows.nth(3)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'false');
});
