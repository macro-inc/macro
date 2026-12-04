import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/features/drive-view/browser-test/unavailable-file-menu.html';
const FILE_OPERATIONS = ['Rename', 'Move to folder', 'Delete'];
// Each needs the loaded file, or sits on the panel instead.
const LOADED_FILE_OPERATIONS = ['Duplicate', 'Print', 'Download'];

// A cold Vite server transforms the app's modules on the first load.
test.describe.configure({ timeout: 120_000 });

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

async function open(page: Page, query: string, panel: string) {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  // Backend-free: the file's load, its name and every service call fail.
  await page.route('https://**', (route) => route.abort());
  await page.goto(`${fixture}?${query}`);
  await expect(page.getByText(panel)).toBeVisible({ timeout: 90_000 });
}

async function menuItems(page: Page) {
  await page.getByRole('button', { name: 'File actions' }).click();
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  return menu.getByRole('menuitem').allInnerTexts();
}

for (const host of ['drive', 'home'] as const) {
  test(`a PDF that can’t be displayed keeps its file menu in ${host}`, async ({
    page,
  }) => {
    await open(page, `host=${host}`, 'This PDF couldn’t be displayed.');

    const items = await menuItems(page);
    expect(items).toEqual(expect.arrayContaining(FILE_OPERATIONS));
    // The view's own bar has Share on desktop.
    for (const absent of [...LOADED_FILE_OPERATIONS, 'Share'])
      expect(items).not.toContain(absent);
  });
}

test('Delete from the menu asks to delete that file', async ({ page }) => {
  await open(page, 'host=drive', 'This PDF couldn’t be displayed.');
  await menuItems(page);

  await page.getByRole('menuitem', { name: 'Delete' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Damaged scan');
  await expect(
    dialog.getByRole('button', { name: 'Delete item' })
  ).toBeVisible();
});

test('any file type that can’t be displayed gets the same menu, such as an image', async ({
  page,
}) => {
  await open(
    page,
    'host=drive&kind=image',
    'This image couldn’t be displayed.'
  );

  const items = await menuItems(page);
  expect(items).toEqual(expect.arrayContaining(FILE_OPERATIONS));
});

test.describe('on touch', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 1024, height: 1366 },
  });

  test('a PDF that can’t be displayed beside its list keeps its file menu, with Share', async ({
    page,
  }) => {
    await open(page, 'host=touch', 'This PDF couldn’t be displayed.');

    // On touch the file's name opens its menu, as a loaded file's does.
    await page.getByText('Damaged scan').tap();
    const drawer = page.getByRole('dialog', { name: 'File actions' });
    await expect(drawer).toBeVisible();
    const items = (
      await drawer
        .getByRole('button')
        .or(drawer.getByRole('menuitem'))
        .allInnerTexts()
    ).map((text) => text.trim());
    expect(items).toEqual(
      expect.arrayContaining(['Share', ...FILE_OPERATIONS])
    );
    for (const absent of LOADED_FILE_OPERATIONS)
      expect(items).not.toContain(absent);
  });
});
