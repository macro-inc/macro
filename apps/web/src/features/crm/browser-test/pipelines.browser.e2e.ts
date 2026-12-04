import { expect, test } from '@playwright/test';

const fixture = '/src/features/crm/browser-test/pipelines.html';

test('All records keeps its chosen sort after leaving and reopening a pipeline', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(`${fixture}?view-settings`);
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
  await page.goto(`${fixture}?view-settings&deleted-column=stage`);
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
  await page.goto(`${fixture}?view-settings`);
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
  await page.goto(`${fixture}?view-settings&columns-pending`);
  await page.getByRole('button', { name: 'Resize Company column' }).click();
  await page.getByRole('button', { name: 'Load columns' }).click();
  await expect(page.getByRole('button', { name: 'Sort property' })).toHaveText(
    'Company'
  );
  await expect(page.getByRole('button', { name: 'Sort direction' })).toHaveText(
    'Descending'
  );
});

test('create a generic pipeline that tracks no company or contact', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture, { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: 'New pipeline', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox', { name: 'Pipeline name' }).fill('Launch');
  await dialog.getByRole('button', { name: 'Track Companies' }).click();
  await expect(
    page.getByRole('menuitemradio', { name: 'Companies' })
  ).toBeChecked();
  const generic = page.getByRole('menuitemradio', { name: 'Generic' });
  await expect(generic).toHaveAccessibleDescription(/\S/);
  await generic.click();
  await expect(
    dialog.getByRole('button', { name: 'Track Generic' })
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Track Generic' }).click();
  await expect(
    page.getByRole('menuitemradio', { name: 'Generic' })
  ).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Create pipeline' }).click();
  await expect(dialog).not.toBeVisible();
  await expect(
    page.getByRole('columnheader', { name: 'Name', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('columnheader', { name: 'Company', exact: true })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Pipeline actions' }).click();
  await expect(
    page.getByRole('menuitem', { name: 'Export CSV' })
  ).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Import CSV' })).toHaveCount(
    0
  );
});

test('create a private company pipeline and customize a column', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture, { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: 'New pipeline', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(
    dialog.getByRole('checkbox', { name: 'Share with my team' })
  ).not.toBeChecked();
  await dialog.getByRole('textbox', { name: 'Pipeline name' }).fill('Renewals');
  await dialog.getByRole('button', { name: 'Create pipeline' }).click();
  await expect(dialog).not.toBeVisible();
  await expect(
    page.getByRole('textbox', { name: 'Pipeline name' })
  ).toHaveValue('Renewals');
  await expect(
    page.getByRole('navigation', { name: 'CRM pipelines' })
  ).toContainText('Private');
  await page
    .getByRole('columnheader', { name: 'Company', exact: true })
    .press('Shift+F10');
  await expect(
    page.getByRole('menuitem', { name: 'Delete column' })
  ).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(
    page.getByRole('columnheader', { name: 'Company', exact: true })
  ).toBeFocused();
  await page
    .getByRole('columnheader', { name: 'Stage', exact: true })
    .press('F2');
  await page.getByRole('textbox', { name: 'Column name' }).fill('Status');
  await page.keyboard.press('Tab');
  await expect(
    page.getByRole('columnheader', { name: 'Status', exact: true })
  ).toBeVisible();
  await expect(page.getByLabel('Create requests')).toHaveText('1');
  await page.screenshot({ path: '/tmp/pipeline-ui.png' });
});

test('contact pipeline preserves choices after a failed create', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture, { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: 'Fail next create' }).click();
  await page.getByRole('button', { name: 'New pipeline', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog
    .getByRole('textbox', { name: 'Pipeline name' })
    .fill('Recruiting');
  await dialog.getByRole('button', { name: 'Track Companies' }).click();
  await page.getByRole('menuitemradio', { name: 'Contacts' }).click();
  await dialog.getByText('Share with my team').click();
  await expect(
    dialog.getByRole('checkbox', { name: 'Share with my team' })
  ).toBeChecked();
  await dialog.getByRole('button', { name: 'Create pipeline' }).click();
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(
    dialog.getByRole('textbox', { name: 'Pipeline name' })
  ).toHaveValue('Recruiting');
  await expect(
    dialog.getByRole('button', { name: 'Track Contacts' })
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Create pipeline' }).click();
  await expect(dialog).not.toBeVisible();
  await expect(
    page.getByRole('columnheader', { name: 'Contact', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('navigation', { name: 'CRM pipelines' })
  ).toContainText('Team');
});

test('export a pipeline and import a CSV into it', async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture, { waitUntil: 'domcontentloaded' });
  await page.getByRole('button', { name: 'New pipeline', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox', { name: 'Pipeline name' }).fill('Q4 Deals');
  await dialog.getByRole('button', { name: 'Create pipeline' }).click();
  await expect(dialog).not.toBeVisible();

  await page.getByRole('button', { name: 'Pipeline actions' }).click();
  const downloaded = page.waitForEvent('download');
  await page.getByRole('menuitem', { name: 'Export CSV' }).click();
  const download = await downloaded;
  expect(download.suggestedFilename()).toMatch(
    /^macro-q4-deals-\d{4}-\d{2}-\d{2}\.csv$/
  );
  const path = await download.path();
  const { readFile } = await import('node:fs/promises');
  expect((await readFile(path, 'utf8')).replace(/^\uFEFF/, '')).toBe(
    'Company,Domain,Stage\nacme.com,acme.com,Lead'
  );

  await page.getByRole('button', { name: 'Pipeline actions' }).click();
  await page.getByRole('menuitem', { name: 'Import CSV' }).click();
  const importDialog = page.getByRole('dialog');
  await importDialog.getByLabel('Pipeline CSV').setInputFiles({
    name: 'deals.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(
      'Company,Domain,Stage,Notes\nAcme,acme.com,Lead,\nBeta,https://beta.io,Won,hi\n'
    ),
  });
  await expect(importDialog).toContainText('2 entries ready to import.');
  await expect(importDialog).toContainText('Fills Stage.');
  await expect(importDialog).toContainText(
    "Skips columns this pipeline can't fill: Notes."
  );
  await importDialog
    .getByRole('button', { name: 'Import', exact: true })
    .click();
  await expect(importDialog.getByRole('status')).toHaveText(
    '1 entry added, 1 already in this pipeline.'
  );
  await expect(page.getByLabel('Pipeline entries')).toHaveText('2');
});
