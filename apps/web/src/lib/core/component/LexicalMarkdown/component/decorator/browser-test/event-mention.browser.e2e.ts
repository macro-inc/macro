import { expect, type Locator, type Page, test } from '@playwright/test';
import {
  expectNoEnglish,
  LANGUAGES,
  wordsIn,
} from '../../../../../../../features/calendar/browser-test/language';
import de from '../../../../../../i18n/locales/de';
import en from '../../../../../../i18n/locales/en';
import {
  MENTIONED_EVENTS,
  previewAnswer,
  SHARED_SERIES_ID,
  UNREADABLE_EVENTS,
} from './event-mention-events';

const fixture =
  '/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/event-mention.html';

// Titles and names the fixture's meetings carry, not messages.
const FIXTURE_WORDS = [
  ...MENTIONED_EVENTS.map(({ event }) => event.title),
  ...UNREADABLE_EVENTS.map(({ name }) => name),
  'Alex Example',
];

const DATE: Intl.DateTimeFormatOptions = {
  weekday: 'short',
  month: 'short',
  day: 'numeric',
};

type Service = { joinRequested: boolean };

/**
 * Answers the services the card calls: nothing reaches a real one, and the
 * preview API answers as the fixture's meetings stand, with the viewer's join
 * request once they have asked.
 */
async function stubServices(page: Page): Promise<Service> {
  const service: Service = { joinRequested: false };
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/calendar-events/preview', (route) => {
    const body: { items: { eventId: string }[] } = route
      .request()
      .postDataJSON();
    return route.fulfill({
      json: {
        items: previewAnswer(
          body.items.map(({ eventId }) => eventId),
          service.joinRequested
        ),
      },
    });
  });
  return service;
}

function chip(page: Page, label: string) {
  return page
    .getByRole('paragraph')
    .filter({ hasText: `${label}:` })
    .getByRole('link');
}

/** Hovers a meeting's chip and returns its card once it shows. */
async function openCard(page: Page, label: string): Promise<Locator> {
  await page.mouse.move(0, 0);
  await expect(page.locator('[data-popper-positioner]')).toHaveCount(0);
  await chip(page, label).hover();
  const card = page.locator('[data-popper-positioner]');
  await expect(card).toBeVisible();
  return card;
}

/** How the browser writes a date in `locale`, as the card does. */
function shortDate(page: Page, iso: string, locale: string) {
  return page.evaluate(
    ([value, tag, options]) => new Date(value).toLocaleDateString(tag, options),
    [iso, locale, DATE] as const
  );
}

