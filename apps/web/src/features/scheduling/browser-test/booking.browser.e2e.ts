import path from 'node:path';
import { expect, type Locator, type Page, test } from '@playwright/test';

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
  await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
  await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
  await page.getByLabel('Name').fill('Grace Hopper');
  await page.getByLabel('Email address').fill('grace@example.com');
}

/** Confirm with time paused, so only `clock.runFor` fires the resends. */
async function confirm(page: Page) {
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  await page.getByRole('button', { name: 'Confirm booking' }).click();
}

/** Text a person reads or hears on the page that calls a booking link an event type. */
async function eventTypeWording(page: Page) {
  return page.evaluate(() =>
    [
      document.body.innerText,
      ...[...document.querySelectorAll('[aria-label], [placeholder], [title]')]
        .filter((element) => element.getClientRects().length > 0)
        .flatMap((element) =>
          ['aria-label', 'placeholder', 'title'].map((name) =>
            element.getAttribute(name)
          )
        ),
    ].filter((text) => text && /event types?\b/i.test(text))
  );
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

test('the keyboard lands on the confirmation once a booking is made', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByLabel('Email address').press('Enter');
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeFocused();
});

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true });

  test('a tap on Confirm booking lands on the confirmation', async ({
    page,
  }) => {
    // The fixture's frame does not scroll, so the phone gets a tall window.
    await page.setViewportSize({ width: 390, height: 1600 });
    await details(page);
    await page.getByRole('button', { name: 'Confirm booking' }).tap();
    await expect(
      page.getByRole('heading', { name: 'You’re booked' })
    ).toBeFocused();
  });
});

test('a refused booking gives the keyboard back to the details, under its alert', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Refuse the booking' }).click();
  const email = page.getByLabel('Email address');
  await email.press('Enter');
  await expect(page.getByRole('alert')).toHaveText(/Check your details/);
  await expect(email).toBeFocused();

  const book = page.getByRole('button', { name: 'Confirm booking' });
  await book.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(book).toBeFocused();
  await capture(page, 'refused-focus-desktop');
});

// The fixture's frame does not scroll, so the phone gets a tall window.
for (const viewport of [
  { name: 'desktop', width: 1280, height: 820 },
  { name: 'phone', width: 390, height: 1600 },
]) {
  test(`a time taken first goes back to the times, keeping the details (${viewport.name})`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await details(page);
    await page
      .getByRole('button', { name: 'Take the next chosen time' })
      .click();
    await page.getByLabel('Email address').press('Enter');

    const alert = page.getByRole('alert');
    await expect(alert).toHaveText(
      'That time is no longer available. Choose another time.'
    );
    await expect(alert).toBeFocused();
    await expect(alert).toBeInViewport();
    await expect(
      page.getByRole('heading', { name: 'Available times' })
    ).toBeInViewport();
    await expect(page.getByRole('button', { name: /^2:00\sPM$/ })).toHaveCount(
      0
    );
    await capture(page, `time-taken-${viewport.name}`);

    await page.getByRole('button', { name: /^3:00\sPM$/ }).click();
    await expect(alert).toHaveCount(0);
    await expect(page.getByLabel('Name')).toHaveValue('Grace Hopper');
    await expect(page.getByLabel('Email address')).toHaveValue(
      'grace@example.com'
    );
    await confirm(page);
    await expect(
      page.getByRole('heading', { name: 'You’re booked' })
    ).toBeVisible();
  });
}

test('the keyboard waits on the finishing status, then on Try again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  const lose = page.getByRole('button', {
    name: /Simulate lost booking response|Losing \d+ booking answers/,
  });
  for (let i = 0; i < 7; i++) await lose.click();
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  await page.getByLabel('Email address').press('Enter');

  await expect(
    page.getByRole('status').filter({ hasText: 'Finishing your booking' })
  ).toBeFocused();
  await page.clock.runFor(1000 + 2000 + 4000 + 8000);
  await expect(
    page.getByRole('status').filter({ hasText: 'Still finishing your booking' })
  ).toBeFocused();
  await page.clock.runFor(15000 + 15000);
  const retry = page.getByRole('button', { name: 'Try again' });
  await expect(retry).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeFocused();
});

