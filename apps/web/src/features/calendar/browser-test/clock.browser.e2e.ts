import { expect, test } from '@playwright/test';
import { answerCalendar, organizedEvent } from './calendar-routes';
import { openFixture } from './serve-from-node';

// One hour on Wednesday 2 January 2030, 10:00 to 11:00 New York time.
const standup = () =>
  organizedEvent({
    id: 'event-standup',
    title: 'Standup',
    startsAt: '2030-01-02T15:00:00Z',
    endsAt: '2030-01-02T16:00:00Z',
  });

// How the 12-hour clock reads at 10:00, from 10:00 to 11:00, and at 10:05 in
// each language. German writes the 12-hour clock with AM and PM, as English
// does; Japanese and Korean put their own day period before the hour.
const CLOCKS = [
  {
    locale: 'en-US',
    hour: '10am',
    meeting: '10 – 11am',
    now: '10:05am',
  },
  {
    locale: 'de-DE',
    hour: '10am',
    meeting: '10 – 11am',
    now: '10:05am',
  },
  {
    locale: 'ja-JP',
    hour: '午前10時',
    meeting: '午前10時 – 11時',
    now: '午前10:05',
  },
  {
    locale: 'ko-KR',
    hour: '오전 10시',
    meeting: '오전 10시 – 11시',
    now: '오전 10:05',
  },
];

for (const clock of CLOCKS) {
  test.describe(`the week's 12-hour clock in ${clock.locale}`, () => {
    test.use({ locale: clock.locale });

    // Class web-cal-interface-language: when this fails, the grid's hours,
    // an event's time or the current time read English "10am" beside dates
    // and words in the interface language.
    test('hours, an event and the current time read the language', async ({
      page,
    }) => {
      // Wednesday 2 January 2030, 10:05 in New York.
      await page.clock.setFixedTime(new Date('2030-01-02T15:05:00Z'));
      await answerCalendar(page, { events: [standup()] });
      await openFixture(page, '/grid.html?view=week&surface=page');

      await expect(
        page.locator(
          '.fc-timegrid-slot-label[data-time="10:00:00"] .fc-timegrid-slot-label-cushion'
        )
      ).toHaveText(clock.hour);
      await expect(
        page
          .locator('.fc-timegrid-event', { hasText: 'Standup' })
          .locator('.calendar-event-time')
      ).toHaveText(clock.meeting);

      await page.locator('.fc-timegrid-now-indicator-line').hover();
      const time = page.locator('.calendar-now-time');
      await expect(time).toHaveText(clock.now);
      const pill = page.locator('.calendar-now-axis-indicator');
      await pill.evaluate((element) =>
        Promise.all(
          element.getAnimations().map((animation) => animation.finished)
        )
      );
      expect((await pill.boundingBox())!.width).toBeGreaterThanOrEqual(
        (await time.boundingBox())!.width
      );
    });
  });
}
