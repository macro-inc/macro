import type { Page } from '@playwright/test';
import { answerCalendar } from './calendar-routes';
import { VIEWER_ID } from './stubs/user-context';

const CAPABILITIES = {
  autoDecline: true,
  emailReminders: true,
  customRecurrence: true,
  removeConference: true,
  resetRsvp: true,
  guestPolicy: true,
  conferenceProvider: 'google_meet',
};

const calendar = (
  id: string,
  name: string,
  overrides: Record<string, unknown> = {}
) => ({
  id,
  name,
  provider: 'google',
  color: '#9fe1e7',
  emailAddress: 'viewer@example.com',
  emailLinkId: 'link-1',
  isPrimary: false,
  isSubscription: false,
  isWritable: true,
  contributesToAvailability: true,
  defaultReminders: [],
  capabilities: CAPABILITIES,
  ...overrides,
});

/**
 * The viewer's Google inbox with its own calendar, a subscribed one and one
 * whose sync failed, and a second inbox that still needs calendar access.
 */
const CALENDARS = [
  calendar('calendar-1', 'Work', { isPrimary: true }),
  calendar('holidays-1', 'Holidays in United States', {
    color: '#0b8043',
    isSubscription: true,
    isWritable: false,
    contributesToAvailability: false,
  }),
  calendar('projects-1', 'Projects', {
    color: '#f6bf26',
    syncError: 'invalid_grant',
  }),
];

const link = (overrides: Record<string, unknown>) => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: 'GMAIL',
  is_primary: true,
  is_sync_active: true,
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: true,
  sync_status: 'READY',
  settings: {},
  created_at: '2030-01-01T00:00:00Z',
  updated_at: '2030-01-01T00:00:00Z',
  ...overrides,
});

/** The fixture's own names, which no message translates. */
export const FIXTURE_NAMES = [
  'Work',
  'Projects',
  'Holidays in United States',
  'viewer@example.com',
  'work@example.com',
  'invalid_grant',
];

/**
 * Answers every route `settings.html` reads: the calendars above, both
 * inboxes, availability, a time zone set to New York and a team that shares
 * busy blocks.
 */
export async function answerSettings(page: Page) {
  await answerCalendar(page, { events: [], calendars: CALENDARS });
  await page.route('**/email/links', (route) =>
    route.fulfill({
      json: {
        links: [
          link({}),
          link({
            id: 'link-2',
            email_address: 'work@example.com',
            is_primary: false,
            needs_calendar_permission: true,
            has_calendar_data: false,
          }),
        ],
      },
    })
  );
  await page.route('**/availability-calendars', (route) =>
    route.fulfill({
      json: {
        calendars: CALENDARS.map((source) => ({
          calendarId: source.id,
          contributesToAvailability: source.contributesToAvailability,
          isPrimary: source.isPrimary,
          name: source.name,
        })),
      },
    })
  );
  await page.route('**/calendar/time-zone', (route) =>
    route.fulfill({
      json: {
        askToUpdate: true,
        timeZone: { timeZone: 'America/New_York', source: 'setting' },
      },
    })
  );
  await page.route('**/auth/team', (route) =>
    route.fulfill({
      json: {
        team: { id: 'team-1', name: 'Example team' },
        members: [{ user_id: VIEWER_ID }],
      },
    })
  );
  await page.route('**/team-sharing', (route) =>
    route.fulfill({ json: { sharing: 'busy_only' } })
  );
}