test('an answer that comes late leaves the keyboard where the visitor took it', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page
    .getByRole('button', { name: 'Simulate lost booking response' })
    .click();
  await confirm(page);
  const status = page
    .getByRole('status')
    .filter({ hasText: 'Finishing your booking' });
  await expect(status).toBeFocused();
  const elsewhere = page.getByRole('button', { name: 'Mobile width' });
  await elsewhere.focus();
  await page.clock.runFor(1000);
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeVisible();
  await expect(elsewhere).toBeFocused();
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
    await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();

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
  const day = page.getByRole('gridcell', { name: /\b15, \d{4}$/ });
  await day.click();
  const retry = page.getByRole('button', { name: 'Try again' });
  await retry.click();
  await expect(failTimes).toHaveText('Fail loading times');
  await expect(page.getByRole('alert')).toBeVisible();
  await retry.click();
  await expect(day).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('button', { name: /^3:00\sPM$/ }).click();
  await expect(
    page.getByText('Your selected time').locator('..')
  ).toContainText(/\b15, \d{4} at 3:00\sPM/);
});

/**
 * The fixture's public page for its 30 minute meeting, on Thursday,
 * December 3, 2026 (UTC), so the keyboard's days are known.
 */
async function openBookingPage(page: Page) {
  await page.clock.install({ time: new Date('2026-12-03T12:00:00Z') });
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Public booking page' }).click();
  await page
    .getByRole('button', { name: /30 minute meeting/ })
    .first()
    .click();
}

const focusedDay = (page: Page) => page.locator('[role="gridcell"]:focus');
const tabStops = (page: Page) =>
  page.locator('[role="gridcell"][tabindex="0"]');
const anyTime = (page: Page) =>
  page.getByRole('button', { name: /^\d{1,2}:\d{2}\s?[AP]M$/ }).first();

test.describe('in a browser west of UTC', () => {
  test.use({ timezoneId: 'America/Los_Angeles' });

  for (const viewport of [
    { name: 'desktop', width: 1280, height: 820 },
    // The fixture's frame does not scroll, so the phone gets a tall window.
    { name: 'phone', width: 390, height: 1600 },
  ]) {
    test(`the month is one Tab stop that the arrow keys move through (${viewport.name})`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      await openBookingPage(page);
      const next = page.getByRole('button', { name: 'Next month' });
      await next.click();
      await next.focus();
      // A new month keeps the focused day of the month, as the app's date pickers do.
      await page.keyboard.press('Tab');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Sunday, January 3, 2027'
      );
      await expect(tabStops(page)).toHaveCount(1);
      await page.keyboard.press('Tab');
      await expect(focusedDay(page)).toHaveCount(0);
      await page.keyboard.press('Shift+Tab');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Sunday, January 3, 2027'
      );

      await page.keyboard.press('ArrowRight');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Monday, January 4, 2027'
      );
      await page.keyboard.press('ArrowDown');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Monday, January 11, 2027'
      );
      await page.keyboard.press('PageDown');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Thursday, February 11, 2027'
      );
      await expect(page.getByText('February 2027')).toBeVisible();
      await page.keyboard.press('PageUp');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Monday, January 11, 2027'
      );
      await page.keyboard.press('End');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Saturday, January 16, 2027'
      );
      await page.keyboard.press('Home');
      await expect(focusedDay(page)).toHaveAccessibleName(
        'Sunday, January 10, 2027'
      );
      await capture(page, `month-keyboard-${viewport.name}`);

      await page.keyboard.press('Enter');
      await expect(focusedDay(page)).toHaveAttribute('aria-selected', 'true');
      await expect(anyTime(page)).toBeVisible();
      await page.keyboard.press('Tab');
      await expect(page.getByRole('button', { name: 'Refresh' })).toBeFocused();
    });
  }

  test('the keyboard cannot move before today', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    const today = 'Thursday, December 3, 2026';
    await page.getByRole('button', { name: 'Next month' }).focus();
    await page.keyboard.press('Tab');
    await expect(focusedDay(page)).toHaveAccessibleName(today);
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('PageUp');
    await expect(focusedDay(page)).toHaveAccessibleName(today);
  });

  test('a new time zone brings the month and its Tab stop to its today', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    const next = page.getByRole('button', { name: 'Next month' });
    await next.click();
    // Already Friday there.
    await page.getByRole('button', { name: 'Timezone' }).click();
    await page.getByLabel('Search timezones').fill('Kiritimati');
    await page
      .getByRole('option', { name: /Kiritimati/ })
      .first()
      .click();
    await expect(page.getByText('December 2026')).toBeVisible();
    await expect(
      page.getByRole('gridcell', { name: 'Thursday, December 3, 2026' })
    ).toBeDisabled();
    await next.focus();
    await page.keyboard.press('Tab');
    await expect(focusedDay(page)).toHaveAccessibleName(
      'Friday, December 4, 2026'
    );
  });

  test('a month without the focused date keeps its Tab stop on its last day', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    const next = page.getByRole('button', { name: 'Next month' });
    await next.focus();
    await page.keyboard.press('Tab');
    for (let week = 0; week < 4; week++) await page.keyboard.press('ArrowDown');
    await expect(focusedDay(page)).toHaveAccessibleName(
      'Thursday, December 31, 2026'
    );
    await next.click();
    await next.click();
    await expect(page.getByText('February 2027')).toBeVisible();
    await expect(tabStops(page)).toHaveCount(1);
    await expect(tabStops(page)).toHaveAccessibleName(
      'Sunday, February 28, 2027'
    );
    await next.focus();
    await page.keyboard.press('Tab');
    await expect(focusedDay(page)).toHaveAccessibleName(
      'Sunday, February 28, 2027'
    );
  });

  test('the keyboard follows a time to the details and back', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await openBookingPage(page);
    await page.getByRole('button', { name: 'Next month' }).click();
    await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
    const time = anyTime(page);
    await time.focus();
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('heading', { name: 'Your details' })
    ).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.getByLabel('Name')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    const back = page.getByRole('button', { name: /Choose another time/ });
    await expect(back).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(time).toBeFocused();
    await expect(
      page.getByRole('gridcell', { name: /\b15, \d{4}$/ })
    ).toHaveAttribute('aria-selected', 'true');
  });
});

