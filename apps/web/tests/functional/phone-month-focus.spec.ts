import { expect, type Page, test } from '@playwright/test';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

const DAY_SHEET = '[role="dialog"][aria-label="Day events"]';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

const open = (page: Page, query = '') =>
  page.goto(`/tests/functional/phone-month-focus/index.html${query}`);

const expectNoDaySheet = async (page: Page) => {
  await expect(page.locator('html')).not.toHaveAttribute(
    'data-day-sheet-shown',
    'true'
  );
  await expect(page.locator(DAY_SHEET)).toHaveCount(0);
};

test('an event opened from search opens on its day without the day sheet', async ({
  page,
}) => {
  await open(page);
  await expect(page.getByTestId('selected')).toHaveText('planning 2026-12-16');
  await expectNoDaySheet(page);
});

test('an event that loads after the search result opens the same way', async ({
  page,
}) => {
  await open(page, '?late');
  await expect(page.getByTestId('selected')).toHaveText('planning 2026-12-16');
  await expectNoDaySheet(page);
});

test('an event on a hidden weekend opens over the month without the day sheet', async ({
  page,
}) => {
  await open(page, '?weekend');
  await expect(page.getByTestId('selected')).toHaveText('planning month');
  await expectNoDaySheet(page);
});

test('tapping a day still lists its events in the day sheet', async ({
  page,
}) => {
  await open(page);
  const selected = page.getByTestId('selected');
  await expect(selected).toHaveText('planning 2026-12-16');
  await page.locator('[data-date="2026-12-16"]').tap();
  const sheet = page.locator(DAY_SHEET);
  await expect(sheet).toBeVisible();
  await sheet.getByText('Planning').tap();
  await expect(sheet).toHaveCount(0);
  await expect(selected).toHaveText('planning 2026-12-16, planning 2026-12-16');
});
