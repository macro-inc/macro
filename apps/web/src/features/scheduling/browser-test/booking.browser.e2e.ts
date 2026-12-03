import path from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/scheduling/browser-test/index.html';
const screenshots = process.env.SCHEDULING_SCREENSHOT_DIR;

async function capture(page: Page, name: string) {
  if (screenshots)
    await page.screenshot({ path: path.join(screenshots, `${name}.png`) });
}

/** The details step of the fixture's public page, for a time next month. */
async function details(page: Page) {
  await page.clock.install();
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Public booking page' }).click();
  await page
    .getByRole('button', { name: /30 minute meeting/ })
    .first()
    .click();
  await page.getByRole('button', { name: 'Next month' }).click();
  await page.getByRole('button', { name: /\b15, \d{4}$/ }).click();
  await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
  await page.getByLabel('Name').fill('Grace Hopper');
  await page.getByLabel('Email address').fill('grace@example.com');
}

/** Confirm with time paused, so only `clock.runFor` fires the resends. */
async function confirm(page: Page) {
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  await page.getByRole('button', { name: 'Confirm booking' }).click();
}

test('a booking whose answer was lost finishes by itself', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page
    .getByRole('button', { name: 'Simulate lost booking response' })
    .click();
  await confirm(page);

  await expect(page.getByText('Finishing your booking')).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Finishing booking…' })
  ).toBeDisabled();
  await expect(
    page.getByRole('button', { name: '← Choose another time' })
  ).toBeDisabled();
  await capture(page, 'finishing-desktop');

  await page.clock.runFor(1000);
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeVisible();
});

test('a booking that stays unanswered says it is taking longer, then finishes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  const lose = page.getByRole('button', {
    name: /Simulate lost booking response|Losing \d+ booking answers/,
  });
  for (let i = 0; i < 5; i++) await lose.click();
  await confirm(page);

  await page.clock.runFor(1000 + 2000 + 4000);
  await expect(page.getByText('Finishing your booking')).toBeVisible();
  await page.clock.runFor(8000);
  await expect(page.getByText('Still finishing your booking')).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await capture(page, 'still-finishing-desktop');

  await page.clock.runFor(15000);
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeVisible();
});

test('a booking left unanswered stops resending until the visitor tries again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  const lose = page.getByRole('button', {
    name: /Simulate lost booking response|Losing \d+ booking answers/,
  });
  for (let i = 0; i < 7; i++) await lose.click();
  await confirm(page);

  await page.clock.runFor(1000 + 2000 + 4000 + 8000 + 15000 + 15000);
  await expect(
    page.getByText('We couldn’t finish your booking yet')
  ).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: '← Choose another time' })
  ).toBeDisabled();
  await capture(page, 'paused-desktop');

  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeVisible();
});

test('the finishing state fits a phone', async ({ page }) => {
  // The fixture's frame does not scroll, so the phone gets a tall window.
  await page.setViewportSize({ width: 390, height: 1600 });
  await details(page);
  await page
    .getByRole('button', { name: 'Simulate lost booking response' })
    .click();
  await confirm(page);
  const status = page
    .getByRole('status')
    .filter({ hasText: 'Finishing your booking' });
  await expect(status).toBeVisible();
  await status.scrollIntoViewIfNeeded();
  const box = await status.boundingBox();
  expect(box?.width).toBeLessThanOrEqual(390);
  await capture(page, 'finishing-phone');
});

test('a receipt still processing says it updates by itself', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Book as still processing' }).click();
  await confirm(page);
  await expect(
    page.getByRole('heading', { name: 'Updating your booking' })
  ).toBeVisible();
  await expect(
    page.getByText('this page updates by itself', { exact: false })
  ).toBeVisible();
  await capture(page, 'processing-receipt');
});

