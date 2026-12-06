import { expect, type Page, type Route, test } from '@playwright/test';
import de from '../../../lib/i18n/locales/de';
import en from '../../../lib/i18n/locales/en';
import ja from '../../../lib/i18n/locales/ja';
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
    await expect(
      page.getByRole('button').filter({ hasNotText: 'My meeting' })
    ).toHaveCount(2);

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
    await expect(tripRow).toContainText('Jan 7 – 9');
    await expect(tripRow).toContainText('Hiking trip');
    await expect(tripRow).not.toContainText('Weekly');
    await expect(
      page.getByRole('button').filter({ hasNotText: 'My meeting' })
    ).toHaveCount(2);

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
    await expect(
      page.getByRole('button').filter({ hasNotText: 'My meeting' })
    ).toHaveCount(1);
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
    weekly: 'Weekly on Wednesday',
    monthly: 'Monthly on the first Thursday (Japan Standard Time)',
  },
  {
    locale: 'de-DE',
    more: '+2 weitere',
    less: 'Weniger anzeigen',
    oneDay: 'Fr., 4. Jan.',
    twoDays: '7.–8. Jan.',
    empty: 'Keine geteilten Abwesenheiten in den nächsten 90 Tagen',
    failed: 'Abwesenheiten konnten nicht geladen werden',
    weekly: 'Wöchentlich am Mittwoch',
    monthly: 'Monatlich am ersten Donnerstag (Japanische Normalzeit)',
  },
  {
    locale: 'ja-JP',
    more: '他2件',
    less: '表示を減らす',
    oneDay: '1月4日(金)',
    twoDays: '01/07～01/08',
    empty: '今後90日間に共有された不在はありません',
    failed: '不在情報を読み込めませんでした',
    weekly: '毎週 水曜日',
    monthly: '毎月 第1木曜日（日本標準時）',
  },
];

/**
 * A teammate's series in Tokyo, from 08:00 to 17:00 there on the given
 * Thursdays: Wednesday evening in the suite's New York.
 */
