import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/entity-picker-keys/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
});

async function openPicker(page: Page) {
  await page.getByRole('button', { name: 'Company' }).click();
  const field = page.getByPlaceholder('Search companies');
  await expect(field).toBeFocused();
  return field;
}

test('a space typed after letters stays in the search', async ({ page }) => {
  const field = await openPicker(page);
  await page.keyboard.type('acme corp');
  await expect(field).toHaveValue('acme corp');
  await expect(page.getByRole('option')).toHaveText(['Acme Corp']);
  await expect(page.getByTestId('search-terms')).toContainText('acme corp');
});

test('Home and End move the caret in the search, not the list', async ({
  page,
}) => {
  const field = await openPicker(page);
  await page.keyboard.type('acme');
  await page.keyboard.press('Home');
  await page.keyboard.type('x');
  await expect(field).toHaveValue('xacme');
  await page.keyboard.press('End');
  await page.keyboard.type('y');
  await expect(field).toHaveValue('xacmey');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Backspace');
  await expect(field).toHaveValue('xacmy');
  await expect(field).toBeFocused();
});

test('the rows are options, and arrows move which one is active', async ({
  page,
}) => {
  const field = await openPicker(page);
  await page.keyboard.type('corp');
  await expect(
    page.getByRole('combobox', { name: 'Search companies' })
  ).toBeFocused();
  const options = page.getByRole('listbox').getByRole('option');
  await expect(options).toHaveText(['Acme Corp', 'Beta Corp']);
  await expect(options.nth(0)).toHaveAttribute('aria-selected', 'true');
  await expect(field).toHaveAttribute(
    'aria-activedescendant',
    (await options.nth(0).getAttribute('id')) ?? ''
  );

  await page.keyboard.press('ArrowDown');
  await expect(options.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(options.nth(0)).toHaveAttribute('aria-selected', 'false');
  await expect(field).toHaveAttribute(
    'aria-activedescendant',
    (await options.nth(1).getAttribute('id')) ?? ''
  );
});

test('Enter chooses the highlighted row', async ({ page }) => {
  await openPicker(page);
  await page.keyboard.type('acme');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('chosen')).toHaveText('company-acme-labs');
});

test('Enter after typing a space chooses the highlighted row', async ({
  page,
}) => {
  await openPicker(page);
  await page.keyboard.type('acme l');
  await expect(page.getByRole('option')).toHaveText(['Acme Labs']);
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('chosen')).toHaveText('company-acme-labs');
});

test('a create row offered alone is the listbox’s option', async ({ page }) => {
  await page.goto(`${fixture}?create=1`);
  await openPicker(page);
  await page.keyboard.type('zeta labs');
  const field = page.getByRole('combobox', { name: 'Search companies' });
  const listbox = page.getByRole('listbox', { name: 'Search companies' });
  const create = listbox.getByRole('option', { name: 'Create zeta labs' });
  await expect(create).toHaveAttribute('aria-selected', 'true');
  await expect(field).toHaveAttribute(
    'aria-controls',
    (await listbox.getAttribute('id')) ?? ''
  );
  await expect(field).toHaveAttribute(
    'aria-activedescendant',
    (await create.getAttribute('id')) ?? ''
  );
});

test('a multi-select picker marks what is picked, not what is highlighted', async ({
  page,
}) => {
  await page.goto(`${fixture}?multi=1`);
  await openPicker(page);
  await page.keyboard.type('corp');
  const listbox = page.getByRole('listbox', { name: 'Search companies' });
  await expect(listbox).toHaveAttribute('aria-multiselectable', 'true');
  const options = listbox.getByRole('option');
  await expect(options).toHaveText(['Acme Corp', 'Beta Corp']);
  await expect(options.nth(0)).toHaveAttribute('aria-selected', 'false');

  await page.keyboard.press('Enter');
  await expect(page.getByTestId('chosen')).toHaveText('company-acme-corp');
  await expect(
    listbox.getByRole('option', { name: 'Acme Corp' })
  ).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('ArrowDown');
  await expect(
    listbox.getByRole('option', { name: 'Beta Corp' })
  ).toHaveAttribute('aria-selected', 'false');
});