test('a receipt that could not be read offers Try again', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Receipt unavailable' }).click();
  await confirm(page);
  await expect(
    page.getByText('We could not load this booking.', { exact: false })
  ).toBeVisible();
  await capture(page, 'receipt-unavailable');
  await page.setViewportSize({ width: 390, height: 844 });
  await capture(page, 'receipt-unavailable-phone');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeVisible();
});

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`a booking page that could not be read offers Try again (${viewport.name})`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto(fixture);
    await page
      .getByRole('button', { name: 'Booking page unavailable' })
      .click();
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(
      page.getByText('We could not load this booking page.')
    ).toBeVisible();
    const retry = page.getByRole('button', { name: 'Try again' });
    const box = await retry.boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= viewport.width).toBe(true);
    await capture(page, `booking-page-unavailable-${viewport.name}`);
    await retry.focus();
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('button', { name: /30 minute meeting/ }).first()
    ).toBeVisible();
  });
}

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820 },
  // The fixture's frame does not scroll, so the phone gets a tall window.
  { name: 'phone', width: 390, height: 1600 },
]) {
  test(`a day whose times could not be loaded offers Try again (${viewport.name})`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto(fixture);
    await page.getByRole('button', { name: 'Fail loading times' }).click();
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await page
      .getByRole('button', { name: /30 minute meeting/ })
      .first()
      .click();
    await page.getByRole('button', { name: 'Next month' }).click();
    await page.getByRole('button', { name: /\b15, \d{4}$/ }).click();

    await expect(page.getByRole('alert')).toHaveText(
      'Availability could not be loaded. Please retry or contact the host.'
    );
    await expect(page.getByText('No times available')).toHaveCount(0);
    const retry = page.getByRole('button', { name: 'Try again' });
    await retry.scrollIntoViewIfNeeded();
    const box = await retry.boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= viewport.width).toBe(true);
    await capture(page, `times-unavailable-${viewport.name}`);

    const refresh = page.getByRole('button', { name: 'Refresh' });
    await refresh.focus();
    await page.keyboard.press('Tab');
    await expect(retry).toBeFocused();
    await page.keyboard.press('Enter');
    const twoPm = page.getByRole('button', { name: /^2:00\sPM$/ });
    await expect(twoPm).toBeVisible();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(refresh).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(twoPm).toBeFocused();
  });
}

test('Try again reloads the times of the day that failed', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(fixture);
  const failTimes = page.getByRole('button', {
    name: /^(Fail loading times|Failing \d+ times reads)$/,
  });
  await failTimes.click();
  await failTimes.click();
  await page.getByRole('button', { name: 'Public booking page' }).click();
  await page
    .getByRole('button', { name: /30 minute meeting/ })
    .first()
    .click();
  await page.getByRole('button', { name: 'Next month' }).click();
  const day = page.getByRole('button', { name: /\b15, \d{4}$/ });
  await day.click();
  const retry = page.getByRole('button', { name: 'Try again' });
  await retry.click();
  await expect(failTimes).toHaveText('Fail loading times');
  await expect(page.getByRole('alert')).toBeVisible();
  await retry.click();
  await expect(day).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: /^3:00\sPM$/ }).click();
  await expect(
    page.getByText('Your selected time').locator('..')
  ).toContainText(/\b15, \d{4} at 3:00\sPM/);
});

test('a booking page link that names no page says it is unavailable', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(fixture);
  await page
    .getByRole('button', { name: 'Booking page link not valid' })
    .click();
  await page.getByRole('button', { name: 'Public booking page' }).click();
  await expect(
    page.getByText('This booking page is unavailable.')
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await capture(page, 'booking-page-link-invalid');
});

test('a cancellation whose answer was lost follows the booking', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Lose the cancel answer' }).click();
  await confirm(page);
  await page.getByRole('button', { name: 'Cancel booking' }).click();
  await page.getByRole('button', { name: 'Confirm cancellation' }).click();
  await expect(
    page.getByRole('heading', { name: 'Cancelling your booking' })
  ).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Cancel booking' })
  ).toHaveCount(0);
  await capture(page, 'cancelling');
  await page.clock.runFor(2000);
  await expect(
    page.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeVisible();
  await expect(
    page.getByText('Keep this private link', { exact: false })
  ).toHaveCount(0);
  await capture(page, 'cancelled');
});

test('a receipt link that names no booking says it is not valid', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Receipt link not valid' }).click();
  await confirm(page);
  await expect(
    page.getByText('This booking link isn’t valid.', { exact: false })
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await capture(page, 'receipt-link-invalid');
  await page.setViewportSize({ width: 390, height: 844 });
  await capture(page, 'receipt-link-invalid-phone');
});

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`a person without a calendar is pointed at connecting one (${viewport.name})`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto(`${fixture}?calendar=none`);
    await expect(
      page.getByRole('heading', { name: 'Connect your calendar' })
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'New booking link' })
    ).toHaveCount(0);
    await expect(
      page.getByRole('button', { name: 'Create with agent' })
    ).toHaveCount(0);
    const connect = page.getByRole('button', { name: 'Connect calendar' });
    const box = await connect.boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= viewport.width).toBe(true);
    await capture(page, `connect-calendar-${viewport.name}`);
    await connect.click();
    await expect(
      page.getByText('Connect calendar selected (preview only)')
    ).toBeVisible();
  });
}

