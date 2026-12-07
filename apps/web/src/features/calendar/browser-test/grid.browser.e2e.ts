import {
  type CDPSession,
  expect,
  type Locator,
  type Page,
  test,
} from '@playwright/test';
import en from '../../../lib/i18n/locales/en';
import {
  answerCalendar,
  organizedEvent,
  type WireItem,
  weeklyReview,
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
    drag?: boolean;
    events?: WireItem[];
  } = {}
) {
  // The calendar only reads ranges near today.
  await page.clock.setFixedTime(
    new Date(options.now ?? '2030-01-02T15:00:00Z')
  );
  const server = await answerCalendar(page, {
    events: options.events ?? [offsite(), standup()],
  });
  const search = new URLSearchParams({ view });
  if (options.surface) search.set('surface', options.surface);
  if (options.tasks) search.set('tasks', '1');
  if (options.drag) search.set('drag', '1');
  await openFixture(page, `/grid.html?${search}`);
  return server;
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

// Tuesday 10:00 to 11:00, New York time, on a calendar the viewer only reads.
const readOnlySync = () => {
  const item = organizedEvent({
    id: 'event-read-only',
    title: 'Vendor sync',
    startsAt: '2030-01-01T15:00:00Z',
    endsAt: '2030-01-01T16:00:00Z',
  });
  item.event.isReadOnly = true;
  return item;
};

// Thursday 10:00 to 11:00, New York time: the viewer is a guest the organizer
// doesn't let change it.
const guestMeeting = () => {
  const item = organizedEvent({
    id: 'event-guest',
    title: 'Board prep',
    startsAt: '2030-01-03T15:00:00Z',
    endsAt: '2030-01-03T16:00:00Z',
  });
  item.event.organizerEmail = 'alex@example.com';
  item.event.viewerCan = {
    editDetails: false,
    inviteGuests: false,
    removeGuests: false,
    setGuestPolicy: false,
    rsvp: true,
    organize: false,
  };
  return item;
};

// Monday 10:00 to 11:00, New York time, cancelled.
const cancelledLunch = () => {
  const item = organizedEvent({
    id: 'event-cancelled',
    title: 'Team lunch',
    startsAt: '2029-12-31T15:00:00Z',
    endsAt: '2029-12-31T16:00:00Z',
  });
  item.occurrence.isCancelled = true;
  return item;
};

// Monday 13:00 to 14:00, New York time: a weekly event on a calendar the
// viewer only reads.
const readOnlyWeekly = () => {
  const item = organizedEvent({
    id: 'event-read-only-weekly',
    title: 'Payroll check',
    startsAt: '2029-12-31T18:00:00Z',
    endsAt: '2029-12-31T19:00:00Z',
    recurrenceLines: ['RRULE:FREQ=WEEKLY'],
  });
  item.event.isReadOnly = true;
  return item;
};

// Tuesday 13:00 to 14:00, New York time: someone else's weekly meeting that
// reached the calendar's inbox through a group address, so it lists no row of
// the inbox's and the viewer may do nothing with it.
const groupWeekly = () => {
  const item = organizedEvent({
    id: 'event-group-weekly',
    title: 'All hands',
    startsAt: '2030-01-01T18:00:00Z',
    endsAt: '2030-01-01T19:00:00Z',
    recurrenceLines: ['RRULE:FREQ=WEEKLY'],
  });
  item.event.organizerEmail = 'alex@example.com';
  item.event.attendees = ['alex@example.com', 'team@example.com'].map(
    (email, index) => ({
      email,
      isOrganizer: index === 0,
      isOptional: false,
      isSelf: false,
      responseStatus: 'accepted',
    })
  );
  item.event.viewerCan = {
    editDetails: false,
    inviteGuests: false,
    removeGuests: false,
    setGuestPolicy: false,
    rsvp: false,
    organize: false,
  };
  return item;
};

// Thursday 13:00 to 14:00, New York time: someone else's weekly meeting the
// viewer is invited to on their own calendar, whose organizer doesn't let
// guests modify it, with no capability from the server (an inbox it can't tie
// to the viewer), not even the answer.
const guestWeekly = () => {
  const item = organizedEvent({
    id: 'event-guest-weekly',
    title: 'Design sync',
    startsAt: '2030-01-03T18:00:00Z',
    endsAt: '2030-01-03T19:00:00Z',
    recurrenceLines: ['RRULE:FREQ=WEEKLY'],
  });
  item.event.organizerEmail = 'alex@example.com';
  item.event.attendees = ['alex@example.com', 'viewer@example.com'].map(
    (email, index) => ({
      email,
      isOrganizer: index === 0,
      isOptional: false,
      isSelf: false,
      responseStatus: 'accepted',
    })
  );
  item.event.viewerCan = {
    editDetails: false,
    inviteGuests: false,
    removeGuests: false,
    setGuestPolicy: false,
    rsvp: false,
    organize: false,
  };
  return item;
};

// A missing permission is the reason even on a repeating event.
const LOCKED = {
  'Team lunch': en.calendar.timeLockCancelled,
  'Vendor sync': en.calendar.timeLockReadOnly,
  'Payroll check': en.calendar.timeLockReadOnly,
  'Board prep': en.calendar.timeLockOrganizerOnly,
  'All hands': en.calendar.timeLockOrganizerOnly,
  'Design sync': en.calendar.timeLockOrganizerOnly,
  'Weekly review': en.calendar.timeLockRepeating,
  Offsite: en.calendar.timeLockOpenEvent,
};

async function openLockedGrid(page: Page) {
  const server = await openGrid(page, 'week', {
    drag: true,
    events: [
      readOnlySync(),
      readOnlyWeekly(),
      guestMeeting(),
      groupWeekly(),
      guestWeekly(),
      weeklyReview(),
      offsite(),
      cancelledLunch(),
    ],
  });
  await expect(chip(page, 'Vendor sync')).toBeVisible();
  return server;
}

const chip = (page: Page, title: string) =>
  page.locator('.fc-event', { hasText: title });

/** The reason drawn beside the event; a status line reads it out. */
const reasonBeside = (page: Page, reason: string) =>
  page.locator('.menu-surface', { hasText: reason });

async function box(locator: Locator) {
  const found = await locator.boundingBox();
  if (!found) throw new Error('not on screen');
  return found;
}

/** Nothing was opened, moved or sent for the attempt. */
async function expectNothingSaved(
  page: Page,
  server: Awaited<ReturnType<typeof openGrid>>
) {
  await expect(
    page.getByRole('list', { name: 'Moved events' }).getByRole('listitem')
  ).toHaveCount(0);
  expect(server.patches).toEqual([]);
}

test.describe('an event whose time can’t change', () => {
  // Class web-cal-locked-drag: when this fails, an event the calendar keeps
  // in place either stops opening on a click, or a drag of it does nothing
  // visible (or saves), instead of pulling a few pixels, saying why beside
  // the event and springing back.
  test('a click still opens it, with no reason shown', async ({ page }) => {
    const server = await openLockedGrid(page);
    await chip(page, 'Vendor sync').click();

    await expect(
      page.getByRole('list', { name: 'Opened events' }).getByRole('listitem')
    ).toHaveText(['Vendor sync']);
    await expect(reasonBeside(page, en.calendar.timeLockReadOnly)).toBeHidden();
    await expectNothingSaved(page, server);
  });

  for (const [title, reason] of Object.entries(LOCKED)) {
    test(`a drag of “${title}” says why beside it and springs back`, async ({
      page,
    }) => {
      const server = await openLockedGrid(page);
      const event = chip(page, title);
      const start = await box(event);
      const x = start.x + start.width / 2;
      const y = start.y + start.height / 2;

      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + 60, y + 80, { steps: 10 });

      const hint = reasonBeside(page, reason);
      await expect(hint).toBeVisible();
      await expect(
        page.getByRole('status').filter({ hasText: reason })
      ).toHaveCount(1);
      await expect(event).toHaveCSS('opacity', '0.5');
      const pulled = await box(event);
      const shift = Math.hypot(pulled.x - start.x, pulled.y - start.y);
      expect(shift).toBeGreaterThan(3);
      expect(shift).toBeLessThanOrEqual(8.5);
      const beside = await box(hint);
      expect(
        beside.x >= pulled.x + pulled.width ||
          beside.x + beside.width <= pulled.x
      ).toBe(true);

      // Released back over the event, where its click would open it.
      await page.mouse.move(x + 4, y + 4, { steps: 4 });
      await page.mouse.up();
      await expect.poll(() => box(event)).toEqual(start);
      await expect(event).toHaveCSS('opacity', '1');
      await expect(hint).toBeHidden({ timeout: 3_000 });
      await expect(
        page.getByRole('list', { name: 'Opened events' }).getByRole('listitem')
      ).toHaveCount(0);
      await expectNothingSaved(page, server);
    });
  }

  test('a pull on its bottom edge is a drag, not a resize', async ({
    page,
  }) => {
    const server = await openLockedGrid(page);
    const event = chip(page, 'Vendor sync');
    await expect(event.locator('.fc-event-resizer')).toHaveCount(0);
    const start = await box(event);
    const x = start.x + start.width / 2;
    const y = start.y + start.height - 2;

    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + 90, { steps: 10 });
    await expect(
      reasonBeside(page, en.calendar.timeLockReadOnly)
    ).toBeVisible();
    expect((await box(event)).height).toBeCloseTo(start.height, 0);

    await page.mouse.up();
    await expect.poll(() => box(event)).toEqual(start);
    await expectNothingSaved(page, server);

    // The next click, right after, opens it.
    await event.click();
    await expect(
      page.getByRole('list', { name: 'Opened events' }).getByRole('listitem')
    ).toHaveText(['Vendor sync']);
  });
});

