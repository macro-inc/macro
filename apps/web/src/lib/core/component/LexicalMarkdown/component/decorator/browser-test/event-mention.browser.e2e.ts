import {
  expect,
  type Locator,
  type Page,
  type Route,
  test,
} from '@playwright/test';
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

// The clock the chips are read at: Tuesday, January 1, 2030, 9am UTC.
const NOW = new Date('2030-01-01T09:00:00Z');

// The calendar's preferences, where the person's 12/24-hour clock is kept.
const CALENDAR_PREFERENCES_KEY = 'macro:pref:calendar:settings';

/**
 * When each chip says its meeting starts, at `NOW`, on the language's own
 * 24-hour clock: the weekday within the coming week, the date past it, and
 * the time unless it lasts all day.
 */
const CHIP_STARTS: Record<
  'de-DE' | 'ja-JP',
  Record<string, readonly [string, string?]>
> = {
  'de-DE': {
    'Shared series': ['Donnerstag', '15:00'],
    'Unjoinable offsite': ['Montag'],
    'Next week': ['10. Jan.', '15:00'],
    'Next year': ['3. Feb. 2031', '15:00'],
  },
  'ja-JP': {
    'Shared series': ['木曜日', '15:00'],
    'Unjoinable offsite': ['月曜日'],
    'Next week': ['1月10日', '15:00'],
    'Next year': ['2031年2月3日', '15:00'],
  },
};

/** The shared series' weekday and time on a 12-hour clock. */
const TWELVE_HOUR = {
  'de-DE': ['Donnerstag', '3:00 PM'],
  'ja-JP': ['木曜日', '午後3:00'],
} as const;

/** A chip's start as the language's message writes a day and a time. */
function startIn(
  words: { previewDayTime: string },
  day: string,
  time?: string
) {
  return time
    ? words.previewDayTime.replace('{{date}}', day).replace('{{time}}', time)
    : day;
}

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

