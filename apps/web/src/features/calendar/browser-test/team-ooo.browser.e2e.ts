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
  /** How many days it lasts; two by default. */
  days?: number;
}

// The page's clock is held at this instant, the same calendar day in UTC and
// in the suite's time zone, so the dates below do not depend on when the
// test runs.
const NOW = new Date('2030-01-02T17:00:00Z');

const day = (inDays: number) =>
  new Date(NOW.getTime() + inDays * 86_400_000).toISOString().slice(0, 10);

const item = (absence: Absence) => ({
  eventId: absence.eventId,
  occurrenceKey: 'single',
  ownerId: absence.ownerId,
  time: {
    kind: 'allDay',
    startDate: day(absence.inDays),
    endDate: day(absence.inDays + (absence.days ?? 2)),
  },
  ...(absence.title === undefined ? {} : { title: absence.title }),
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

// Twelve trips, two more than the list shows before it is opened: the first
// on Friday 4 January 2030 alone, the second on 7 and 8 January.
const TRIPS: Absence[] = Array.from({ length: 12 }, (_, index) => ({
  eventId: `event-trip-${index}`,
  ownerId: SHARES_DETAILS,
  title: `Trip ${index + 1}`,
  inDays: 2 + index * 3,
  days: index === 0 ? 1 : 2,
}));

const TOGGLE_WORDINGS = [
  {
    locale: 'en-US',
    more: '+2 more',
    less: 'Show less',
    oneDay: 'Fri, Jan 4',
    twoDays: 'Jan 7 – 8',
    empty: 'No shared time off in the next 90 days',
    failed: "Couldn't load time off",
  },
  {
    locale: 'de-DE',
    more: '+2 weitere',
    less: 'Weniger anzeigen',
    oneDay: 'Fr., 4. Jan.',
    twoDays: '7.–8. Jan.',
    empty: 'Keine geteilten Abwesenheiten in den nächsten 90 Tagen',
    failed: 'Abwesenheiten konnten nicht geladen werden',
  },
  {
    locale: 'ja-JP',
    more: '他2件',
    less: '表示を減らす',
    oneDay: '1月4日(金)',
    twoDays: '01/07～01/08',
    empty: '今後90日間に共有された不在はありません',
    failed: '不在情報を読み込めませんでした',
  },
];

/** The date a time-off row shows, its spaces made plain. */
async function rowDate(page: Page, title: string) {
  const text = await page
    .getByRole('button', { name: new RegExp(`${title}$`) })
    .locator('span.shrink-0.text-ink-muted')
    .textContent();
  return text?.replace(/\s+/g, ' ');
}

for (const wording of TOGGLE_WORDINGS) {
  test.describe(`a long list of time off in ${wording.locale}`, () => {
    test.use({ locale: wording.locale });

    test.beforeEach(async ({ page }) => {
      await page.clock.setFixedTime(NOW);
    });

    // Class web-cal-interface-language: when this fails, the control that
    // shows the rest of a long time-off list, and the one that hides it
    // again, read in English whatever the interface language.
    test('shows the rest, and less again, in the interface language', async ({
      page,
    }) => {
      await routeTeam(page);
      await page.route(OOO_ROUTE, (route) => route.fulfill(absences(TRIPS)));
      await openFixture(page, '/team-ooo.html');
      const trips = page.getByRole('button', { name: /Trip \d+/ });
      const more = page.getByRole('button', {
        name: wording.more,
        exact: true,
      });
      const less = page.getByRole('button', {
        name: wording.less,
        exact: true,
      });

      await expect(trips).toHaveCount(10);
      await expect.poll(() => rowDate(page, 'Trip 1')).toBe(wording.oneDay);
      await expect.poll(() => rowDate(page, 'Trip 2')).toBe(wording.twoDays);
      await expect(more).toHaveAttribute('aria-expanded', 'false');
      await more.click();
      await expect(trips).toHaveCount(12);
      await expect(less).toHaveAttribute('aria-expanded', 'true');

      await page.keyboard.press('Enter');
      await expect(trips).toHaveCount(10);
      await expect(more).toBeFocused();
    });

    // Class web-cal-interface-language: when this fails, a teammate list
    // with no time off says so in English whatever the interface language.
    test('says there is no time off in the interface language', async ({
      page,
    }) => {
      await routeTeam(page);
      await page.route(OOO_ROUTE, (route) => route.fulfill(absences([])));
      await openFixture(page, '/team-ooo.html');
      await expect(
        page.getByText(wording.empty, { exact: true })
      ).toBeVisible();
    });

    // Class web-cal-interface-language: when this fails, a time-off list
    // that failed to load says so in English whatever the interface
    // language.
    test('says the list failed to load in the interface language', async ({
      page,
    }) => {
      await routeTeam(page);
      await page.route(OOO_ROUTE, (route) =>
        route.fulfill({ status: 500, json: { message: 'unavailable' } })
      );
      await openFixture(page, '/team-ooo.html');
      await expect(page.getByRole('alert')).toHaveText(wording.failed);
    });
  });
}