const touch = (
  cdp: CDPSession,
  type: 'touchStart' | 'touchMove' | 'touchEnd',
  point?: { x: number; y: number }
) =>
  cdp.send('Input.dispatchTouchEvent', {
    type,
    touchPoints: point ? [point] : [],
  });

test.describe('an event whose time can’t change on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('a long press lifts it, says why in a toast, and lets it go back', async ({
    page,
  }) => {
    const server = await openGrid(page, 'week', {
      drag: true,
      events: [readOnlySync()],
    });
    const event = chip(page, 'Vendor sync');
    await expect(event).toBeVisible();
    const start = await box(event);
    const point = {
      x: start.x + start.width / 2,
      y: start.y + start.height / 2,
    };
    const cdp = await page.context().newCDPSession(page);

    await touch(cdp, 'touchStart', point);
    await expect(event).toHaveCSS('opacity', '0.5', { timeout: 3_000 });
    await expect(
      page.getByText(en.calendar.timeLockReadOnly, { exact: true })
    ).toHaveCount(1);
    for (const step of [10, 20, 40])
      await touch(cdp, 'touchMove', { x: point.x, y: point.y + step });
    const pulled = await box(event);
    expect(pulled.y - start.y).toBeGreaterThan(3);
    expect(pulled.y - start.y).toBeLessThanOrEqual(8.5);
    await touch(cdp, 'touchEnd');
    // A long press makes no click to swallow: a tap right after still opens
    // the event, once, and the release itself opened nothing.
    await page.touchscreen.tap(point.x, point.y);
    await expect(
      page.getByRole('list', { name: 'Opened events' }).getByRole('listitem')
    ).toHaveText(['Vendor sync']);

    await expect.poll(() => box(event)).toEqual(start);
    await expect(event).toHaveCSS('opacity', '1');
    // One toast for the attempt.
    await expect(
      page.getByText(en.calendar.timeLockReadOnly, { exact: true })
    ).toHaveCount(1);
    await expectNothingSaved(page, server);
  });

  test('a finger that moves before the long press scrolls instead', async ({
    page,
  }) => {
    await openGrid(page, 'week', { drag: true, events: [readOnlySync()] });
    const event = chip(page, 'Vendor sync');
    await expect(event).toBeVisible();
    const start = await box(event);
    const point = {
      x: start.x + start.width / 2,
      y: start.y + start.height / 2,
    };
    const cdp = await page.context().newCDPSession(page);

    const scrollTop = () =>
      event.evaluate((chip) => chip.closest('.fc-scroller')?.scrollTop ?? 0);
    const before = await scrollTop();

    await touch(cdp, 'touchStart', point);
    for (const step of [12, 30, 60, 90])
      await touch(cdp, 'touchMove', { x: point.x, y: point.y - step });
    await page.waitForTimeout(1_300);
    await expect(event).toHaveCSS('opacity', '1');
    await touch(cdp, 'touchEnd');
    expect(await scrollTop()).toBeGreaterThan(before);
    await expect(
      page.getByText(en.calendar.timeLockReadOnly, { exact: true })
    ).toHaveCount(0);
  });
});

test.describe('an event whose time can’t change on a tablet', () => {
  test.use({
    viewport: { width: 1024, height: 768 },
    hasTouch: true,
    isMobile: true,
  });

  test('a long press says why beside the event, not in a toast', async ({
    page,
  }) => {
    await openGrid(page, 'week', { drag: true, events: [readOnlySync()] });
    const event = chip(page, 'Vendor sync');
    await expect(event).toBeVisible();
    const start = await box(event);
    const point = {
      x: start.x + start.width / 2,
      y: start.y + start.height / 2,
    };
    const cdp = await page.context().newCDPSession(page);

    await touch(cdp, 'touchStart', point);
    await expect(event).toHaveCSS('opacity', '0.5', { timeout: 3_000 });
    await expect(
      reasonBeside(page, en.calendar.timeLockReadOnly)
    ).toBeVisible();
    await touch(cdp, 'touchEnd');
    await expect.poll(() => box(event)).toEqual(start);
    // The reason beside the event and its status line; no toast.
    await expect(
      page.getByText(en.calendar.timeLockReadOnly, { exact: true })
    ).toHaveCount(2);
  });
});
