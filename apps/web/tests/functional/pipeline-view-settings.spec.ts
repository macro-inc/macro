import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/pipeline-view-settings/index.html';

test('All records keeps its chosen sort after leaving and reopening a pipeline', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Add sort', exact: true }).click();
  await page.getByRole('button', { name: /^Sort property/ }).click();
  await page.getByRole('option', { name: 'Stage', exact: true }).click();
  await page.getByRole('button', { name: /^Sort direction/ }).click();
  await page.getByRole('option', { name: 'Descending', exact: true }).click();
  await page.getByRole('button', { name: 'Leave pipeline' }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveCount(
    0
  );
  await page.getByRole('button', { name: 'Open recruiting pipeline' }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveCount(
    0
  );
  await page.getByRole('button', { name: 'Open sales pipeline' }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveText(
    'Stage'
  );
  await expect(page.getByRole('button', { name: 'Sort direction' })).toHaveText(
    'Descending'
  );
  // A column deleted while this pipeline was closed must not leave an invalid query.
  await page.goto(`${fixture}?deleted-column=stage`);
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveCount(
    0
  );
  await page.getByRole('button', { name: 'Add sort', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveText(
    'Company'
  );
});

test('All records keeps a column-header sort after a reload', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
  await page
    .getByRole('button', { name: 'Company column menu', exact: true })
    .click();
  await page.getByRole('menuitem', { name: 'Sort descending' }).click();
  await expect(page.getByRole('button', { name: 'Sort direction' })).toHaveText(
    'Descending'
  );
  await page.reload();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveText(
    'Company'
  );
  await expect(page.getByRole('button', { name: 'Sort direction' })).toHaveText(
    'Descending'
  );
  await page.goto(`${fixture}?columns-pending`);
  await page.getByRole('button', { name: 'Resize Company column' }).click();
  await page.getByRole('button', { name: 'Load columns' }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveText(
    'Company'
  );
  await expect(page.getByRole('button', { name: 'Sort direction' })).toHaveText(
    'Descending'
  );
});
