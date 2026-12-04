import { expect, type Locator, type Page, test } from '@playwright/test';
import en from '../../../lib/i18n/locales/en';
import {
  answerCalendar,
  organizedEvent,
  type WireItem,
} from './calendar-routes';
import { LANGUAGES, wordsIn } from './language';
import { openFixture } from './serve-from-node';

// Friday 10:00 to Sunday 20:00, New York time: three days, across the end of
// the week of 30 December 2029.
const offsite = () =>
  organizedEvent({
    id: 'event-offsite',
    title: 'Offsite',
    startsAt: '2030-01-04T15:00:00Z',
    endsAt: '2030-01-07T01:00:00Z',
  });

// One hour on Wednesday, on two of the viewer's calendars.
const standup = () =>
  organizedEvent({
    id: 'event-standup',
    title: 'Standup',
    startsAt: '2030-01-02T15:00:00Z',
    endsAt: '2030-01-02T16:00:00Z',
    calendarIds: ['calendar-1', 'calendar-2'],
  });

// Tuesday 10:00 to Wednesday 20:00, New York time: one of three trips that
// fill the same two days.
const trip = (name: string) =>
  organizedEvent({
    id: `event-trip-${name}`,
    title: `Trip ${name}`,
    startsAt: '2030-01-01T15:00:00Z',
    endsAt: '2030-01-03T01:00:00Z',
  });

// Twelve half-hour meetings on Friday, enough to fold a two-digit count into
// the month's "+N more".
const meetings = () =>
  Array.from({ length: 12 }, (_, index) => {
    const hour = String(13 + (index % 8)).padStart(2, '0');
    return organizedEvent({
      id: `event-meeting-${index}`,
      title: `Meeting ${index}`,
      startsAt: `2030-01-04T${hour}:00:00Z`,
      endsAt: `2030-01-04T${hour}:30:00Z`,
    });
  });

async function openGrid(
  page: Page,
  view: 'week' | 'month',
  options: {
    surface?: 'page';
    now?: string;
    tasks?: boolean;
    events?: WireItem[];
  } = {}
) {
  // The calendar only reads ranges near today.
  await page.clock.setFixedTime(
    new Date(options.now ?? '2030-01-02T15:00:00Z')
  );
  await answerCalendar(page, {
    events: options.events ?? [offsite(), standup()],
  });
  const search = new URLSearchParams({ view });
  if (options.surface) search.set('surface', options.surface);
  if (options.tasks) search.set('tasks', '1');
  await openFixture(page, `/grid.html?${search}`);
}

/** The all-day row's cell for a day of the week, `yyyy-MM-dd`. */
const allDayCell = (page: Page, date: string) =>
  page.locator(`.fc-timegrid .fc-daygrid-day[data-date="${date}"]`);

async function edges(locator: Locator) {
  const box = await locator.boundingBox();
  if (!box) throw new Error('not on screen');
  return { left: box.x, right: box.x + box.width };
}