test('a time shows the same keyboard ring as a day', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await openBookingPage(page);
  await page.getByRole('button', { name: 'Next month' }).click();
  await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
  await page.getByRole('button', { name: 'Refresh' }).focus();
  await page.keyboard.press('Tab');
  const time = page.locator('[data-starts-at]:focus');
  await expect(time).toHaveCount(1);
  const ring = (locator: Locator) =>
    locator.evaluate((element) =>
      getComputedStyle(element)
        .boxShadow.split(/,(?![^(]*\))/)
        .map((shadow) => shadow.trim())
        .find((shadow) => shadow.endsWith('0px 0px 0px 2px'))
    );
  const timeRing = await ring(time);
  expect(timeRing).toBeTruthy();
  await capture(page, 'time-focus-ring-desktop');

  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  const day = focusedDay(page);
  await expect(day).toHaveCount(1);
  expect(await ring(day)).toBe(timeRing);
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

test('the keyboard stays on the receipt through Cancel and Keep booking', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByLabel('Email address').press('Enter');
  const cancel = page.getByRole('button', { name: 'Cancel booking' });
  await cancel.press('Enter');
  await page.getByRole('button', { name: 'Keep booking' }).press('Enter');
  await expect(cancel).toBeFocused();

  await cancel.press('Enter');
  await page
    .getByRole('button', { name: 'Confirm cancellation' })
    .press('Enter');
  await expect(
    page.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeFocused();
});

test('the keyboard waits on the heading while a cancel finishes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByRole('button', { name: 'Lose the cancel answer' }).click();
  await page.clock.pauseAt(new Date(Date.now() + 1000));
  await page.getByLabel('Email address').press('Enter');
  await page.getByRole('button', { name: 'Cancel booking' }).press('Enter');
  await page
    .getByRole('button', { name: 'Confirm cancellation' })
    .press('Enter');
  await expect(
    page.getByRole('heading', { name: 'Cancelling your booking' })
  ).toBeFocused();
  await page.clock.runFor(2000);
  await expect(
    page.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeFocused();
});

test('the keyboard stays on the receipt through a new time', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByLabel('Email address').press('Enter');
  const reschedule = page.getByRole('button', { name: 'Reschedule' });
  await reschedule.press('Enter');
  await page.getByRole('button', { name: 'Keep current time' }).press('Enter');
  await expect(reschedule).toBeFocused();

  await reschedule.press('Enter');
  await page.getByRole('button', { name: 'Date', exact: true }).press('Enter');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: /^Time Time / })).toBeVisible();
  await page.getByRole('button', { name: 'Confirm new time' }).press('Enter');
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeFocused();
});

