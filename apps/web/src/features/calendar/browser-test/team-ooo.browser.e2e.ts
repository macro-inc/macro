import { expect, type Page, type Route, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

const VIEWER = 'macro|viewer@example.com';
const BUSY_ONLY = 'macro|busy@example.com';
const SHARES_DETAILS = 'macro|open@example.com';

interface Absence {
  eventId: string;
  ownerId: string;
  title?: string;
  /** Days from today the all-day absence starts. */
  inDays: number;
  /** How many days it lasts; two when unset. */
  days?: number;
  /** Set for an occurrence of a series. */
  series?: true;
  /** Left out, as a server older than the field leaves it out. */
  recurrenceLines?: string[];
}

// The page's clock is held at this instant, the same calendar day in UTC and
// in the suite's time zone, so the dates below do not depend on when the
// test runs.
const NOW = new Date('2030-01-02T17:00:00Z');

const day = (inDays: number) =>
  new Date(NOW.getTime() + inDays * 86_400_000).toISOString().slice(0, 10);

const item = (absence: Absence) => ({
  eventId: absence.eventId,
  occurrenceKey: absence.series ? day(absence.inDays) : 'single',
  ownerId: absence.ownerId,
  time: {
    kind: 'allDay',
    startDate: day(absence.inDays),
    endDate: day(absence.inDays + (absence.days ?? 2)),
  },
  ...(absence.title === undefined ? {} : { title: absence.title }),
  ...(absence.recurrenceLines
    ? { recurrenceLines: absence.recurrenceLines }
    : {}),
});

const TEAM_ABSENCES: Absence[] = [
  { eventId: 'event-busy', ownerId: BUSY_ONLY, inDays: 3 },
  {
    eventId: 'event-details',
    ownerId: SHARES_DETAILS,
    title: 'Hiking trip',
    inDays: 5,
  },
];

/** Answers the viewer's team: three members, the viewer among them. */
async function routeTeam(page: Page) {
  await serveFromNode(page);
  await page.route('**/auth/team', (route) =>
    route.fulfill({
      json: {
        team: { id: 'team-1', name: 'Example team' },
        members: [VIEWER, BUSY_ONLY, SHARES_DETAILS].map((user_id) => ({
          user_id,
        })),
      },
    })
  );
}

const OOO_ROUTE = '**/dss/calendar-events/team-out-of-office*';

const absences = (list: Absence[]) => ({
  json: { hasMore: false, items: list.map(item) },
});

test.describe('team out of office in the calendar sidebar', () => {
  test.beforeEach(async ({ page }) => {
    await page.clock.setFixedTime(NOW);
  });

  // Class cal-team-ooo-overlay: when this fails, teammates' out-of-office
  // rows are replaced by a loading skeleton each time an unrelated calendar
  // of the viewer syncs, or a busy-only teammate's row shows a title.
  test('rows stay on screen while an unrelated sync reloads them, the busy-only one without a title', async ({
    page,
  }) => {
    await routeTeam(page);
    let reloading = false;
    let current = TEAM_ABSENCES;
    // The sidebar may ask for more than one window of dates: every request
    // of the reload is held, and every one answered.
    const held: Route[] = [];
    let firstHeld: (() => void) | undefined;
    const reloadHeld = new Promise<void>((resolve) => {
      firstHeld = resolve;
    });
    await page.route(OOO_ROUTE, async (route) => {
      if (!reloading) return route.fulfill(absences(current));
      held.push(route);
      firstHeld?.();
    });

    await openFixture(page, '/team-ooo.html');
    const busyRow = page.getByRole('button', { name: /Blake Busy/ });
    const detailsRow = page.getByRole('button', { name: /Olive Open/ });
    await expect(detailsRow).toContainText('Hiking trip');
    await expect(busyRow).toBeVisible();
    await expect(busyRow).not.toContainText('Out of office');
    await expect(page.getByRole('button')).toHaveCount(2);

    reloading = true;
    await page.evaluate(() =>
      window.calendarFixture.refreshCalendar({
        event: 'synced',
        link_id: 'link-unrelated',
        team_ooo_changed: false,
      })
    );
    await reloadHeld;
    // The reload is in flight and unanswered: the rows are still the list.
    await expect(busyRow).toBeVisible();
    await expect(detailsRow).toContainText('Hiking trip');

    current = [
      ...TEAM_ABSENCES,
      {
        eventId: 'event-later',
        ownerId: SHARES_DETAILS,
        title: 'Conference',
        inDays: 20,
      },
    ];
    reloading = false;
    for (const route of held) await route.fulfill(absences(current));
    await expect(
      page.getByRole('button', { name: /Conference/ })
    ).toBeVisible();
    await expect(busyRow).toBeVisible();
    await expect(busyRow).not.toContainText('Out of office');
  });

  // Class cal-team-ooo-overlay: when this fails, a teammate's weekly day off
  // fills the list with one row per week and buries one-off time off.
  test('a weekly absence is one row, at its next day, saying how it repeats', async ({
    page,
  }) => {
    await routeTeam(page);
    // NOW is a Wednesday: the series' next day is today, then every week.
    const weekly = Array.from({ length: 13 }, (_, week) => ({
      eventId: 'event-weekly',
      ownerId: BUSY_ONLY,
      inDays: week * 7,
      days: 1,
      series: true as const,
      recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=WE'],
    }));
    const trip = {
      eventId: 'event-trip',
      ownerId: SHARES_DETAILS,
      title: 'Hiking trip',
      inDays: 5,
      days: 3,
    };
    await page.route(OOO_ROUTE, (route) =>
      route.fulfill(
        absences([...weekly, trip].sort((a, b) => a.inDays - b.inDays))
      )
    );

    await openFixture(page, '/team-ooo.html');

    const series = page.getByRole('button', { name: /Blake Busy/ });
    await expect(series).toHaveCount(1);
    await expect(series).toContainText('Wed, Jan 2');
    await expect(series).toContainText('Weekly on Wednesday');
    const tripRow = page.getByRole('button', { name: /Olive Open/ });
    await expect(tripRow).toContainText('Jan 7 – Jan 9');
    await expect(tripRow).toContainText('Hiking trip');
    await expect(tripRow).not.toContainText('Weekly');
    await expect(page.getByRole('button')).toHaveCount(2);

    await series.click();
    await expect(series).toHaveAttribute('aria-current', 'true');
    await expect(tripRow).not.toHaveAttribute('aria-current', 'true');
  });

  // Class cal-team-ooo-overlay: when this fails, a weekly absence that ends
  // while the sidebar stays open keeps its row at the time gone by.
  test('a weekly absence moves on to its next time once this one ends', async ({
    page,
  }) => {
    await page.clock.install({ time: NOW });
    await routeTeam(page);
    // This week's hour off ends a second after the page's list first asks, so
    // it is still on when the list mounts and over at the list's next check,
    // a minute after it mounted. A reload asks again.
    let endsAt: Promise<number> | undefined;
    page.on('framenavigated', (frame) => {
      if (frame === page.mainFrame()) endsAt = undefined;
    });
    await page.route(OOO_ROUTE, async (route) => {
      endsAt ??= page.evaluate(() => Date.now() + 1_000);
      const thisWeekEnds = await endsAt;
      const items = Array.from({ length: 13 }, (_, week) => {
        const end = thisWeekEnds + week * 7 * 86_400_000;
        return {
          eventId: 'event-weekly',
          occurrenceKey: new Date(end - 3_600_000).toISOString(),
          ownerId: BUSY_ONLY,
          time: {
            kind: 'timed',
            startsAt: new Date(end - 3_600_000).toISOString(),
            endsAt: new Date(end).toISOString(),
          },
          recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=WE'],
        };
      });
      await route.fulfill({ json: { hasMore: false, items } });
    });

    await openFixture(page, '/team-ooo.html');
    const series = page.getByRole('button', { name: /Blake Busy/ });
    await expect(series).toContainText('Jan 2');

    // Steps shorter than the team's 30-second refreshes, each waiting for the
    // refreshes it started to land: no answer is a refresh older when the
    // clock jumps again, so the one-minute lease never clears the list.
    for (let step = 0; step < 4; step += 1) {
      await page.clock.fastForward('00:20');
      await expect
        .poll(() =>
          page.evaluate(() => window.teamCacheFixture.oldestAnswerAge())
        )
        .toBeLessThan(30_000);
    }
    await expect(series).toContainText('Jan 9');
    await expect(series).toContainText('Weekly on Wednesday');
    await expect(page.getByRole('button')).toHaveCount(1);
  });

  // Class cal-team-ooo-overlay: when this fails, a web build that goes live
  // before the server sends repeat rules loses or merges teammates' days off.
  test('without repeat rules from the server, each day off keeps its own row', async ({
    page,
  }) => {
    await routeTeam(page);
    const weeks = [0, 7, 14].map((inDays) => ({
      eventId: 'event-weekly',
      ownerId: BUSY_ONLY,
      inDays,
      days: 1,
      series: true as const,
    }));
    await page.route(OOO_ROUTE, (route) => route.fulfill(absences(weeks)));

    await openFixture(page, '/team-ooo.html');

    const rows = page.getByRole('button', { name: /Blake Busy/ });
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toContainText('Wed, Jan 2');
    await expect(rows.nth(2)).toContainText('Wed, Jan 16');
    await expect(page.getByText(/Weekly|Recurring/)).toHaveCount(0);

    await rows.nth(1).click();
    await expect(rows.nth(1)).toHaveAttribute('aria-current', 'true');
    await expect(rows.nth(0)).not.toHaveAttribute('aria-current', 'true');
  });

  // Class cal-team-ooo-overlay: when this fails, a failed request for the
  // team's absences reads as "nobody is out" instead of as a failure.
  test('a failed load says it could not load, not that nobody is out', async ({
    page,
  }) => {
    await routeTeam(page);
    await page.route(OOO_ROUTE, (route) =>
      route.fulfill({ status: 500, json: { message: 'unavailable' } })
    );

    await openFixture(page, '/team-ooo.html');

    await expect(page.getByText("Couldn't load time off")).toBeVisible();
    await expect(page.getByText(/No shared time off/)).toBeHidden();
  });
});
