import { expect, type Page, test } from '@playwright/test';
import { logEvent } from './fixture';

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

const rows = (page: Page) => page.getByTestId('devtools-event-row');
const count = (page: Page) => page.getByTestId('devtools-event-count');

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Logs' }).click();
  await expect(count(page)).toHaveText('4 of 4');
}

test('shows each kind of log with its level and message, newest first', async ({
  page,
}) => {
  await open(page);
  const panel = page.getByRole('tabpanel');

  await expect(panel).toContainText('Kind');
  await expect(panel).toContainText('Message');
  await expect(rows(page)).toContainText([
    /error.*uncaught.*Unhandled rejection: Error: the request failed/,
    /warn.*telemetry.*the sync is slow/,
    /debug.*console.*cache hit {"key":"k1","ms":4}/,
    /info.*console.*App Version 1\.2\.3/,
  ]);
});

test('shows a new log live, above the older ones', async ({ page }) => {
  await open(page);

  // As text: Playwright cannot type an argument as recursive as `Json`.
  await page.evaluate(
    (event) => window.devtoolsFixture.emit(JSON.parse(event)),
    JSON.stringify(logEvent('console', 'warn', { args: ['token expires'] }))
  );

  await expect(rows(page).first()).toContainText('token expires');
  await expect(count(page)).toHaveText('5 of 5');
});

test('copies the filtered rows as JSON, oldest first', async ({ page }) => {
  await open(page);
  await page.getByRole('button', { name: 'debug', exact: true }).click();
  await page.getByRole('button', { name: 'info', exact: true }).click();
  await expect(count(page)).toHaveText('2 of 4');

  await page.getByRole('button', { name: 'Copy as JSON' }).click();
  await expect(page.getByRole('button', { name: 'Copied' })).toBeVisible();

  const copied = JSON.parse(
    await page.evaluate(() => navigator.clipboard.readText())
  );
  expect(copied).toMatchObject([
    { name: 'telemetry', level: 'warn', data: { message: 'the sync is slow' } },
    { name: 'uncaught', level: 'error' },
  ]);

  // Another filter shows other rows: the button offers a copy again.
  await page.getByRole('searchbox', { name: 'Search events' }).fill('sync');
  await expect(count(page)).toHaveText('1 of 4');
  await expect(
    page.getByRole('button', { name: 'Copy as JSON' })
  ).toBeVisible();
});

test('Clear empties the view and asks the source to clear', async ({
  page,
}) => {
  await open(page);

  await page.getByRole('button', { name: 'Clear' }).click();

  await expect(page.getByText('No events.')).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute(
    'data-logs-cleared',
    'true'
  );
});
