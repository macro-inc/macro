import { expect, type Page, test } from '@playwright/test';
import { answerCalendar } from './calendar-routes';
import { expectNoEnglish, LANGUAGES, wordsIn } from './language';
import { openFixture } from './serve-from-node';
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
const DATA = [
  'Work',
  'Projects',
  'Holidays in United States',
  'viewer@example.com',
  'work@example.com',
  'invalid_grant',
];

async function answerSettings(page: Page) {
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

async function screenshot(page: Page, name: string) {
  if (process.env.SETTINGS_SCREENSHOT_DIR)
    await page.screenshot({
      path: `${process.env.SETTINGS_SCREENSHOT_DIR}/${name}.png`,
      fullPage: true,
    });
}

for (const { locale, messages } of LANGUAGES) {
  const words = wordsIn(messages).calendar;

  test.describe(`Settings → Calendar in ${locale}`, () => {
    test.use({ locale, viewport: { width: 1280, height: 900 } });

    // Class web-cal-interface-language: when this fails, Settings → Calendar,
    // its color picker or its turn-off confirmation shows English beside the
    // interface language.
    test('speaks the interface language, its picker and confirmation too', async ({
      page,
    }) => {
      await answerSettings(page);
      await openFixture(page, '/settings.html');
      const main = page.locator('main');
      await expect(
        main.getByRole('heading', { name: words.connectedCalendars })
      ).toBeVisible();
      await expect(
        main.getByRole('switch', {
          name: words.calendarCountsAsBusy.replace('{{calendar}}', 'Work'),
        })
      ).toBeChecked();
      await expect(
        main.getByText(words.syncFailed.replace('{{error}}', 'invalid_grant'))
      ).toBeVisible();
      await expect(main.getByText(words.yourTimeZone).first()).toBeVisible();
      await expect(
        main.getByRole('button', { name: words.yourTimeZone })
      ).toContainText('New York');
      await expect(
        main.getByText(words.sharingBusyDescription, { exact: true })
      ).toBeVisible();
      await expectNoEnglish(main, messages, DATA);
      await screenshot(page, `settings-desktop-${locale}`);

      // Settings search jumps to the English targets in its index, whatever
      // the titles read.
      const connected = main.locator(
        '[data-settings-target="connected-calendars"]'
      );
      await expect(connected).toHaveCount(1);
      await expect(
        connected.getByRole('heading', { name: words.connectedCalendars })
      ).toBeVisible();
      const countdown = main.locator(
        '[data-settings-target="next-meeting-countdown"]'
      );
      await expect(countdown).toHaveCount(1);
      await expect(
        countdown.getByRole('switch', { name: words.meetingCountdown })
      ).toBeVisible();
      await expect(countdown.getByRole('heading')).toHaveCount(0);
      const accounts = main.locator(
        '[data-settings-target="calendar-accounts"]'
      );
      await expect(accounts).toHaveCount(1);
      await expect(accounts).toContainText(words.calendarAccounts);
      const timeZone = main.locator('[data-settings-target="your-time-zone"]');
      await expect(timeZone).toHaveCount(1);
      await expect(
        timeZone.getByRole('button', { name: words.yourTimeZone })
      ).toBeVisible();
      const askTimeZone = main.locator(
        '[data-settings-target="ask-when-this-device-is-in-another-time-zone"]'
      );
      await expect(askTimeZone).toHaveCount(1);
      await expect(
        askTimeZone.getByRole('switch', {
          name: words.askWhenDeviceTimeZoneDiffers,
        })
      ).toBeVisible();
      const sharing = main.locator('[data-settings-target="team-sharing"]');
      await expect(sharing).toHaveCount(1);
      await expect(
        sharing.getByRole('heading', { name: words.teamSharing })
      ).toBeVisible();

      await main
        .getByRole('button', {
          name: words.calendarColorFor
            .replace('{{calendar}}', 'Work')
            .replace('{{email}}', 'viewer@example.com'),
        })
        .click();
      const picker = page.getByRole('dialog', { name: words.color });
      await expect(picker).toBeVisible();
      await expectNoEnglish(picker, messages, DATA);
      await page.keyboard.press('Escape');
      await expect(picker).toHaveCount(0);

      await main
        .getByRole('button', { name: words.disconnectAccount, exact: true })
        .click();
      const confirm = page.getByRole('dialog', { name: words.turnOffTitle });
      await expect(confirm).toBeVisible();
      await expectNoEnglish(confirm, messages, DATA);
    });
  });

  test.describe(`the phone Calendar settings page in ${locale}`, () => {
    test.use({
      locale,
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    // Class web-cal-interface-language: when this fails, the phone Calendar
    // settings page, its availability wheels or its Busy calendars page shows
    // English beside the interface language.
    test('speaks the interface language, Busy calendars too', async ({
      page,
    }) => {
      await answerSettings(page);
      await openFixture(page, '/settings.html?surface=phone');
      const main = page.locator('main');
      await expect(
        main.getByRole('heading', { name: words.settingsTitle })
      ).toBeVisible();
      await expect(
        main.getByText(words.shareWithTeammates, { exact: true })
      ).toBeVisible();
      // A long translation puts the row's value under its label instead of
      // cutting either one short.
      const share = main.getByRole('button', {
        name: words.shareWithTeammates,
        exact: true,
      });
      await expect(share).toHaveAccessibleDescription(words.sharingBusy);
      expect(
        await share.evaluate((row) =>
          [...row.querySelectorAll('span')].every(
            (part) => part.scrollWidth <= part.clientWidth
          )
        )
      ).toBe(true);
      await expect(
        main.getByText(words.yourTimeZone, { exact: true })
      ).toBeVisible();
      await expect(main.getByText(/^New York/)).toBeVisible();
      await expectNoEnglish(main, messages, DATA);
      await screenshot(page, `settings-phone-${locale}`);

      await main
        .getByRole('button', { name: words.settingsStartTime, exact: true })
        .tap();
      await expect(
        main.getByRole('spinbutton', { name: words.wheelHour, exact: true })
      ).toBeVisible();
      await expectNoEnglish(main, messages, DATA);
      await main
        .getByRole('button', { name: words.settingsStartTime, exact: true })
        .tap();

      await main.getByText(words.busyCalendars, { exact: true }).tap();
      await expect(
        main.getByRole('heading', { name: words.busyCalendars })
      ).toBeVisible();
      await expect(main.getByRole('checkbox', { name: 'Work' })).toBeChecked();
      await expectNoEnglish(main, messages, DATA);
      await screenshot(page, `settings-phone-busy-${locale}`);
    });
  });
}
