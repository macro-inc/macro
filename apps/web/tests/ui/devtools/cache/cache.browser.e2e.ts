import { expect, type Page, test } from '@playwright/test';
import { callEvent } from './fixture';

const rows = (page: Page) => page.getByTestId('devtools-event-row');
const host = (page: Page) => page.getByRole('region', { name: 'Host' });

async function open(page: Page, query = '') {
  await page.goto(`/tests/ui/devtools/index.html${query}`);
  await page.getByRole('tab', { name: 'Cache', exact: true }).click();
  await expect(host(page)).toContainText('Backend');
}

test('shows the host state and each call with its method, operation and ms', async ({
  page,
}) => {
  await open(page);

  await expect(host(page)).toContainText('Backendworker');
  await expect(host(page)).toContainText('Stateready');
  await expect(host(page)).toContainText('Revision42');
  await expect(rows(page)).toContainText([
    /call.*invalidate.*0\.4/,
    /call.*readQuery.*Inbox.*1\.5/,
  ]);
});

test('shows a failed call live, as an error', async ({ page }) => {
  await open(page);

  // As text: Playwright cannot type an argument as recursive as `Json`.
  await page.evaluate(
    (event) => window.devtoolsFixture.emit(JSON.parse(event)),
    JSON.stringify(
      callEvent(3, {
        method: 'writeQuery',
        operation: 'Inbox',
        ms: 12,
        ok: false,
        error: 'cache worker timeout: write-query',
      })
    )
  );

  await expect(rows(page).first()).toContainText(/error.*writeQuery.*Inbox/);
});

test('lists the mutation queue', async ({ page }) => {
  await open(page);

  await page.getByRole('tab', { name: 'Mutation queue (1)' }).click();

  await expect(page.getByTestId('cache-queued-mutation')).toContainText([
    /RenameDocument.*transaction-7.*queued/,
  ]);
});

test('inspects a query field and shows what the host answers', async ({
  page,
}) => {
  await open(page);
  await page.getByRole('tab', { name: 'Query inspector' }).click();

  await page.getByLabel('GraphQL query').fill('query Me { user { name } }');
  await page.getByLabel('Field path').fill('user.name');
  await page.getByRole('button', { name: 'Inspect values' }).click();

  const inspection = page.getByTestId('cache-inspection');
  await expect(inspection).toContainText(
    '"query": "query Me { user { name } }"'
  );
  // One entry for each field of the path.
  await expect(inspection).toContainText('"path": [2]');
});

test('clears the cache only after the dialog is confirmed', async ({
  page,
}) => {
  await open(page);
  const dialog = page.getByRole('dialog', { name: 'Clear the cache?' });

  await page.getByRole('button', { name: 'Clear cache' }).click();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(host(page)).toContainText('Revision42');

  await page.getByRole('button', { name: 'Clear cache' }).click();
  await dialog.getByRole('button', { name: 'Clear cache' }).click();
  await expect(host(page)).toContainText('Revision0');
});

test('shows the sync state as JSON on a client that is not this page', async ({
  page,
}) => {
  await open(page, '?client=remote');

  await page.getByRole('tab', { name: 'Sync' }).click();

  await expect(page.getByRole('tabpanel', { name: 'Sync' })).toContainText(
    '"mode": "streamed"'
  );
});
