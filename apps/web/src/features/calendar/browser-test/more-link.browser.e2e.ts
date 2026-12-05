import { expect, type Locator, type Page, test } from '@playwright/test';
import { answerCalendar, organizedEvent } from './calendar-routes';
import { openFixture } from './serve-from-node';

const MEETING_COUNT = 9;
const WEDNESDAY = 'td.fc-daygrid-day[data-date="2030-01-02"]';

// Nine one-hour meetings on Wednesday 2 January 2030, New York time: more
// than a day of the month holds.
const meetings = () =>
  Array.from({ length: MEETING_COUNT }, (_, index) =>
    organizedEvent({
      id: `event-meeting-${index}`,
      title: `Meeting ${index + 1}`,
      startsAt: `2030-01-02T${13 + index}:00:00Z`,
      endsAt: `2030-01-02T${14 + index}:00:00Z`,
    })
  );

const POLISH_EVENTS: Record<Intl.LDMLPluralRule, string> = {
  zero: 'wydarzeń',
  one: 'wydarzenie',
  two: 'wydarzenia',
  few: 'wydarzenia',
  many: 'wydarzeń',
  other: 'wydarzenia',
};

interface Wording {
  locale: string;
  link: (count: number) => string;
  hint: (count: number) => string;
  close: string;
}

const WORDINGS: Wording[] = [
  {
    locale: 'en-US',
    link: (count) => `+${count} more`,
    hint: (count) => `Show ${count} more event${count === 1 ? '' : 's'}`,
    close: 'Close',
  },
  {
    locale: 'de-DE',
    link: (count) => `+${count} weitere`,
    hint: (count) =>
      count === 1
        ? `${count} weiteren Termin anzeigen`
        : `${count} weitere Termine anzeigen`,
    close: 'Schließen',
  },
  {
    locale: 'ja-JP',
    link: (count) => `他${count}件`,
    hint: (count) => `さらに${count}件の予定を表示`,
    close: '閉じる',
  },
  {
    locale: 'pl-PL',
    link: (count) => `+${count} więcej`,
    hint: (count) =>
      `Pokaż jeszcze ${count} ${POLISH_EVENTS[new Intl.PluralRules('pl').select(count)]}`,
    close: 'Zamknij',
  },
];

const ENGLISH = WORDINGS[0]!;
const GERMAN = WORDINGS[1]!;

async function openMonth(page: Page) {
  // The calendar only reads ranges near today.
  await page.clock.setFixedTime(new Date('2030-01-02T15:00:00Z'));
  await answerCalendar(page, { events: meetings() });
  await openFixture(page, '/grid.html?view=month&surface=page');
}

/** The meetings Wednesday's cell leaves out, counted from the grid itself. */
async function hiddenMeetings(page: Page): Promise<number> {
  const harnesses = page.locator(`${WEDNESDAY} .fc-daygrid-event-harness`);
  await expect(harnesses).toHaveCount(MEETING_COUNT);
  const shown = await harnesses.evaluateAll(
    (elements) =>
      elements.filter(
        (element) => getComputedStyle(element).visibility !== 'hidden'
      ).length
  );
  return MEETING_COUNT - shown;
}

async function expectWording(page: Page, link: Locator, wording: Wording) {
  await expect(async () => {
    const hidden = await hiddenMeetings(page);
    expect(hidden).toBeGreaterThan(0);
    expect(await link.locator('.calendar-more-text').textContent()).toBe(
      wording.link(hidden)
    );
    expect(await link.getAttribute('title')).toBe(wording.hint(hidden));
  }).toPass();
}

for (const wording of WORDINGS) {
  test.describe(`a busy day of the month in ${wording.locale}`, () => {
    test.use({ locale: wording.locale });

    // Class web-cal-interface-language: when this fails, a day with more
    // meetings than fit says how many more, and its tooltip and the list's
    // close button speak, in English (or with the wrong plural) whatever the
    // interface language.
    test('says how many more meetings it holds in the interface language', async ({
      page,
    }) => {
      await openMonth(page);
      const link = page.locator(`${WEDNESDAY} .fc-daygrid-more-link`);
      await expectWording(page, link, wording);

      await link.click();
      const close = page.locator('.fc-more-popover .fc-popover-close');
      await expect(close).toHaveAttribute('title', wording.close);
      await close.click();
      await expect(page.locator('.fc-more-popover')).toHaveCount(0);

      await link.focus();
      await page.keyboard.press('Enter');
      await expect(close).toHaveAttribute('title', wording.close);
    });
  });
}

test.describe('a busy day of the month while German loads', () => {
  test.use({ locale: 'de-DE' });

  // Class web-cal-interface-language: when this fails, the month drawn
  // before the interface language's messages arrive keeps its English
  // "+N more" link until something else redraws the grid.
  test('switches the link to German once the messages arrive', async ({
    page,
  }) => {
    await openMonth(page);
    let release: () => void = () => undefined;
    const released = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(/\/lib\/i18n\/locales\/de\.ts/, async (route) => {
      await released;
      await route.fallback();
    });
    await page.reload({ waitUntil: 'domcontentloaded' });

    const link = page.locator(`${WEDNESDAY} .fc-daygrid-more-link`);
    await expectWording(page, link, ENGLISH);
    release();
    await expectWording(page, link, GERMAN);
  });
});
