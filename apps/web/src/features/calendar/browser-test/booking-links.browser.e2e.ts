import { expect, type Page, type Route, test } from '@playwright/test';
import { answerCalendar, outlookCalendar } from './calendar-routes';
import { openFixture } from './serve-from-node';
import { VIEWER_ID } from './stubs/user-context';

/** The viewer's inbox, with or without access to its calendar. */
const inbox = (calendarAccess: boolean) => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: calendarAccess ? 'OUTLOOK' : 'GMAIL',
  is_primary: true,
  is_sync_active: true,
  needs_reauth: false,
  needs_calendar_permission: !calendarAccess,
  calendar_disabled: false,
  has_calendar_data: calendarAccess,
  sync_status: 'COMPLETE',
  settings: {},
  created_at: '2030-01-01T00:00:00Z',
  updated_at: '2030-01-01T00:00:00Z',
});

const bookingLink = (title: string, slug: string, enabled: boolean) => ({
  id: `event-${slug}`,
  title,
  slug,
  description: '',
  durationMinutes: 30,
  location: '',
  macroCall: true,
  googleMeet: false,
  emailLinkId: null,
  enabled,
  scheduleId: 'schedule-1',
  mode: 'one_on_one',
  hosts: [VIEWER_ID],
  beforeMinutes: 0,
  afterMinutes: 0,
  noticeMinutes: 0,
  horizonDays: 60,
  intervalMinutes: 30,
  dailyLimit: null,
  requiresConfirmation: false,
  questions: [],
});

const PAGE_ID = '00000000-0000-4000-8000-000000000001';

/** A booking page the viewer saved, with one link on and one turned off. */
const SAVED_PAGE = {
  id: PAGE_ID,
  name: 'Vera Viewer',
  description: '',
  schedules: [],
  defaultScheduleId: null,
  eventTypes: [
    bookingLink('Intro call', 'intro-call', true),
    bookingLink('Old link', 'old-link', false),
  ],
  revision: 3,
};

/** A saved booking page whose only link is turned off. */
const PAGE_WITHOUT_LINKS = {
  ...SAVED_PAGE,
  eventTypes: [bookingLink('Old link', 'old-link', false)],
};

/** The page the service holds for a viewer who has never saved one. */
const UNSAVED_PAGE = {
  ...SAVED_PAGE,
  eventTypes: [],
  revision: 0,
};

/**
 * Answers the viewer's calendars, inboxes and booking page, saving what the
 * app writes to it. `hold` leaves the booking page unanswered until the
 * returned `release`.
 */
async function answerBooking(
  page: Page,
  state: {
    calendars: unknown[];
    links: unknown[];
    profile: unknown;
    hold?: boolean;
  }
) {
  await answerCalendar(page, { events: [], calendars: state.calendars });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links: state.links } })
  );
  const held: Route[] = [];
  let holding = state.hold ?? false;
  const saves: { eventTypes: { title: string }[] }[] = [];
  await page.route('**/scheduling/settings', (route) => {
    const request = route.request();
    if (request.method() === 'PUT') {
      const body = request.postDataJSON() as (typeof saves)[number];
      saves.push(body);
      return route.fulfill({ json: { profile: { ...body, revision: 1 } } });
    }
    if (request.method() !== 'GET') return route.fallback();
    if (holding) {
      held.push(route);
      return;
    }
    return route.fulfill({ json: { profile: state.profile } });
  });
  return {
    saves,
    release: async () => {
      holding = false;
      await Promise.all(
        held.map((route) => route.fulfill({ json: { profile: state.profile } }))
      );
    },
  };
}

const section = (page: Page) =>
  page.getByRole('region', { name: 'Booking links' });

/** Until the calendars and inboxes are read, no Connect calendar can show. */
const calendarsRead = (page: Page) =>
  expect(page.locator('main[data-calendars-read="true"]')).toBeAttached();

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
  isMobile: true,
});