test('a person without a calendar sees the same prompt on Availability and Booking page', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(`${fixture}?calendar=none`);
  const tabs = page.getByRole('navigation', { name: 'Booking tabs' });

  await tabs.getByRole('button', { name: 'Availability' }).click();
  await expect(
    page.getByRole('heading', { name: 'Connect your calendar' })
  ).toBeVisible();
  await expect(page.getByText('Set your working hours')).toHaveCount(0);
  await expect(
    page.getByText('Create a schedule to start accepting bookings.')
  ).toHaveCount(0);
  await capture(page, 'connect-calendar-availability');

  await tabs.getByRole('button', { name: 'Booking page' }).click();
  await expect(
    page.getByRole('heading', { name: 'Connect your calendar' })
  ).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Display name' })).toHaveCount(
    0
  );
  await expect(
    page.getByRole('button', { name: 'Save booking page' })
  ).toHaveCount(0);
  await capture(page, 'connect-calendar-booking-page');
  await page.getByRole('button', { name: 'Connect calendar' }).click();
  await expect(
    page.getByText('Connect calendar selected (preview only)')
  ).toBeVisible();
});

test.describe('a German browser', () => {
  test.use({ locale: 'de-DE' });

  test('books in German, with German dates and times', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await page.goto(fixture);
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(page.getByText('Termin finden')).toBeVisible();
    await expect(page.getByText('30 Minuten · Macro-Anruf')).toBeVisible();

    await page
      .getByRole('button', { name: /30 minute meeting/ })
      .first()
      .click();
    await expect(
      page.getByRole('heading', { name: 'Datum & Uhrzeit wählen' })
    ).toBeVisible();
    await page.getByRole('button', { name: 'Nächster Monat' }).click();
    await page.getByRole('button', { name: /, 15\. \S+ \d{4}$/ }).click();
    await page.getByRole('button', { name: /^14:00$/ }).click();
    await page.getByLabel('Name').fill('Grace Hopper');
    await page.getByLabel('E-Mail-Adresse').fill('grace@example.com');
    await capture(page, 'details-german');
    await page.getByRole('button', { name: 'Buchung bestätigen' }).click();

    await expect(
      page.getByRole('heading', { name: 'Ihr Termin ist gebucht' })
    ).toBeVisible();
    await expect(page.getByText(/, 15\. \S+ \d{4} um 14:00$/)).toBeVisible();
    await page.getByRole('button', { name: 'Verschieben' }).click();
    await expect(
      page.getByRole('heading', { name: 'Neue Zeit wählen' })
    ).toBeVisible();
    await capture(page, 'receipt-german');
  });

  test('a day whose times could not be loaded says so in German', async ({
    page,
  }) => {
    await page.goto(fixture);
    await page.getByRole('button', { name: 'Fail loading times' }).click();
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await page
      .getByRole('button', { name: /30 minute meeting/ })
      .first()
      .click();
    await page.getByRole('button', { name: 'Nächster Monat' }).click();
    await page.getByRole('button', { name: /, 15\. \S+ \d{4}$/ }).click();
    await expect(page.getByRole('alert')).toHaveText(
      'Verfügbarkeit konnte nicht geladen werden. Versuchen Sie es erneut oder kontaktieren Sie den Gastgeber.'
    );
    await page.getByRole('button', { name: 'Erneut versuchen' }).click();
    await expect(page.getByRole('button', { name: /^14:00$/ })).toBeVisible();
  });
});

test.describe('a browser in a language Macro does not offer', () => {
  test.use({ locale: 'sw-KE' });

  test('books in English, with English dates and times', async ({ page }) => {
    await page.goto(fixture);
    await page.getByRole('button', { name: 'Public booking page' }).click();
    await expect(page.getByText('Find a time to connect')).toBeVisible();
    await page
      .getByRole('button', { name: /30 minute meeting/ })
      .first()
      .click();
    await page.getByRole('button', { name: 'Next month' }).click();
    await page.getByRole('button', { name: /\b15, \d{4}$/ }).click();
    await expect(
      page.getByRole('button', { name: /^2:00\sPM$/ })
    ).toBeVisible();
  });
});
