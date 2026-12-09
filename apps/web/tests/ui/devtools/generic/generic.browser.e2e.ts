import { expect, type Page, test } from '@playwright/test';
import { BUFFERED, fixtureEvent } from './fixture';

const rows = (page: Page) => page.getByTestId('devtools-event-row');
const count = (page: Page) => page.getByTestId('devtools-event-count');

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Generic fixture' }).click();
  await expect(rows(page).first()).toContainText(`event-${BUFFERED}`);
}

/** Reports event `seq` on the live client, as the source would. */
async function emit(page: Page, seq: number) {
  // As text: Playwright cannot type an argument as recursive as `Json`.
  await page.evaluate(
    (event) => window.devtoolsFixture.emit(JSON.parse(event)),
    JSON.stringify(fixtureEvent(seq))
  );
}

test('shows a new event live, above the older ones', async ({ page }) => {
  await open(page);

  await emit(page, BUFFERED + 1);

  await expect(rows(page).first()).toContainText(`event-${BUFFERED + 1}`);
  await expect(rows(page).nth(1)).toContainText(`event-${BUFFERED}`);
});

test('keeps a row in place when a new event comes in above it', async ({
  page,
}) => {
  await open(page);
  await page
    .getByRole('list', { name: 'Events' })
    .evaluate((list) => list.scrollTo(0, 300));
  const row = rows(page).filter({ hasText: /event-4983$/ });
  await expect(row).toBeInViewport();
  const before = await row.boundingBox();

  await emit(page, BUFFERED + 1);

  await expect(count(page)).toHaveText('5001 of 5001');
  expect(await row.boundingBox()).toEqual(before);
});

test('renders only the rows in view of 5,000 events', async ({ page }) => {
  await open(page);
  await expect(count(page)).toHaveText('5000 of 5000');

  expect(await rows(page).count()).toBeLessThan(100);

  // The oldest event is there once the list scrolls to it.
  await page
    .getByRole('list', { name: 'Events' })
    .evaluate((list) => list.scrollTo(0, list.scrollHeight));
  await expect(rows(page).last()).toContainText(/event-1$/);
  expect(await rows(page).count()).toBeLessThan(100);
});

test('hides rows with the level filter and the search', async ({ page }) => {
  await open(page);

  // Every fourth event is an error: 4999 is one, 5000 is not.
  await page.getByRole('button', { name: 'error', exact: true }).click();
  await expect(count(page)).toHaveText('3750 of 5000');
  await expect(rows(page).nth(1)).toContainText('event-4998');

  const search = page.getByRole('searchbox', { name: 'Search events' });
  await search.fill('EVENT-4998');
  await expect(count(page)).toHaveText('1 of 5000');
  await expect(rows(page)).toContainText(['event-4998']);

  // The search also reads `data`. An error stays hidden by its level.
  await search.fill('key-4997');
  await expect(rows(page)).toContainText(['event-4997']);
  await search.fill('key-4999');
  await expect(page.getByText('No events.')).toBeVisible();
});

test('holds new events while paused and shows them on Resume', async ({
  page,
}) => {
  await open(page);

  await page.getByRole('button', { name: 'Pause' }).click();
  await emit(page, BUFFERED + 1);
  // Longer than the table waits before it shows a new event.
  await page.waitForTimeout(300);
  await expect(rows(page).first()).toContainText(`event-${BUFFERED}`);
  await expect(count(page)).toHaveText('5000 of 5000');

  await page.getByRole('button', { name: 'Resume' }).click();
  await expect(rows(page).first()).toContainText(`event-${BUFFERED + 1}`);
});

test('expands a row to show its data', async ({ page }) => {
  await open(page);
  const first = rows(page).first();

  await first.getByRole('button', { expanded: false }).click();
  await expect(first).toContainText(`"key": "key-${BUFFERED}"`);
});

test('clears the view and goes on with new events', async ({ page }) => {
  await open(page);

  await page.getByRole('button', { name: 'Clear' }).click();
  await expect(page.getByText('No events.')).toBeVisible();

  await emit(page, BUFFERED + 1);
  await expect(count(page)).toHaveText('1 of 1');
});

test('runs an action with a JSON argument and shows what it answers', async ({
  page,
}) => {
  await open(page);
  const outcome = page.getByTestId('devtools-action-outcome');
  const argument = page.getByRole('textbox', { name: 'Action argument' });

  await argument.fill('{"id": 7}');
  await page.getByRole('button', { name: 'echo' }).click();
  await expect(outcome).toContainText('echo returned');
  await expect(outcome).toBeInViewport({ ratio: 1 });
  await expect(outcome).toContainText('"id": 7');

  await page.getByRole('button', { name: 'fail' }).click();
  await expect(outcome).toContainText('fail failed');
  await expect(outcome).toContainText('the action failed');

  await argument.fill('{not json');
  await page.getByRole('button', { name: 'echo' }).click();
  await expect(outcome).toContainText('The argument is not valid JSON.');
});

test('disables the action buttons for a capture file', async ({ page }) => {
  await open(page);

  await page.evaluate(() => window.devtoolsFixture.openCapture('capture.json'));
  await page.getByRole('tab', { name: 'Captured source' }).click();

  await expect(page.getByRole('button', { name: 'reset' })).toBeDisabled();
  await expect(
    page.getByText('A capture file cannot run actions.')
  ).toBeVisible();
});
