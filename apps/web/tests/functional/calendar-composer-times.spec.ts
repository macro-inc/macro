import { expect, type Page, test } from '@playwright/test';

function fixtureUrl(params: {
  surface: 'desktop' | 'phone';
  start: string;
  end: string;
}) {
  const query = new URLSearchParams(params);
  return `/tests/functional/calendar-composer-times/index.html?${query.toString()}`;
}

async function openFixture(
  page: Page,
  params: { surface: 'desktop' | 'phone'; start: string; end: string }
) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixtureUrl(params));
}

test.describe('desktop keyboard', () => {
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

  test('Tab after typing a start time that hides the end date lands on End time', async ({
    page,
  }) => {
    await openFixture(page, {
      surface: 'desktop',
      start: '2026-12-09T23:00',
      end: '2026-12-10T01:30',
    });

    const startTime = page.getByRole('combobox', { name: 'Start time' });
    const endTime = page.getByRole('combobox', { name: 'End time' });
    const endDate = page.locator('[data-composer-date="end"]');

    await expect(endDate).toBeVisible();

    await startTime.focus();
    await expect(startTime).toBeFocused();
    await page.keyboard.type('9am');
    await page.keyboard.press('Tab');

    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T09:00'
    );
    await expect(page.getByTestId('range-end')).toHaveText('2026-12-09T11:30');
    await expect(endDate).toHaveCount(0);
    await expect(endTime).toBeFocused();

    // Bring the end back across midnight, then Shift+Tab from End time after
    // bringing it back to the same day.
    await startTime.focus();
    await page.keyboard.type('11pm');
    await page.keyboard.press('Enter');
    await expect(endDate).toBeVisible();

    await endTime.focus();
    await page.keyboard.type('11:30pm');
    await page.keyboard.press('Shift+Tab');

    await expect(page.getByTestId('range-end')).toHaveText('2026-12-09T23:30');
    await expect(endDate).toHaveCount(0);
    await expect(startTime).toBeFocused();
  });

  test('bare hours infer the fitting meridiem for start and end times', async ({
    page,
  }) => {
    await openFixture(page, {
      surface: 'desktop',
      start: '2026-12-09T14:00',
      end: '2026-12-09T15:00',
    });

    const startTime = page.getByRole('combobox', { name: 'Start time' });
    const endTime = page.getByRole('combobox', { name: 'End time' });

    // Afternoon start: bare "3" -> 3:00 pm (and end moves to 4:00 pm).
    await startTime.focus();
    await page.keyboard.type('3');
    await expect(startTime.locator('..')).toContainText('pm');
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T15:00'
    );
    await expect(page.getByTestId('range-end')).toHaveText('2026-12-09T16:00');
    await expect(endTime).toBeFocused();

    // Bare "9" on afternoon start -> 9:00 pm.
    await startTime.focus();
    await page.keyboard.type('9');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T21:00'
    );

    // Explicit morning start, then bare "12" -> noon (12:00 pm), and bare "3"
    // in End time -> 3:00 pm (first 3 after noon).
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('9am');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T09:00'
    );

    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('12');
    await expect(startTime.locator('..')).toContainText('pm');
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T12:00'
    );
    await expect(endTime).toBeFocused();

    await page.keyboard.type('3');
    await expect(endTime.locator('..')).toContainText('pm');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-end')).toHaveText('2026-12-09T15:00');

    // Early-morning start: bare "12" -> midnight (12:00 am).
    await startTime.focus();
    await page.keyboard.type('12:30am');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T00:30'
    );

    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('12');
    await expect(startTime.locator('..')).toContainText('am');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T00:00'
    );

    // Multi-character typed time (3:30pm) keeps the cursor at the end, and
    // Escape restores the previous value.
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('3:30pm');
    await expect(startTime).toHaveValue('3:30pm');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T00:00'
    );
  });
});

test.describe('phone keyboard', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('off-grid end time typed before start moves to the next day and bare hours infer meridiem', async ({
    page,
  }) => {
    await openFixture(page, {
      surface: 'phone',
      start: '2026-12-09T21:00',
      end: '2026-12-09T21:30',
    });

    const startTime = page.getByRole('combobox', { name: 'Start time' });
    const endTime = page.getByRole('combobox', { name: 'End time' });
    const createButton = page.getByTestId('create-event');

    // Off-grid "810p" after 9:00 pm start rolls onto the next day without error.
    await endTime.focus();
    await page.keyboard.type('810p');
    await page.keyboard.press('Enter');

    await expect(page.getByTestId('range-end')).toHaveText('2026-12-10T20:10');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(createButton).toBeEnabled();

    // Bare "3" on a 9:00 pm start resolves to 3:00 pm (same PM half).
    await startTime.focus();
    await page.keyboard.type('3');
    await expect(startTime.locator('..')).toContainText('pm');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T15:00'
    );

    // Explicit 9am, then bare "12" resolves to noon (12:00 pm).
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('9am');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T09:00'
    );

    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('12');
    await expect(startTime.locator('..')).toContainText('pm');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('range-start')).toHaveText(
      '2026-12-09T12:00'
    );
  });
});