test.describe('events on the calendar grid', () => {
  // Class web-cal-grid-rendering: when this fails, a timed event that runs
  // over several days is cut into a tall block per day in the hour grid (or
  // sits on the wrong days) instead of one bar in the all-day row across the
  // days it covers.
  test('a three-day timed event is one bar across its days in the week', async ({
    page,
  }) => {
    await openGrid(page, 'week');

    const bars = page.locator('.fc-daygrid-event', { hasText: 'Offsite' });
    await expect(bars).toHaveCount(1);
    await expect(
      page.locator('.fc-timegrid-event', { hasText: 'Offsite' })
    ).toHaveCount(0);

    const bar = await edges(bars);
    const friday = await edges(
      page.getByRole('columnheader', { name: 'January 4, 2030' })
    );
    const saturday = await edges(
      page.getByRole('columnheader', { name: 'January 5, 2030' })
    );
    expect(Math.abs(bar.left - friday.left)).toBeLessThan(12);
    expect(Math.abs(bar.right - saturday.right)).toBeLessThan(12);
  });

  // Class web-cal-grid-rendering: when this fails, a meeting that is on two
  // of the viewer's calendars is drawn as two blocks side by side.
  test('a meeting on two of the calendars is one block', async ({ page }) => {
    await openGrid(page, 'week');

    await expect(
      page.locator('.fc-timegrid-event', { hasText: 'Standup' })
    ).toHaveCount(1);
  });

  // Class web-cal-grid-rendering: when this fails, the month shows a
  // multi-day event with a piece missing or repeated in a week row, or the
  // two-calendar meeting twice.
  test('the month shows one piece of a multi-day event per week row', async ({
    page,
  }) => {
    await openGrid(page, 'month');

    await expect(
      page.locator('.fc-daygrid-event', { hasText: 'Offsite' })
    ).toHaveCount(2);
    await expect(
      page.locator('.fc-daygrid-event', { hasText: 'Standup' })
    ).toHaveCount(1);
  });

  // Class web-cal-grid-rendering: when this fails, pointing at the current
  // time on the calendar page's week, on a day that is the week's first,
  // shows the time cut off at the grid's left edge.
  test('the page shows the whole current time when today is the week’s first day', async ({
    page,
  }) => {
    // Sunday 30 December 2029, 10:05 in New York.
    await openGrid(page, 'week', {
      surface: 'page',
      now: '2029-12-30T15:05:00Z',
    });
    await expect(page.locator('.calendar-embed')).toHaveCount(0);
    await expect(
      page.locator('.fc-timegrid-axis + .fc-timegrid-col.fc-day-today')
    ).toHaveAttribute('data-date', '2029-12-30');
    await page.locator('.fc-timegrid-now-indicator-line').hover();
    const pill = page.locator('.calendar-now-axis-indicator');
    const time = page.locator('.calendar-now-time');
    await expect(time).toHaveText('10:05am');
    await expect(time).toBeVisible();
    await pill.evaluate((element) =>
      Promise.all(
        element.getAnimations().map((animation) => animation.finished)
      )
    );
    const grid = (await page.locator('.fc-timegrid-body').boundingBox())!;
    const shown = (await pill.boundingBox())!;
    expect(shown.width).toBeGreaterThanOrEqual(
      (await time.boundingBox())!.width
    );
    expect(shown.x).toBeGreaterThanOrEqual(grid.x);
  });
});