for (const { locale, messages } of LANGUAGES) {
  const words = wordsIn(messages).calendar;
  const attendees = (count: number) => {
    const forms = words.attendeeCount as { one?: string; other: string };
    return (count === 1 && forms.one ? forms.one : forms.other).replace(
      '{{count}}',
      String(count)
    );
  };

  test.describe(`a mentioned meeting's card in ${locale}`, () => {
    test.use({ locale, timezoneId: 'UTC' });

    // Class web-cal-interface-language: when this fails, the card of a
    // meeting someone mentioned says where the viewer holds it, when it is,
    // who comes and what the viewer can do with it in English (or with
    // English dates) whatever the interface language.
    test('speaks the interface language for every kind of meeting', async ({
      page,
    }) => {
      await stubServices(page);
      await page.goto(fixture);

      const shared = await openCard(page, 'Shared series');
      await expect(shared).toContainText(words.previewNotOnCalendar);
      await expect(shared).toContainText(
        await shortDate(page, '2030-01-03T15:00:00Z', locale)
      );
      await expect(shared).not.toContainText(
        await shortDate(page, '2030-01-03T15:00:00Z', 'en-US')
      );
      await expect(shared).toContainText(
        words.previewRepeats.replace('{{schedule}}', '').trim()
      );
      await expect(shared).toContainText(attendees(3));
      for (const name of [
        words.askToJoin,
        words.addToCalendar,
        words.downloadIcs,
      ]) {
        await expect(
          shared.getByRole('button', { name, exact: true })
        ).toBeVisible();
      }
      await expectNoEnglish(shared, messages, FIXTURE_WORDS);

      const offsite = await openCard(page, 'Unjoinable offsite');
      await expect(offsite).toContainText(
        words.scheduleAllDay.replace('{{date}}', '').trim()
      );
      await expect(offsite).toContainText(words.joinCannotAddGuestsNote);
      await expect(
        offsite.getByRole('button', { name: words.askToJoin })
      ).toHaveCount(0);
      await expectNoEnglish(offsite, messages, FIXTURE_WORDS);

      const declined = await openCard(page, 'Declined meeting');
      await expect(
        declined.getByText(words.joinDeclined, { exact: true })
      ).toBeVisible();
      await expect(declined).toContainText(words.joinDeclinedNote);
      await expectNoEnglish(declined, messages, FIXTURE_WORDS);

      const invited = await openCard(page, 'Invited meeting');
      await expect(invited).toContainText(words.previewInvitedOnCalendar);
      await expect(invited).toContainText(attendees(1));
      await expectNoEnglish(invited, messages, FIXTURE_WORDS);

      const deleted = await openCard(page, 'Deleted event');
      await expect(deleted).toContainText(words.previewEventGone);
      await expect(deleted).not.toContainText(en.calendar.previewEventGone);

      const hidden = await openCard(page, 'Hidden event');
      await expect(hidden).toContainText(words.previewEventNoAccess);
      await expect(hidden).toContainText(
        words.previewSignedInAs.replace('{{email}}', 'viewer@example.com')
      );
      await expectNoEnglish(hidden, messages, FIXTURE_WORDS);
    });

    // Class web-cal-interface-language: when this fails, asking to join a
    // mentioned meeting answers in English whatever the interface language.
    test('answers Ask to join in the interface language', async ({ page }) => {
      const service = await stubServices(page);
      await page.route('**/calendar-events/*/join-requests', (route) => {
        service.joinRequested = true;
        return route.fulfill({
          json: {
            id: 'request-1',
            eventId: SHARED_SERIES_ID,
            requesterId: 'macro|viewer@example.com',
            requesterEmail: 'viewer@example.com',
            status: 'pending',
            createdAt: '2029-12-20T10:00:00Z',
          },
        });
      });
      await page.goto(fixture);

      const shared = await openCard(page, 'Shared series');
      const reread = page.waitForResponse('**/calendar-events/preview');
      await shared
        .getByRole('button', { name: words.askToJoin, exact: true })
        .click();
      await expect(
        page.getByText(words.askedToJoin, { exact: true })
      ).toBeVisible();
      await reread;
      await expect(
        shared.getByText(words.joinRequested, { exact: true })
      ).toBeVisible();
      await expectNoEnglish(shared, messages, FIXTURE_WORDS);

      // Opened again, the card shows the request the preview read returned,
      // not the one it just sent.
      const reopened = await openCard(page, 'Shared series');
      await expect(
        reopened.getByText(words.joinRequested, { exact: true })
      ).toBeVisible();
      await expect(
        reopened.getByRole('button', { name: words.askToJoin, exact: true })
      ).toHaveCount(0);
    });

    // Class web-cal-interface-language: when this fails, a meeting that
    // could not be added to the viewer's calendar says so in English
    // whatever the interface language.
    test('says Add to calendar failed in the interface language', async ({
      page,
    }) => {
      await stubServices(page);
      let copies = 0;
      await page.route('**/events/*/copy', (route) => {
        copies += 1;
        return route.fulfill({ status: 500, json: {} });
      });
      await page.goto(fixture);

      const shared = await openCard(page, 'Shared series');
      await shared
        .getByRole('button', { name: words.addToCalendar, exact: true })
        .click();
      await expect(
        page.getByText(words.addToCalendarFailed, { exact: true })
      ).toBeVisible();
      expect(copies).toBe(1);
    });
  });
}

test.describe("a mentioned meeting's card under a browser in another language", () => {
  test.use({ locale: 'en-US', timezoneId: 'UTC' });

  // Class web-cal-interface-language: when this fails, the card writes a
  // meeting's dates in the browser's language rather than the interface's.
  test('writes dates in the interface language', async ({ page }) => {
    const words = wordsIn(de).calendar;
    await stubServices(page);
    await page.goto(`${fixture}?language=de`);

    const shared = await openCard(page, 'Shared series');
    await expect(shared).toContainText(words.previewNotOnCalendar);
    await expect(shared).toContainText(
      await shortDate(page, '2030-01-03T15:00:00Z', 'de')
    );
    await expect(shared).not.toContainText(
      await shortDate(page, '2030-01-03T15:00:00Z', 'en-US')
    );
    await expectNoEnglish(shared, de, FIXTURE_WORDS);
  });
});