test.describe('time zone picker', () => {
  test.use({
    viewport: { width: 1280, height: 800 },
    hasTouch: false,
    locale: 'en-US',
    timezoneId: 'UTC',
  });

  const trigger = (page: Page) =>
    page.getByRole('button', { name: 'Time zone', exact: true });
  const highlighted = (page: Page) =>
    page.locator('[role="option"][data-highlighted]');

  async function searchFor(page: Page, query: string) {
    await openFixture(page, {
      surface: 'desktop',
      start: '2026-12-09T10:00',
      end: '2026-12-09T11:00',
    });
    await trigger(page).focus();
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('combobox', { name: 'Search timezones' })
    ).toBeFocused();
    await page.keyboard.type(query);
  }

  test('typing highlights the first match and Enter picks it', async ({
    page,
  }) => {
    await searchFor(page, 'New York');
    await expect(highlighted(page)).toHaveAttribute(
      'data-key',
      'America/New_York'
    );
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('time-zone')).toHaveText('America/New_York');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await expect(trigger(page)).toBeFocused();
  });

  test('the arrows move the highlight and Enter picks the moved one', async ({
    page,
  }) => {
    await searchFor(page, 'Indiana');
    const options = page.getByRole('option');
    const first = await options.first().getAttribute('data-key');
    const second = await options.nth(1).getAttribute('data-key');
    await expect(highlighted(page)).toHaveAttribute('data-key', first ?? '');
    await page.keyboard.press('ArrowDown');
    await expect(highlighted(page)).toHaveAttribute('data-key', second ?? '');
    await page.keyboard.press('ArrowUp');
    await expect(highlighted(page)).toHaveAttribute('data-key', first ?? '');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('time-zone')).toHaveText(second ?? '');
  });

  test('Escape closes without changing the zone and returns to the trigger', async ({
    page,
  }) => {
    await searchFor(page, 'Tokyo');
    const zone = await page.getByTestId('time-zone').textContent();
    await expect(highlighted(page)).toHaveAttribute('data-key', 'Asia/Tokyo');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await expect(page.getByTestId('time-zone')).toHaveText(zone ?? '');
    await expect(trigger(page)).toBeFocused();
    await expect(page.locator('html')).not.toHaveAttribute(
      'data-escape-reached-page',
      'true'
    );
  });

  test('a trailing space, as phone keyboards add after a word, still matches', async ({
    page,
  }) => {
    await searchFor(page, 'Tokyo ');
    await expect(highlighted(page)).toHaveAttribute('data-key', 'Asia/Tokyo');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('time-zone')).toHaveText('Asia/Tokyo');
  });

  test('opening with the keyboard highlights the current zone in view', async ({
    page,
  }) => {
    await searchFor(page, 'Tokyo');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('time-zone')).toHaveText('Asia/Tokyo');
    for (const key of ['Enter', ' ', 'ArrowDown', 'ArrowUp']) {
      await expect(trigger(page)).toBeFocused();
      await page.keyboard.press(key);
      await expect(
        page.getByRole('combobox', { name: 'Search timezones' })
      ).toBeFocused();
      await expect(highlighted(page)).toHaveAttribute('data-key', 'Asia/Tokyo');
      await expect
        .poll(() =>
          highlighted(page).evaluate((option) => {
            const list = option
              .closest('[role="listbox"]')
              ?.getBoundingClientRect();
            const row = option.getBoundingClientRect();
            return !!list && row.top >= list.top && row.bottom <= list.bottom;
          })
        )
        .toBe(true);
      await page.keyboard.press('ArrowDown');
      await expect(highlighted(page)).not.toHaveAttribute(
        'data-key',
        'Asia/Tokyo'
      );
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('time-zone')).toHaveText('Asia/Tokyo');
    }
  });

  test('Enter on the current zone keeps it and closes', async ({ page }) => {
    await searchFor(page, 'Tokyo');
    await page.keyboard.press('Enter');
    await expect(trigger(page)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(highlighted(page)).toHaveAttribute('data-key', 'Asia/Tokyo');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await expect(page.getByTestId('time-zone')).toHaveText('Asia/Tokyo');
    await expect(trigger(page)).toBeFocused();
  });

  test('a pointer still picks any match', async ({ page }) => {
    await searchFor(page, 'Tokyo');
    await page.getByRole('option', { name: /Asia\/Tokyo/ }).click();
    await expect(page.getByTestId('time-zone')).toHaveText('Asia/Tokyo');
  });
});
