import { expect, type Page, test } from '@playwright/test';

async function commandK(page: Page, query: string) {
  await page.goto(`/?command-menu&eligible${query}`);
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  const search = page.getByPlaceholder('Search...', { exact: true });
  await expect(search).toBeFocused();
  return { dialog: page.getByRole('dialog'), search };
}

test('keeps a search written in operators a search, however long', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('type:task assignee:me status:in_progress');
  await expect(search).toHaveValue('type:task assignee:me status:in_progress');
  await expect(
    dialog.getByRole('textbox', { name: 'Your input', exact: true })
  ).not.toBeVisible();
  await expect(
    dialog.getByRole('option', { name: /Search for/ }).first()
  ).toBeVisible();
});

test('shows a draft title as typed, without Markdown escapes', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '&classification=task');
  await search.fill('Fix the snake_case parser in the build pipeline');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(input).toBeFocused();
  await expect(
    dialog.getByRole('textbox', { name: 'Title', exact: true })
  ).toHaveText('Fix the snake_case parser in the build pipeline');
});

test('keeps the typed words in Search for when extraction fails', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '&extract-fail');
  await search.fill('find the frogs doc that teo shared with me last week');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(
    dialog.getByText('Automatic suggestions are unavailable', { exact: false })
  ).toBeVisible();
  await expect(query).toHaveText(
    'find the frogs doc that teo shared with me last week'
  );
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"find the frogs doc that teo shared with me last week"'
  );
});