test('lists saved booking links while calendar access is off', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await answerBooking(page, {
    calendars: [],
    links: [inbox(false)],
    profile: SAVED_PAGE,
  });
  await openFixture(page, '/booking-links.html');

  const links = section(page);
  const intro = links.getByRole('button', { name: 'Intro call' });
  await expect(intro).toBeVisible();
  await expect(links.getByRole('button', { name: 'Old link' })).toHaveCount(0);
  await calendarsRead(page);
  await expect(
    links.getByRole('button', { name: 'Connect calendar' })
  ).toHaveCount(0);
  await expect(
    links.getByRole('button', { name: 'Manage booking links' })
  ).toBeVisible();

  await intro.tap();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toContain('intro-call');
});

test('keeps Connect calendar out while a saved page loads', async ({
  page,
}) => {
  const booking = await answerBooking(page, {
    calendars: [],
    links: [inbox(false)],
    profile: SAVED_PAGE,
    hold: true,
  });
  // The held read keeps the network busy, so the page never goes idle.
  await page.goto('/booking-links.html');

  const links = section(page);
  await expect(
    links.getByRole('status', { name: 'Loading booking links…' })
  ).toBeVisible();
  await calendarsRead(page);
  await expect(
    links.getByRole('button', { name: 'Connect calendar' })
  ).toHaveCount(0);

  await booking.release();
  await expect(links.getByRole('button', { name: 'Intro call' })).toBeVisible();
  await expect(
    links.getByRole('button', { name: 'Connect calendar' })
  ).toHaveCount(0);
});

for (const calendarAccess of [false, true]) {
  test(`says No booking links for a saved page without one, calendar access ${calendarAccess ? 'on' : 'off'}`, async ({
    page,
  }) => {
    const booking = await answerBooking(page, {
      calendars: calendarAccess ? [outlookCalendar()] : [],
      links: [inbox(calendarAccess)],
      profile: PAGE_WITHOUT_LINKS,
    });
    await openFixture(page, '/booking-links.html');

    const links = section(page);
    const empty = links.getByRole('button', { name: 'No booking links' });
    await expect(empty).toBeVisible();
    await expect(empty).toContainText('Create');
    await expect(links.getByRole('button', { name: 'Old link' })).toHaveCount(
      0
    );
    await calendarsRead(page);
    await expect(
      links.getByRole('button', { name: 'Connect calendar' })
    ).toHaveCount(0);
    await expect(
      links.getByRole('button', { name: 'Manage booking links' })
    ).toBeVisible();

    await empty.tap();
    const navigations = await page.evaluate(
      () => (window as unknown as { __navigations: unknown[] }).__navigations
    );
    expect(navigations).toEqual([
      {
        route: 'view-booking-links',
        search: { scheduling: { createBookingLink: ['true'] } },
      },
    ]);
    expect(booking.saves).toEqual([]);
  });
}

test('offers Connect calendar before a booking page is saved', async ({
  page,
}) => {
  await answerBooking(page, {
    calendars: [],
    links: [],
    profile: UNSAVED_PAGE,
  });
  await openFixture(page, '/booking-links.html');

  const links = section(page);
  await expect(
    links.getByRole('button', { name: 'Connect calendar' })
  ).toBeVisible();
  await expect(links.getByRole('button', { name: 'Intro call' })).toHaveCount(
    0
  );
});

test('lists the first booking link once a calendar takes bookings', async ({
  page,
}) => {
  const booking = await answerBooking(page, {
    calendars: [outlookCalendar()],
    links: [inbox(true)],
    profile: UNSAVED_PAGE,
  });
  await openFixture(page, '/booking-links.html');

  const links = section(page);
  await expect(
    links.getByRole('button', { name: "Vera's Booking Link" })
  ).toBeVisible();
  await calendarsRead(page);
  await expect(
    links.getByRole('button', { name: 'Connect calendar' })
  ).toHaveCount(0);
  expect(
    booking.saves.map((save) => save.eventTypes.map((event) => event.title))
  ).toEqual([["Vera's Booking Link"]]);
});