test('a refused cancel or new time gives the keyboard back to its button', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await details(page);
  await page.getByLabel('Email address').press('Enter');
  await page
    .getByRole('button', { name: 'Refuse cancels and new times' })
    .click();

  await page.getByRole('button', { name: 'Cancel booking' }).press('Enter');
  const confirmCancel = page.getByRole('button', {
    name: 'Confirm cancellation',
  });
  await confirmCancel.press('Enter');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(confirmCancel).toBeFocused();

  await page.getByRole('button', { name: 'Keep booking' }).press('Enter');
  await page.getByRole('button', { name: 'Reschedule' }).press('Enter');
  await page.getByRole('button', { name: 'Date', exact: true }).press('Enter');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: /^Time Time / })).toBeVisible();
  const confirmTime = page.getByRole('button', { name: 'Confirm new time' });
  await confirmTime.press('Enter');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(confirmTime).toBeFocused();
});

test('a new time taken first is read again for another to be chosen', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 1400 });
  await details(page);
  await page.getByLabel('Email address').press('Enter');
  await page.getByRole('button', { name: 'Take the next chosen time' }).click();

  await page.getByRole('button', { name: 'Reschedule' }).press('Enter');
  await page.getByRole('button', { name: 'Date', exact: true }).press('Enter');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  const time = page.getByRole('button', { name: /^Time Time/ });
  await expect(time).toHaveText(/\d:00\sPM/);
  const taken = (await time.textContent())?.trim() ?? '';
  const confirmTime = page.getByRole('button', { name: 'Confirm new time' });
  await confirmTime.press('Enter');

  const alert = page.getByRole('alert');
  await expect(alert).toHaveText(
    'That time is no longer available. Choose another time.'
  );
  await expect(alert).toBeFocused();
  await expect(time).toHaveText('');
  await expect(confirmTime).toBeDisabled();
  await capture(page, 'reschedule-time-taken');
  await time.press('Enter');
  await expect(page.getByRole('option')).toHaveCount(2);
  await expect(page.getByRole('option', { name: taken })).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(time).toHaveText(/\d:00\sPM/);
  await expect(alert).toHaveCount(0);

  await confirmTime.press('Enter');
  await expect(
    page.getByRole('heading', { name: 'You’re booked' })
  ).toBeFocused();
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

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820, touch: false },
  { name: 'phone', width: 390, height: 844, touch: true },
]) {
  test.describe(viewport.name, () => {
    test.use({ hasTouch: viewport.touch, isMobile: viewport.touch });

    test(`a person without a calendar gets no search over the prompt (${viewport.name})`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      await page.goto(`${fixture}?calendar=none`);
      const prompt = page.getByRole('heading', {
        name: 'Connect your calendar',
      });
      await expect(prompt).toBeVisible();
      await expect(page.getByLabel('Search booking links')).toHaveCount(0);
      await capture(page, `connect-calendar-no-search-${viewport.name}`);

      await page
        .getByRole(viewport.touch ? 'group' : 'navigation', {
          name: viewport.touch ? 'Scheduling views' : 'Booking tabs',
        })
        .getByRole('button', { name: 'Availability' })
        .click();
      await expect(prompt).toBeVisible();
      await expect(page.getByLabel('Search schedules')).toHaveCount(0);
      await capture(
        page,
        `connect-calendar-availability-no-search-${viewport.name}`
      );
    });
  });
}

test('a search typed for a team neither hides the personal prompt nor gets the search shortcut', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(`${fixture}?calendar=none`);
  const prompt = page.getByRole('heading', { name: 'Connect your calendar' });
  await expect(prompt).toBeVisible();
  const shortcut = page.getByRole('button', { name: 'Search shortcut' });
  const status = page.getByRole('status');
  await shortcut.click();
  await expect(status).toHaveText('Search shortcut found no search');

  const owners = page.getByRole('navigation', {
    name: 'Booking calendar owner',
  });
  await owners.getByRole('button', { name: 'Design team' }).click();
  await shortcut.click();
  await expect(status).toHaveText('Search shortcut focused the search');
  await page.keyboard.type('zzz');
  await expect(page.getByText('No matching booking links')).toBeVisible();

  await owners.getByRole('button', { name: 'Personal' }).click();
  await expect(prompt).toBeVisible();
  await expect(page.getByText('No matching booking links')).toHaveCount(0);
  await shortcut.click();
  await expect(status).toHaveText('Search shortcut found no search');

  await page
    .getByRole('navigation', { name: 'Booking tabs' })
    .getByRole('button', { name: 'Bookings' })
    .click();
  await shortcut.click();
  await expect(page.getByLabel('Search bookings')).toBeFocused();
});