function titleOf(label: string) {
  const mentioned = MENTIONED_EVENTS.find((event) => event.label === label);
  if (!mentioned) throw new Error(`No meeting labelled ${label}`);
  return mentioned.event.title;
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

    // Class web-cal-interface-language: when this fails, a mentioned
    // meeting's chip says when it starts in English ("Thursday at 3:00 PM"),
    // or names a meeting a week or more away by a weekday of this week.
    test('says when each meeting starts in the interface language', async ({
      page,
    }) => {
      await page.clock.setFixedTime(NOW);
      await stubServices(page);
      await page.goto(fixture);

      for (const [label, [day, time]] of Object.entries(CHIP_STARTS[locale])) {
        await expect(chip(page, label)).toHaveText(
          `${titleOf(label)} ${startIn(words, day, time)}`
        );
      }
    });

    // Class web-cal-interface-language: when this fails, a mentioned
    // meeting's chip or card ignores the 12/24-hour clock the person chose.
    test("keeps the person's 12-hour clock", async ({ page }) => {
      await page.addInitScript(
        ([key]) =>
          localStorage.setItem(key, JSON.stringify({ timeFormat: '12-hour' })),
        [CALENDAR_PREFERENCES_KEY] as const
      );
      await page.clock.setFixedTime(NOW);
      await stubServices(page);
      await page.goto(fixture);

      const [day, time] = TWELVE_HOUR[locale];
      await expect(chip(page, 'Shared series')).toHaveText(
        `${titleOf('Shared series')} ${startIn(words, day, time)}`
      );
      const shared = await openCard(page, 'Shared series');
      await expect(shared).toContainText(time);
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
    await page.clock.setFixedTime(NOW);
    await stubServices(page);
    await page.goto(`${fixture}?language=de`);

    // The browser's own clock is a 12-hour one.
    await expect(chip(page, 'Shared series')).toHaveText(
      `${titleOf('Shared series')} ${startIn(words, 'Donnerstag', '3:00 PM')}`
    );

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

/** Presses Tab until `target` has the keyboard, failing if focus leaves `card`. */
async function tabTo(page: Page, card: Locator, target: Locator) {
  for (let presses = 0; presses < 10; presses += 1) {
    await page.keyboard.press('Tab');
    await expect(card.locator(':focus')).toHaveCount(1);
    if (await target.evaluate((element) => element === document.activeElement))
      return;
  }
  throw new Error('Tab never reached the control');
}

test.describe("a mentioned meeting's card from the keyboard", () => {
  test.use({ locale: 'en-US', timezoneId: 'UTC' });

  /**
   * Tabs onto the first chip from the channel header's Call button (with
   * nothing focused, Tab is the channel's tabs') and returns its card once
   * focus opens it.
   */
  async function tabOntoSharedSeries(page: Page) {
    await page.goto(fixture);
    const shared = chip(page, 'Shared series');
    await expect(shared).toBeVisible();
    await page.getByRole('button', { name: 'Call' }).focus();
    await page.keyboard.press('Tab');
    await expect(shared).toBeFocused();
    const card = page.locator('[data-popper-positioner]');
    await expect(card).toBeVisible();
    return { shared, card };
  }

  // Class web-hover-card-keyboard: when this fails, Tab on a mention whose
  // card is open goes on to the next mention, so the card's buttons can't be
  // reached without a mouse.
  test('Tab moves into the card, through its buttons and on past it', async ({
    page,
  }) => {
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);
    const words = en.calendar;

    for (const name of [
      words.askToJoin,
      words.addToCalendar,
      words.downloadIcs,
    ]) {
      await tabTo(page, card, card.getByRole('button', { name, exact: true }));
    }

    // Past the card's last control, the keyboard goes on to the next mention.
    const offsite = chip(page, 'Unjoinable offsite');
    for (let presses = 0; presses < 10; presses += 1) {
      if (
        await offsite.evaluate((element) => element === document.activeElement)
      )
        break;
      await page.keyboard.press('Tab');
    }
    await expect(offsite).toBeFocused();
    await expect(page.locator('[data-popper-positioner]')).not.toContainText(
      titleOf('Shared series')
    );

    // Back on the mention, Shift+Tab from the card's first control returns
    // to it with the card still open.
    await page.keyboard.press('Shift+Tab');
    await expect(shared).toBeFocused();
    await expect(card).toContainText(titleOf('Shared series'));
    await page.keyboard.press('Tab');
    await expect(card.locator(':focus')).toHaveCount(1);
    await page.keyboard.press('Shift+Tab');
    await expect(shared).toBeFocused();
    await expect(card).toContainText(titleOf('Shared series'));
  });

  // Class web-hover-card-keyboard: when this fails, a card button reached
  // from the keyboard does nothing on Enter, or the button, turning into
  // "Requested", takes the keyboard with it.
  test('Enter presses the card button the keyboard is on', async ({ page }) => {
    await stubServices(page);
    await page.route('**/calendar-events/*/join-requests', (route) =>
      route.fulfill({
        json: {
          id: 'request-1',
          eventId: SHARED_SERIES_ID,
          requesterId: 'macro|viewer@example.com',
          requesterEmail: 'viewer@example.com',
          status: 'pending',
          createdAt: '2029-12-20T10:00:00Z',
        },
      })
    );
    const { card } = await tabOntoSharedSeries(page);
    const askToJoin = card.getByRole('button', {
      name: en.calendar.askToJoin,
      exact: true,
    });
    await tabTo(page, card, askToJoin);

    await page.keyboard.press('Enter');
    await expect(
      page.getByText(en.calendar.askedToJoin, { exact: true })
    ).toBeVisible();
    await expect(
      card.getByText(en.calendar.joinRequested, { exact: true })
    ).toBeVisible();
    // Add to calendar goes too while the request is open.
    await expect(
      card.getByRole('button', { name: en.calendar.downloadIcs, exact: true })
    ).toBeFocused();
  });

  // Class web-hover-card-keyboard: when this fails, a card button that turns
  // disabled while its request is out leaves the keyboard nowhere.
  test('a card button busy after Enter hands the keyboard on', async ({
    page,
  }) => {
    await stubServices(page);
    const held: Route[] = [];
    await page.route('**/calendar-events/*/join-requests', (route) => {
      held.push(route);
    });
    const { card } = await tabOntoSharedSeries(page);
    const askToJoin = card.getByRole('button', {
      name: en.calendar.askToJoin,
      exact: true,
    });
    await tabTo(page, card, askToJoin);

    await page.keyboard.press('Enter');
    await expect(askToJoin).toBeDisabled();
    await expect.poll(() => held.length).toBe(1);
    await expect(
      card.getByRole('button', { name: en.calendar.addToCalendar, exact: true })
    ).toBeFocused();
  });

  // Class web-hover-card-keyboard: when this fails, a card that closes for
  // another reason (a scroll, the pointer leaving) while the keyboard is in
  // it leaves the keyboard nowhere, or opens again from the mention.
  test('a card closing around the keyboard leaves it on the mention', async ({
    page,
  }) => {
    await page.clock.install();
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);
    await page.keyboard.press('Tab');
    await expect(card.locator(':focus')).toHaveCount(1);

    await page.evaluate(() => window.dispatchEvent(new Event('scroll')));
    await expect(card).toHaveCount(0);
    await expect(shared).toBeFocused();
    await page.clock.runFor(1000);
    await expect(card).toHaveCount(0);
  });

  // Class web-hover-card-keyboard: when this fails, opening a mention's card
  // closes it and builds it again in the same frame.
  test('opens the card once', async ({ page }) => {
    await page.addInitScript(() => {
      let opened = 0;
      new MutationObserver((records) => {
        for (const record of records)
          for (const node of record.addedNodes)
            if (
              node instanceof Element &&
              (node.matches('[data-popper-positioner]') ||
                node.querySelector('[data-popper-positioner]'))
            )
              document.documentElement.dataset.cardsOpened = String(++opened);
      }).observe(document, { childList: true, subtree: true });
    });
    await stubServices(page);
    const { card } = await tabOntoSharedSeries(page);
    await expect(card).toContainText(titleOf('Shared series'));

    await expect(page.locator('html')).toHaveAttribute(
      'data-cards-opened',
      '1'
    );
  });

  // Class web-hover-card-keyboard: when this fails, Escape in a mention's
  // card closes it with the keyboard nowhere.
  test('Escape in the card returns the keyboard to the mention', async ({
    page,
  }) => {
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);

    await page.keyboard.press('Tab');
    await expect(card.locator(':focus')).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await expect(shared).toBeFocused();
  });

  // Class web-hover-card-keyboard: when this fails, Escape on a mention
  // whose card is open sends the keyboard to the message list.
  test('Escape on the mention closes its card and keeps the keyboard there', async ({
    page,
  }) => {
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);

    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await expect(shared).toBeFocused();

    // With the card closed, Escape is the list's again.
    await page.keyboard.press('Escape');
    await expect(page.getByRole('main', { name: 'Messages' })).toBeFocused();
  });

  // Class web-hover-card-keyboard: when this fails, Tab or Shift+Tab on a
  // mention whose card is closed switches the channel's tabs (Messages to
  // Attachments) instead of moving on from the mention.
  test("Tab and Shift+Tab on a mention move on from it, leaving the channel's tabs", async ({
    page,
  }) => {
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);
    const channelTab = page.getByTestId('channel-tab');

    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await expect(shared).toBeFocused();
    await page.keyboard.press('Tab');
    const offsite = chip(page, 'Unjoinable offsite');
    await expect(offsite).toBeFocused();
    await expect(channelTab).toHaveText('messages');

    await expect(card).toContainText(titleOf('Unjoinable offsite'));
    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await expect(offsite).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(shared).toBeFocused();
    await expect(channelTab).toHaveText('messages');

    // On the message list itself, Tab is the channel's tabs'.
    await expect(card).toContainText(titleOf('Shared series'));
    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('main', { name: 'Messages' })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(channelTab).toHaveText('attachments');
  });

  // Class web-hover-card-keyboard: when this fails, a number key on a
  // mention switches the channel's tabs.
  test("number keys on a mention leave the channel's tabs", async ({
    page,
  }) => {
    await stubServices(page);
    const { shared, card } = await tabOntoSharedSeries(page);
    const channelTab = page.getByTestId('channel-tab');

    await page.keyboard.press('2');
    await expect(shared).toBeFocused();
    await expect(channelTab).toHaveText('messages');
    await page.keyboard.press('Escape');
    await expect(card).toHaveCount(0);
    await page.keyboard.press('3');
    await expect(shared).toBeFocused();
    await expect(channelTab).toHaveText('messages');

    // On the message list itself, the channel's tabs take them.
    await page.keyboard.press('Escape');
    await expect(page.getByRole('main', { name: 'Messages' })).toBeFocused();
    await page.keyboard.press('2');
    await expect(channelTab).toHaveText('attachments');
  });
});