const tokyoSeries = (
  eventId: string,
  ownerId: string,
  rule: string,
  thursdays: string[]
) =>
  thursdays.map((thursday) => {
    const startsAt = new Date(`${thursday}T08:00:00+09:00`).toISOString();
    return {
      eventId,
      occurrenceKey: startsAt,
      ownerId,
      time: {
        kind: 'timed',
        startsAt,
        endsAt: new Date(`${thursday}T17:00:00+09:00`).toISOString(),
        timeZone: 'Asia/Tokyo',
      },
      recurrenceLines: [`RRULE:${rule}`],
    };
  });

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

    // Class web-cal-interface-language: when this fails, a series row says
    // how it repeats in English whatever the interface language, or names
    // the day it repeats on in the teammate's time zone beside a date in the
    // reader's ("Wed, Jan 2 · Weekly on Thursday").
    test('says how a series repeats in the interface language, on the reader’s days', async ({
      page,
    }) => {
      await routeTeam(page);
      const items = [
        ...tokyoSeries('event-weekly', BUSY_ONLY, 'FREQ=WEEKLY;BYDAY=TH', [
          '2030-01-03',
          '2030-01-10',
        ]),
        // A first Thursday in Tokyo is not always a first Wednesday in New
        // York, so this one keeps Tokyo's days and says so.
        ...tokyoSeries(
          'event-monthly',
          SHARES_DETAILS,
          'FREQ=MONTHLY;BYDAY=1TH',
          ['2030-01-03', '2030-02-07']
        ),
      ].sort((a, b) => a.time.startsAt.localeCompare(b.time.startsAt));
      await page.route(OOO_ROUTE, (route) =>
        route.fulfill({ json: { hasMore: false, items } })
      );
      await openFixture(page, '/team-ooo.html');

      await expect(
        page.getByRole('button', { name: /Blake Busy/ })
      ).toContainText(wording.weekly);
      await expect(
        page.getByRole('button', { name: /Olive Open/ })
      ).toContainText(wording.monthly);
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

/** How long team calendar data may stand without a refresh renewing it. */
const LEASE_MS = 60_000;
/** How often the team's absences refresh while the page is visible. */
const POLL_MS = 30_000;

const setPageVisible = (page: Page, visible: boolean) =>
  page.evaluate((shown) => window.pageFixture.setVisible(shown), visible);

const openDetails = (page: Page) =>
  page.getByRole('status', { name: 'Open details' });

/**
 * Opens a teammate's card, hides the page until the data lease runs out and
 * closes it, and returns the card's row.
 */
async function closeCardWhileHidden(page: Page) {
  await openFixture(page, '/team-ooo.html');
  const detailsRow = page.getByRole('button', { name: /Olive Open/ });
  await detailsRow.click();
  await expect(detailsRow).toHaveAttribute('aria-current', 'true');
  await expect(openDetails(page)).toHaveText('Olive Open: Hiking trip');
  await setPageVisible(page, false);
  await page.clock.fastForward(LEASE_MS + 1_000);
  await expect(detailsRow).toBeHidden();
  await expect(openDetails(page)).toBeEmpty();
  return detailsRow;
}

for (const { locale, messages } of [
  { locale: 'de-DE', messages: de },
  { locale: 'ja-JP', messages: ja },
]) {
  const words = { ...en.calendar, ...messages.calendar };
  test.describe(`a teammate's card in ${locale}`, () => {
    test.use({ locale });

    test.beforeEach(async ({ page }) => {
      await page.clock.setFixedTime(NOW);
    });

    // Class web-cal-interface-language: when this fails, a teammate's card
    // opened from a time-off row says "Shared in Macro · Read only" and
    // "All day" in English beside its dates in the interface language.
    test('speaks the interface language', async ({ page }) => {
      await routeTeam(page);
      await page.route(OOO_ROUTE, (route) =>
        route.fulfill(absences(TEAM_ABSENCES))
      );
      await openFixture(page, '/team-ooo.html');
      await page.getByRole('button', { name: /Olive Open/ }).click();
      const card = page.getByRole('region', {
        name: words.sharedEventDetails,
      });
      await expect(card).toBeVisible();
      await expect(
        card.getByText(words.sharedReadOnly, { exact: true })
      ).toBeVisible();
      const allDay = words.teamAllDayRange.split('{{end}}')[1] ?? '';
      await expect(card).toContainText(allDay);
      for (const english of [
        en.calendar.sharedReadOnly,
        en.calendar.teamBusy,
        en.calendar.teamNotBusy,
      ]) {
        await expect(card.getByText(english, { exact: true })).toHaveCount(0);
      }
    });

    // Class web-cal-interface-language: when this fails, a teammate's time
    // off with no title of its own is called "Out of office" in English on
    // its card and in its open details, whatever the interface language.
    test('calls untitled time off by the interface language’s name', async ({
      page,
    }) => {
      await routeTeam(page);
      await page.route(OOO_ROUTE, (route) =>
        route.fulfill(absences(TEAM_ABSENCES))
      );
      await openFixture(page, '/team-ooo.html');
      await page.getByRole('button', { name: /Blake Busy/ }).click();
      const card = page.getByRole('region', {
        name: words.sharedEventDetails,
      });
      const title = `Blake Busy: ${words.teamOutOfOfficeUntitled}`;
      await expect(card.getByRole('heading', { level: 2 })).toHaveText(title);
      await expect(openDetails(page)).toHaveText(title);
      await expect(card).not.toContainText(en.calendar.teamOutOfOfficeUntitled);
    });
  });
}

test.describe('a teammate card the data lease closed while the page was hidden', () => {
  test.beforeEach(async ({ page }) => {
    await page.clock.install({ time: NOW });
  });

  // Class cal-team-ooo-overlay: when this fails, a teammate's open card is
  // gone for good after the tab sat in the background for a minute.
  test('reopens once the page is visible and the refreshed list shows it', async ({
    page,
  }) => {
    await routeTeam(page);
    await page.route(OOO_ROUTE, (route) =>
      route.fulfill(absences(TEAM_ABSENCES))
    );
    const detailsRow = await closeCardWhileHidden(page);

    await setPageVisible(page, true);
    await expect(detailsRow).toHaveAttribute('aria-current', 'true');
    await expect(openDetails(page)).toHaveText('Olive Open: Hiking trip');
  });

  // Class cal-team-ooo-overlay: when this fails, a card opened from a
  // repeating absence's row is gone for good after the tab sat in the
  // background, because the row stands for the series, not the occurrence.
  test('reopens on its row a weekly absence the series row opened', async ({
    page,
  }) => {
    await routeTeam(page);
    const weekly = Array.from({ length: 13 }, (_, week) => ({
      eventId: 'event-weekly',
      ownerId: SHARES_DETAILS,
      title: 'Day off',
      inDays: week * 7,
      days: 1,
      series: true as const,
      recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=WE'],
    }));
    await page.route(OOO_ROUTE, (route) => route.fulfill(absences(weekly)));
    await openFixture(page, '/team-ooo.html');
    const series = page.getByRole('button', { name: /Olive Open/ });
    await expect(series).toHaveCount(1);
    await series.click();
    await expect(openDetails(page)).toHaveText('Olive Open: Day off');

    await setPageVisible(page, false);
    await page.clock.fastForward(LEASE_MS + 1_000);
    await expect(series).toBeHidden();
    await expect(openDetails(page)).toBeEmpty();

    await setPageVisible(page, true);
    await expect(series).toHaveAttribute('aria-current', 'true');
    await expect(openDetails(page)).toHaveText('Olive Open: Day off');
  });

  // Class cal-team-ooo-overlay: when this fails, a sync in a background tab
  // spends the reopen before the person comes back, and the card stays shut.
  test('waits through a sync while the page is hidden, then reopens once it is visible', async ({
    page,
  }) => {
    await routeTeam(page);
    let answered = 0;
    await page.route(OOO_ROUTE, (route) => {
      answered += 1;
      return route.fulfill(absences(TEAM_ABSENCES));
    });
    const detailsRow = await closeCardWhileHidden(page);

    const before = answered;
    await page.evaluate(() =>
      window.calendarFixture.refreshCalendar({
        event: 'synced',
        link_id: 'link-unrelated',
        team_ooo_changed: false,
      })
    );
    await expect.poll(() => answered).toBeGreaterThan(before);
    await page.waitForLoadState('networkidle');
    await expect(openDetails(page)).toBeEmpty();

    await setPageVisible(page, true);
    await expect(detailsRow).toHaveAttribute('aria-current', 'true');
    await expect(openDetails(page)).toHaveText('Olive Open: Hiking trip');
  });

  // Class cal-team-ooo-overlay: when this fails, a card reopens for a
  // teammate who stopped sharing, or pops open later when they share again.
  test('stays closed when the refreshed list no longer has it, even once it is back', async ({
    page,
  }) => {
    await routeTeam(page);
    let current = TEAM_ABSENCES;
    await page.route(OOO_ROUTE, (route) => route.fulfill(absences(current)));
    const detailsRow = await closeCardWhileHidden(page);

    current = TEAM_ABSENCES.filter(
      (absence) => absence.ownerId !== SHARES_DETAILS
    );
    await setPageVisible(page, true);
    await expect(
      page.getByRole('button', { name: /Blake Busy/ })
    ).toBeVisible();
    await expect(detailsRow).toBeHidden();

    current = TEAM_ABSENCES;
    await page.clock.fastForward(POLL_MS);
    await expect(detailsRow).toBeVisible();
    await expect(detailsRow).not.toHaveAttribute('aria-current', 'true');
    await expect(openDetails(page)).toBeEmpty();
  });

  // Class cal-team-ooo-overlay: when this fails, a teammate's card the lease
  // closed takes over from what the person opened after coming back.
  test('stays closed when the person opens something else before the list is back', async ({
    page,
  }) => {
    await routeTeam(page);
    let holding = false;
    const held: Route[] = [];
    let firstHeld: (() => void) | undefined;
    const refreshHeld = new Promise<void>((resolve) => {
      firstHeld = resolve;
    });
    await page.route(OOO_ROUTE, async (route) => {
      if (!holding) return route.fulfill(absences(TEAM_ABSENCES));
      held.push(route);
      firstHeld?.();
    });
    const detailsRow = await closeCardWhileHidden(page);

    holding = true;
    await setPageVisible(page, true);
    await refreshHeld;
    const myMeeting = page.getByRole('button', { name: 'My meeting' });
    await myMeeting.click();
    holding = false;
    for (const route of held) await route.fulfill(absences(TEAM_ABSENCES));

    await expect(detailsRow).toBeVisible();
    await expect(detailsRow).not.toHaveAttribute('aria-current', 'true');
    await expect(myMeeting).toHaveAttribute('aria-current', 'true');
  });
});