test('Scheduling calls a booking link a booking link, also when deleting one', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(fixture);
  const tabs = page.getByRole('navigation', { name: 'Booking tabs' });

  await page
    .getByRole('button', { name: /^Options for / })
    .first()
    .click();
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  await expect(
    page.getByText('Delete this booking link? Existing bookings are kept.')
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Delete booking link' })
  ).toBeVisible();
  expect(await eventTypeWording(page)).toEqual([]);
  await page.getByRole('button', { name: 'Keep' }).click();

  for (const [tab, filters] of [
    ['Bookings', 'Booking filters'],
    ['Insights', 'Insights filters'],
  ]) {
    await tabs.getByRole('button', { name: tab }).click();
    expect(await eventTypeWording(page)).toEqual([]);
    await page.getByRole('button', { name: filters }).click();
    await expect(page.getByLabel('Filter by booking link')).toBeVisible();
    expect(await eventTypeWording(page)).toEqual([]);
    await page.keyboard.press('Escape');
  }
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
    await page.getByRole('gridcell', { name: /, 15\. \S+ \d{4}$/ }).click();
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
    await page.getByRole('gridcell', { name: /, 15\. \S+ \d{4}$/ }).click();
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
    await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
    await expect(
      page.getByRole('button', { name: /^2:00\sPM$/ })
    ).toBeVisible();
  });
});

/** A phone gets the app's 44 px touch targets; desktop keeps compact controls. */
async function expectTapSize(controls: Locator[], touch: boolean) {
  for (const control of controls) {
    await expect(control.first()).toBeVisible();
    for (const one of await control.all()) {
      const height = (await one.boundingBox())?.height ?? 0;
      if (touch) expect(height, `${control}`).toBeGreaterThanOrEqual(44);
      else expect(height, `${control}`).toBeLessThan(44);
    }
  }
}

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820, touch: false },
  // The fixture's frame does not scroll, so the phone gets a tall window.
  // The narrowest common phone: the days have the least room there.
  { name: 'phone', width: 360, height: 1600, touch: true },
]) {
  test.describe(viewport.name, () => {
    test.use({ hasTouch: viewport.touch, isMobile: viewport.touch });

    test(`a booking page's times, fields and buttons fit a finger only on a phone (${viewport.name})`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      await page.clock.install();
      await page.goto(fixture);
      await page.getByRole('button', { name: 'Public booking page' }).click();
      await page
        .getByRole('button', { name: /30 minute meeting/ })
        .first()
        .click();
      await page.getByRole('button', { name: 'Next month' }).click();
      await page.getByRole('gridcell', { name: /\b15, \d{4}$/ }).click();
      const zone = page.getByRole('button', { name: 'Timezone', exact: true });
      await expectTapSize(
        [
          zone,
          page.getByRole('button', { name: 'Previous month' }),
          page.getByRole('button', { name: 'Next month' }),
          page.getByRole('button', { name: 'Refresh' }),
          page.getByRole('button', { name: /^\d{1,2}:\d{2}\s[AP]M$/ }),
        ],
        viewport.touch
      );
      // On desktop the days are wide already; on a phone they are the month's
      // columns, so the whole square is checked.
      if (viewport.touch) {
        const days = page.locator(
          '[role="gridcell"]:not([disabled]):not([aria-disabled="true"])'
        );
        await expect(days.first()).toBeVisible();
        for (const day of await days.all()) {
          const box = await day.boundingBox();
          expect(box?.width, 'day width').toBeGreaterThanOrEqual(44);
          expect(box?.height, 'day height').toBeGreaterThanOrEqual(44);
        }
      }
      await capture(page, `tap-size-times-${viewport.name}`);

      await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
      await expectTapSize(
        [
          zone,
          page.getByRole('button', { name: /Choose another time/ }),
          page.getByLabel('Name'),
          page.getByLabel('Email address'),
          page.getByRole('button', { name: 'Confirm booking' }),
        ],
        viewport.touch
      );
      await capture(page, `tap-size-details-${viewport.name}`);
    });
  });
}
