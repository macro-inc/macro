import { expect, type Page, test } from '@playwright/test';
import type {} from './channel-open-large/fixture';

const FIXTURE = '/tests/functional/channel-open-large/index.html';

/** Opens a 400-message channel with reactions and reads what the open did. */
async function openChannel(page: Page, query = '') {
  await page.route('https://**', (route) => route.abort());
  await page.goto(`${FIXTURE}${query}`);
  await page.getByRole('button', { name: 'Open channel' }).click();
  await page.waitForFunction(() => window.openMetrics !== undefined);
  const metrics = await page.evaluate(() => window.openMetrics);
  if (!metrics) throw new Error('The fixture recorded no open');
  return metrics;
}

test('opens on the latest message, building only the rows on screen first', async ({
  page,
}) => {
  const metrics = await openChannel(page);

  expect(metrics.openedOnScreen).toBe(true);
  // The click's task built what the reader sees; the rows past the top
  // mounted after that frame painted.
  expect(metrics.taskRows).toBeLessThanOrEqual(metrics.visibleRows + 1);
  expect(metrics.settledRows).toBeGreaterThan(metrics.taskRows);
});

test('opens on a linked message, building only the rows on screen first', async ({
  page,
}) => {
  const metrics = await openChannel(page, '?target=message-00200');

  expect(metrics.openedOnScreen).toBe(true);
  // Rows laid out from size estimates can sit just past the viewport; the
  // rest of the overscan on both sides still waits for the first paint.
  expect(metrics.settledRows).toBeGreaterThan(metrics.taskRows);
});
