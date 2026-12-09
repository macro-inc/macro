import { expect, type Page, test } from '@playwright/test';
import { CAPTURE } from './saved-capture';

/** Chooses `content` as the capture file in the Capture tab's picker. */
async function openFile(page: Page, name: string, content: string) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  await page.getByLabel('Capture file').setInputFiles({
    name,
    mimeType: 'application/json',
    buffer: Buffer.from(content),
  });
}

test('shows what a capture file saved in every tab', async ({ page }) => {
  await openFile(page, 'saved.json', JSON.stringify(CAPTURE));

  await expect(page.getByTestId('devtools-client-banner')).toContainText(
    'Showing saved.json'
  );

  await page.getByRole('tab', { name: 'Logs' }).click();
  // Newest first, as every event table shows them.
  await expect(page.getByTestId('devtools-event-row')).toContainText([
    'uncaught',
    'console',
  ]);
});

test('says what is wrong with a bad file and stays on the live client', async ({
  page,
}) => {
  await openFile(page, 'old.json', JSON.stringify({ ...CAPTURE, version: 2 }));

  await expect(page.getByRole('alert')).toContainText(
    'The file is not a capture'
  );
  await expect(page.getByRole('alert')).toContainText('"version"');
  await expect(page.getByTestId('devtools-client-banner')).toHaveCount(0);
  // The live client's sources still have their tabs, and the picker takes
  // another file.
  await expect(page.getByRole('tab', { name: 'Panel fixture' })).toBeVisible();
  await page.getByLabel('Capture file').setInputFiles({
    name: 'notes.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('not json'),
  });
  await expect(page.getByRole('alert')).toHaveText('The file is not JSON.');
});

test('moves the recording to a clicked event', async ({ page }) => {
  await openFile(page, 'saved.json', JSON.stringify(CAPTURE));
  const recorded = page.getByTestId('replay-frame').frameLocator('iframe');
  const rows = page.getByTestId('devtools-event-row');
  const time = page.getByTestId('replay-time');

  await expect(recorded.getByText('recorded page')).toBeVisible();
  await expect(time).toHaveText('0:00 / 0:10');
  await expect(recorded.getByText('added after 3 seconds')).toHaveCount(0);

  // The cache call, 4 seconds in: the page got its second paragraph at 3.
  await rows.filter({ hasText: 'call' }).getByRole('button').click();

  await expect(time).toHaveText('0:04 / 0:10');
  await expect(recorded.getByText('added after 3 seconds')).toBeVisible();
  // The events up to that time are marked, the later one is not.
  await expect(rows.filter({ hasText: 'console' })).toHaveAttribute(
    'data-marked'
  );
  await expect(rows.filter({ hasText: 'call' })).toHaveAttribute('data-marked');
  await expect(rows.filter({ hasText: 'uncaught' })).not.toHaveAttribute(
    'data-marked'
  );
});

test('marks events as the recording plays past them', async ({ page }) => {
  await openFile(page, 'saved.json', JSON.stringify(CAPTURE));
  const controls = page.getByRole('group', { name: 'Replay controls' });
  const logged = page
    .getByTestId('devtools-event-row')
    .filter({ hasText: 'console' });
  await expect(logged).not.toHaveAttribute('data-marked');

  await controls.getByRole('button', { name: 'Play' }).click();

  // The log line is 1 second in.
  await expect(logged).toHaveAttribute('data-marked');
  await controls.getByRole('button', { name: 'Pause' }).click();
  await expect(controls.getByRole('button', { name: 'Play' })).toBeVisible();
});

test('shows a still as one frame with no controls', async ({ page }) => {
  const still = { ...CAPTURE, rrweb: CAPTURE.rrweb.slice(0, 2) };
  await openFile(page, 'still.json', JSON.stringify(still));

  await expect(
    page
      .getByTestId('replay-frame')
      .frameLocator('iframe')
      .getByText('recorded page')
  ).toBeVisible();
  await expect(page.getByTestId('devtools-event-row')).toHaveCount(3);
  await expect(
    page.getByRole('group', { name: 'Replay controls' })
  ).toHaveCount(0);
});

test('shows only the events of a capture with no recording', async ({
  page,
}) => {
  await openFile(page, 'bare.json', JSON.stringify({ ...CAPTURE, rrweb: [] }));

  await expect(page.getByText('This capture has no recording.')).toBeVisible();
  await expect(page.getByTestId('devtools-event-row')).toHaveCount(3);
  await expect(page.getByTestId('replay-frame')).toHaveCount(0);
  // A capture file has no page to record or save.
  await expect(page.getByRole('switch', { name: 'Record' })).toHaveCount(0);
});
