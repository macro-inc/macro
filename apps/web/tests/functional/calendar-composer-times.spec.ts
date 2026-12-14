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

  test('abbreviations, common names and accents highlight the main zone', async ({
    page,
  }) => {
    await searchFor(page, 'est');
    await expect(highlighted(page)).toHaveAttribute(
      'data-key',
      'America/New_York'
    );
    for (const [query, zone] of [
      ['PST', 'America/Los_Angeles'],
      ['ist', /^Asia\/(Calcutta|Kolkata)$/],
      ['cst', 'America/Chicago'],
      ['eastern', 'America/New_York'],
      ['tok', 'Asia/Tokyo'],
      ['são paulo', 'America/Sao_Paulo'],
    ] as const) {
      await page.keyboard.press('Escape');
      await expect(trigger(page)).toBeFocused();
      await page.keyboard.press('Enter');
      await expect(
        page.getByRole('combobox', { name: 'Search timezones' })
      ).toBeFocused();
      await page.keyboard.type(query);
      await expect(highlighted(page)).toHaveAttribute('data-key', zone);
      await expect(page.getByRole('option').first()).toHaveAttribute(
        'data-key',
        zone
      );
    }
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('time-zone')).toHaveText('America/Sao_Paulo');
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

for (const phone of [false, true]) {
  test.describe(`task cards on ${phone ? 'phone' : 'desktop'}`, () => {
    test.use({
      viewport: { width: phone ? 390 : 1440, height: 900 },
      hasTouch: phone,
      isMobile: phone,
      timezoneId: 'UTC',
    });

    async function cards(page: Page, query = '') {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.goto(
        `/tests/functional/calendar-composer-times/index.html?mode=task-cards${query}`
      );
    }

    test('a flag below an all-day event opens without completing, and returns keyboard focus', async ({
      page,
    }) => {
      await cards(page);
      const flag = page.locator('.fc-event.calendar-task-due');
      await expect(
        page.getByText('[dev-verify] All-day event', { exact: true })
      ).toBeVisible();
      await flag.click();
      await expect(page.getByTestId('task-completed')).toHaveText('false');
      await expect(
        page.getByRole('button', { name: 'Plan time', exact: true })
      ).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(flag).toBeFocused();
      for (const key of ['Enter', 'Space']) {
        await page.keyboard.press(key);
        await expect(
          page.getByRole('button', { name: 'Change due date' })
        ).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(flag).toBeFocused();
      }
    });

    test('moving a deadline out of the grid keeps the card beside its previous position', async ({
      page,
    }) => {
      await cards(page, '&move-due=1');
      await page.locator('.fc-event.calendar-task-due').click();
      const card = page.getByRole('dialog', {
        name: '[dev-verify] Review launch checklist',
        exact: true,
      });
      const before = await card.boundingBox();
      if (!phone) {
        // FullCalendar briefly hides connected event nodes before removing them.
        await page
          .locator('.fc-event.calendar-task-due')
          .evaluate((element) => {
            (element as HTMLElement).style.display = 'none';
          });
        await page.evaluate(() => window.dispatchEvent(new Event('resize')));
        await expect
          .poll(async () => Math.abs((await card.boundingBox())!.x - before!.x))
          .toBeLessThan(2);
      }
      await page.getByRole('button', { name: 'Change due date' }).click();
      await page.getByPlaceholder(/Set due date/).fill('Dec 21');
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('due-saved')).toHaveText('1');
      await expect(page.locator('.fc-event.calendar-task-due')).toHaveCount(0);
      await expect(card).toBeVisible();
      if (!phone)
        await expect
          .poll(async () => Math.abs((await card.boundingBox())!.x - before!.x))
          .toBeLessThan(2);
    });

    test('another assignee has a read-only deadline and no planning action', async ({
      page,
    }) => {
      await cards(page, '&owner=other');
      await page.locator('.fc-event.calendar-task-due').focus();
      await page.keyboard.press('Enter');
      await expect(
        page.getByText('Due date · View only', { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'Change due date' })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Dec 11, 2026', exact: true })
      ).toHaveAttribute('aria-disabled', 'true');
      await expect(
        page.getByRole('button', { name: 'Plan time', exact: true })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Remove from calendar', exact: true })
      ).toHaveCount(0);
      await expect(
        page.getByRole('checkbox', { name: /Complete/ }).last()
      ).toHaveAttribute('aria-disabled', 'true');
    });

    for (const key of phone ? ['tap'] : ['Enter', 'Space']) {
      test(`a task on the calendar only because I added it leaves from its card (${key})`, async ({
        page,
      }) => {
        await cards(page, '&owner=other&added=1');
        const flag = page.locator('.fc-event.calendar-task-due');
        await flag.focus();
        await page.keyboard.press('Enter');
        const card = page.getByRole('dialog', {
          name: '[dev-verify] Review launch checklist',
          exact: true,
        });
        await expect(
          card.getByText('Due date · View only', { exact: true })
        ).toBeVisible();
        const remove = card.getByRole('button', {
          name: 'Remove from calendar',
          exact: true,
        });
        if (key === 'tap') {
          await remove.tap();
        } else {
          await page.keyboard.press('Tab');
          await expect(
            card.getByRole('button', { name: 'Dec 11, 2026', exact: true })
          ).toBeFocused();
          await page.keyboard.press('Tab');
          await expect(remove).toBeFocused();
          await page.keyboard.press(key);
        }
        await expect(page.getByTestId('due-removed')).toHaveText('1');
        await expect(flag).toHaveCount(0);
        await expect(card).toHaveCount(0);
        if (!phone)
          await expect
            .poll(() =>
              page.evaluate(
                () =>
                  document.activeElement?.matches(
                    '.fc-day[data-date="2026-12-11"]'
                  ) ?? false
              )
            )
            .toBe(true);
      });
    }

    test('planning and completing are distinct from opening the task', async ({
      page,
    }) => {
      await cards(page);
      await page.locator('.fc-event.calendar-task-due').focus();
      await page.keyboard.press('Enter');
      await page
        .getByRole('button', { name: 'Plan time', exact: true })
        .click();
      await expect(page.getByTestId('planned')).toHaveText('true');
      await expect(page.getByTestId('due-opened')).toHaveText('1');
      await page
        .getByRole('checkbox', { name: /Complete/ })
        .last()
        .click();
      await expect(page.getByTestId('task-completed')).toHaveText('true');
      await expect(
        page.getByRole('button', { name: 'Plan time', exact: true })
      ).toHaveCount(0);
    });

    test('running and completed sessions preserve their action states', async ({
      page,
    }) => {
      await cards(page, '&state=running');
      await page.locator('.fc-event.calendar-task-session').first().click();
      await expect(
        page.getByRole('button', { name: /Stop.*24:18/ })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'Start timer', exact: true })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Log 1h', exact: true })
      ).toHaveCount(0);
      await page.getByRole('button', { name: /Stop.*24:18/ }).click();
      await expect(
        page.getByRole('button', { name: 'Start timer', exact: true })
      ).toBeVisible();
      await cards(page, '&state=completed');
      await page.locator('.fc-event.calendar-task-session').first().click();
      await expect(
        page.getByText('Completed · Planned time', { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'Duration', exact: true })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Start timer', exact: true })
      ).toHaveCount(0);
    });

    test('duration edits an overnight session and nested Escape preserves its card', async ({
      page,
    }) => {
      await cards(page);
      const session = page.locator('.fc-event.calendar-task-session').first();
      await session.scrollIntoViewIfNeeded();
      await session.click();
      await page.getByRole('button', { name: 'Duration', exact: true }).click();
      await page
        .getByRole('menuitemradio', { name: '2h', exact: true })
        .click();
      await expect(page.getByTestId('session-end')).toHaveText(
        '2026-12-12T01:30:00.000Z'
      );
      await page.getByRole('button', { name: 'Duration', exact: true }).click();
      await page.keyboard.press('Escape');
      await expect(
        page.getByRole('button', { name: 'Start timer', exact: true })
      ).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(session).toBeFocused();
    });

    test('planned clock fields use the card value typography', async ({
      page,
    }) => {
      if (!phone) await page.setViewportSize({ width: 1600, height: 900 });
      await cards(page);
      await page.evaluate(() => {
        document.documentElement.dataset.themeLight = 'true';
      });
      await page.locator('.fc-event.calendar-task-session').first().click();
      for (const name of ['Planned start time', 'Planned end time']) {
        const input = page.getByRole(phone ? 'button' : 'combobox', { name });
        await expect(input).toHaveCSS('font-size', phone ? '15px' : '14px');
        if (!phone) await expect(input).toHaveCSS('font-weight', '400');
      }
    });
  });
}