test.describe('task due flags on the calendar grid', () => {
  const hiddenDue = { name: 'Includes tasks due' };
  const hiddenOverdue = { name: 'Includes overdue tasks' };

  // Class web-cal-grid-rendering: when this fails, a day whose due flags all
  // fold into "+N more" behind its events shows no sign that a task is due
  // that day, or a day that folds away only events claims one is.
  test('"+N more" carries the due flag only while it hides a due task', async ({
    page,
  }) => {
    await openGrid(page, 'week', {
      surface: 'page',
      tasks: true,
      events: [offsite(), standup(), trip('A'), trip('B'), trip('C')],
    });

    const friday = allDayCell(page, '2030-01-04');
    await expect(friday.locator('.calendar-more-text')).toHaveText('+2 more');
    await expect(friday.getByRole('img', hiddenDue)).toBeVisible();

    const tuesday = allDayCell(page, '2030-01-01');
    await expect(tuesday.locator('.calendar-more-text')).toHaveText('+2 more');
    await expect(tuesday.getByRole('img', hiddenDue)).toBeHidden();
    await expect(tuesday.getByRole('img', hiddenOverdue)).toBeHidden();

    // The all-day row is shared by the week, so a flag that made its link
    // taller would push the hour grid down as tasks load.
    const flagged = await friday.locator('.fc-daygrid-more-link').boundingBox();
    const plain = await tuesday.locator('.fc-daygrid-more-link').boundingBox();
    expect(flagged!.height).toBeCloseTo(plain!.height, 1);
  });

  // Class web-cal-grid-rendering: when this fails, a week too narrow for
  // "+N more" and the flag side by side (a phone's) cuts the flag off, so the
  // day again shows no sign that a task is due.
  test('a day too narrow for "+N more" and the flag keeps the flag', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await openGrid(page, 'week', {
      surface: 'page',
      tasks: true,
      events: [offsite(), standup(), trip('A'), trip('B'), trip('C')],
    });

    const friday = allDayCell(page, '2030-01-04');
    const flag = friday.getByRole('img', hiddenDue);
    await expect(flag).toBeVisible();
    const link = await edges(friday.locator('.fc-daygrid-more-link'));
    const shown = await edges(flag);
    expect(shown.left).toBeGreaterThanOrEqual(link.left);
    expect(shown.right).toBeLessThanOrEqual(link.right);
    await expect(friday.locator('.calendar-more-short-text')).toHaveText('+2');
    await expect(friday.locator('.calendar-more-short-text')).toBeVisible();

    const tuesday = allDayCell(page, '2030-01-01');
    await expect(tuesday.locator('.calendar-more-text')).toBeVisible();
    await expect(tuesday.locator('.calendar-more-short-text')).toBeHidden();
  });

  // Class web-cal-grid-rendering: when this fails, a narrow month's "+N
  // more", whose text is larger than the week's, runs into the next day with
  // its flag.
  test('a narrow month keeps "+N more" and its flag inside the day', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 575, height: 420 });
    await openGrid(page, 'month', {
      surface: 'page',
      tasks: true,
      events: meetings(),
    });

    const friday = page.locator('.fc-daygrid-day[data-date="2030-01-04"]');
    await expect(friday.locator('.calendar-more-text')).toHaveText(
      /^\+\d\d more$/
    );
    const flag = friday.getByRole('img', hiddenDue);
    await expect(flag).toBeVisible();
    const day = await edges(friday);
    const link = await edges(friday.locator('.fc-daygrid-more-link'));
    const shown = await edges(flag);
    expect(link.right).toBeLessThanOrEqual(day.right);
    expect(shown.right).toBeLessThanOrEqual(link.right);
  });

  // Class web-cal-grid-rendering: when this fails, "+N more" hides an
  // overdue task behind a flag that does not look or read as overdue, or
  // calls tasks that are only due overdue.
  test('the flag on "+N more" is red and says overdue while it hides an overdue task', async ({
    page,
  }) => {
    await openGrid(page, 'week', { surface: 'page', tasks: true });

    const friday = allDayCell(page, '2030-01-04');
    const saturday = allDayCell(page, '2030-01-05');
    const due = friday.getByRole('img', hiddenDue);
    const overdue = saturday.getByRole('img', hiddenOverdue);
    await expect(due).toBeVisible();
    await expect(overdue).toBeVisible();
    await expect(friday.getByRole('img', hiddenOverdue)).toBeHidden();
    await expect(saturday.getByRole('img', hiddenDue)).toBeHidden();
    const failure = await page.evaluate(() => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--color-failure)';
      document.body.append(probe);
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    });
    await expect(overdue).toHaveCSS('color', failure);
    await expect(due).not.toHaveCSS('color', failure);
  });
});

for (const { locale, messages } of LANGUAGES) {
  const { calendar } = wordsIn(messages);

  test.describe(`task due flags on the calendar grid in ${locale}`, () => {
    test.use({ locale });

    // Class web-cal-interface-language: when this fails, the flag on a day's
    // "+N more" names the due or overdue tasks it hides in English.
    test('the flags on "+N more" name what they hide in the interface language', async ({
      page,
    }) => {
      for (const key of ['moreIncludesTasksDue', 'moreIncludesOverdueTasks'])
        expect(messages.calendar, key).toHaveProperty(key);
      await openGrid(page, 'week', { surface: 'page', tasks: true });

      await expect(
        allDayCell(page, '2030-01-04').getByRole('img', {
          name: calendar.moreIncludesTasksDue,
          exact: true,
        })
      ).toBeVisible();
      await expect(
        allDayCell(page, '2030-01-05').getByRole('img', {
          name: calendar.moreIncludesOverdueTasks,
          exact: true,
        })
      ).toBeVisible();
      for (const name of [
        en.calendar.moreIncludesTasksDue,
        en.calendar.moreIncludesOverdueTasks,
      ])
        await expect(page.getByRole('img', { name, exact: true })).toHaveCount(
          0
        );
    });
  });
}
