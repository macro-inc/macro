import { expect, type Locator, type Page, test } from '@playwright/test';
import { answerCalendar, outlookCalendar } from './calendar-routes';
import { expectNoEnglish, LANGUAGES, wordsIn } from './language';
import { openFixture } from './serve-from-node';
import { VIEWER_ID } from './stubs/user-context';

// A test can end while the preview's lazy chunks are still being relayed;
// closing the context disposes those responses mid-relay.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

/** One of the viewer's inboxes, its import finished. */
const inbox = (overrides: Record<string, unknown> = {}) => ({
  id: 'link-1',
  macro_id: VIEWER_ID,
  fusionauth_user_id: 'fixture-viewer',
  email_address: 'viewer@example.com',
  provider: 'OUTLOOK',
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

/** Opens the agent's draft over these inboxes and calendars. */
async function openDraft(
  page: Page,
  setup: {
    links: unknown[];
    calendars?: unknown[];
    requested?: string;
    query?: string;
  }
) {
  const calendar = await answerCalendar(page, {
    events: [],
    calendars: setup.calendars,
  });
  await page.route('**/email/links', (route) =>
    route.fulfill({ json: { links: setup.links } })
  );
  const query = new URLSearchParams(setup.query);
  if (setup.requested) query.set('calendar', setup.requested);
  await openFixture(page, `/draft.html?${query}`);
  const draft = page.getByRole('region', { name: 'Agent draft' });
  await expect(draft.getByLabel('Title')).toHaveValue('Customer demo');
  return { draft, calendar };
}

const notice = (draft: Locator) =>
  draft
    .getByRole('status')
    .filter({ hasText: /^(Connect a calendar|The requested calendar)/ });

/** Saves a screenshot when `DRAFT_SCREENSHOT_DIR` names a directory. */
async function screenshot(page: Page, name: string) {
  const directory = process.env.DRAFT_SCREENSHOT_DIR;
  if (directory) await page.screenshot({ path: `${directory}/${name}.png` });
}

// Class web-cal-draft-no-calendar: when this fails, an agent's event draft
// for someone with no calendar they can write to offers Choose calendar
// over an empty menu, or tells them to choose another calendar when there is
// none, instead of saying what to do, as the calendar's own composer does.
for (const device of ['desktop', 'phone'] as const) {
  test.describe(`an agent's event draft (${device})`, () => {
    if (device === 'phone')
      test.use({
        viewport: { width: 390, height: 844 },
        hasTouch: true,
        isMobile: true,
      });

    /** The calendar row; the desktop folds it into the group its summary opens. */
    async function calendarRow(draft: Locator) {
      if (device === 'desktop') {
        await draft.getByRole('button', { name: /Add reminder/ }).click();
        await expect(
          draft.getByRole('button', { name: 'Reminder', exact: true })
        ).toBeVisible();
      }
      return draft.getByRole('button', { name: 'Calendar', exact: true });
    }

    /** The row's choice for `name`, a menu item on desktop and a button on a phone. */
    const choice = (draft: Locator, name: string) =>
      device === 'desktop'
        ? draft.getByRole('menuitemradio', { name })
        : draft.getByRole('button', { name, exact: true }).last();

    test('asks to connect a calendar without offering an empty choice', async ({
      page,
    }) => {
      const { draft } = await openDraft(page, { links: [] });
      await expect(notice(draft)).toHaveText(
        /^Connect a calendar to create this event\.\s*Connect calendar$/
      );
      await expect(
        draft.getByText('Calendar event preview unavailable.')
      ).toBeVisible();
      await expect(draft.getByText('Choose calendar')).toHaveCount(0);
      await expect(await calendarRow(draft)).toHaveCount(0);
      await screenshot(page, `no-calendar-${device}`);
    });

    test('asks to reconnect an inbox without calendar access', async ({
      page,
    }) => {
      const { draft } = await openDraft(page, {
        links: [inbox({ needs_calendar_permission: true })],
      });
      await expect(notice(draft)).toHaveText(
        /^The requested calendar is unavailable\. Reconnect it\.\s*Reconnect calendar$/
      );
      await expect(draft.getByText('Choose calendar')).toHaveCount(0);
      await expect(await calendarRow(draft)).toHaveCount(0);
      await screenshot(page, `needs-access-${device}`);
    });

    test('offers another calendar while the requested one needs access', async ({
      page,
    }) => {
      const { draft } = await openDraft(page, {
        links: [
          inbox({ needs_reauth: true }),
          inbox({
            id: 'link-2',
            email_address: 'other@example.com',
            is_primary: false,
          }),
        ],
        calendars: [
          outlookCalendar(),
          {
            ...outlookCalendar(),
            id: 'calendar-2',
            emailLinkId: 'link-2',
            emailAddress: 'other@example.com',
          },
        ],
        requested: 'calendar-1',
      });
      await expect(notice(draft)).toHaveText(
        /^The requested calendar is unavailable\. Reconnect it or choose another calendar\.\s*Reconnect calendar$/
      );
      const row = await calendarRow(draft);
      await expect(row).toContainText('Choose calendar');
      await row.click();
      await expect(choice(draft, 'other@example.com')).toBeVisible();
    });

    test('offers the calendar once it arrives', async ({ page }) => {
      const { draft, calendar } = await openDraft(page, { links: [inbox()] });
      await expect(notice(draft)).toHaveText(
        'The requested calendar is unavailable. Wait for it to sync.'
      );
      const row = await calendarRow(draft);
      await expect(row).toHaveCount(0);

      calendar.calendars.push(outlookCalendar());
      await page.evaluate(() =>
        window.calendarFixture.refreshCalendar({
          event: 'synced',
          link_id: 'link-1',
        })
      );
      await expect(notice(draft)).toHaveCount(0);
      await expect(row).toContainText('viewer@example.com');
      if (device === 'phone') {
        await row.click();
        await expect(choice(draft, 'viewer@example.com')).toHaveAttribute(
          'aria-pressed',
          'true'
        );
        await screenshot(page, 'calendar-arrived-phone');
        return;
      }
      await row.focus();
      await page.keyboard.press('Enter');
      const option = choice(draft, 'viewer@example.com');
      await expect(option).toBeVisible();
      await screenshot(page, 'calendar-arrived-desktop');
      await page.keyboard.press('Escape');
      await expect(option).toHaveCount(0);
      await expect(row).toBeFocused();
    });
  });
}

for (const { locale, messages } of LANGUAGES) {
  const words = wordsIn(messages).calendar;
  for (const device of ['desktop', 'phone'] as const) {
    test.describe(`an agent's event draft in ${locale} (${device})`, () => {
      test.use({
        locale,
        ...(device === 'phone'
          ? {
              viewport: { width: 390, height: 844 },
              hasTouch: true,
              isMobile: true,
            }
          : {}),
      });

      /** Opens the draft once the language's messages have loaded. */
      async function openInLanguage(page: Page, links: unknown[]) {
        await answerCalendar(page, { events: [] });
        await page.route('**/email/links', (route) =>
          route.fulfill({ json: { links } })
        );
        await openFixture(page, '/draft.html');
        const draft = page.getByRole('region', { name: 'Agent draft' });
        await expect(
          draft.getByLabel(words.composerTitle, { exact: true })
        ).toHaveValue('Customer demo');
        return draft;
      }

      // Class web-cal-interface-language: when this fails, an agent's event
      // draft says what to do about its calendar, or labels its preview, in
      // English beside fields in the interface language.
      test('asks to connect a calendar in the interface language', async ({
        page,
      }) => {
        const draft = await openInLanguage(page, []);
        await expect(
          draft.getByText(words.draftNoCalendar, { exact: true })
        ).toBeVisible();
        await expect(
          draft.getByRole('button', {
            name: words.draftConnectCalendar,
            exact: true,
          })
        ).toBeVisible();
        await expect(
          draft.getByRole('region', { name: words.previewRegion })
        ).toBeVisible();
        await expectNoEnglish(draft, messages);
        await screenshot(page, `language-${locale}-${device}`);
      });

      // Class web-cal-interface-language: when this fails, the draft asks to
      // reconnect a calendar in English.
      test('asks to reconnect in the interface language', async ({ page }) => {
        const draft = await openInLanguage(page, [
          inbox({ needs_calendar_permission: true }),
        ]);
        await expect(
          draft.getByText(words.draftReconnect, { exact: true })
        ).toBeVisible();
        await expect(
          draft.getByRole('button', {
            name: words.draftReconnectCalendar,
            exact: true,
          })
        ).toBeVisible();
        await expectNoEnglish(draft, messages);
      });
    });
  }
}

test.describe('an agent’s event draft on a device far east of its zone', () => {
  // Kiritimati is 19 hours ahead of New York in January: the agent's noon
  // New York on a Wednesday is 7am Thursday there.
  test.use({ timezoneId: 'Pacific/Kiritimati' });

  // Class web-cal-draft-zone: when this fails, an agent's event draft shows
  // and edits its times in the device's zone instead of the zone the agent
  // gave it, as the composer does a new event in the person's zone.
  test('shows, repeats and creates the event in its own zone', async ({
    page,
  }) => {
    const { draft } = await openDraft(page, {
      links: [inbox()],
      calendars: [outlookCalendar()],
      query: 'weekly',
    });
    // The summary names the event's day, time and zone; Thursday 7am is the
    // device's reading.
    await draft.getByRole('button', { name: /^Wed, Jan 2, 12/ }).click();
    await expect(
      draft.getByRole('combobox', { name: 'event start time' })
    ).toHaveValue('12:00');
    await expect(
      draft.getByRole('button', { name: 'Time zone', exact: true })
    ).toContainText(
      (await page.evaluate(
        () =>
          new Intl.DateTimeFormat('en-US', {
            timeZone: 'America/New_York',
            timeZoneName: 'short',
            year: 'numeric',
          })
            .formatToParts(new Date('2030-01-02T17:00:00Z'))
            .find((part) => part.type === 'timeZoneName')?.value
      )) ?? ''
    );
    await expect(
      draft.getByRole('button', { name: 'Repeats', exact: true })
    ).toHaveText('Weekly on Wednesday');

    await draft
      .getByRole('button', { name: 'Create event', exact: true })
      .click();
    await expect
      .poll(() => page.evaluate(() => window.createdDrafts))
      .toEqual([
        expect.objectContaining({
          time: {
            kind: 'timed',
            startsAt: '2030-01-02T17:00:00.000Z',
            endsAt: '2030-01-02T18:00:00.000Z',
            timeZone: 'America/New_York',
          },
          recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=WE'],
        }),
      ]);
  });
});
