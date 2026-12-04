import { expect, type Page, test } from '@playwright/test';
import { answerCalendar, organizedEvent } from './calendar-routes';
import { openFixture } from './serve-from-node';

// One hour on Wednesday 2 January 2030 in every zone below.
const standup = () =>
  organizedEvent({
    id: 'event-standup',
    title: 'Standup',
    startsAt: '2030-01-02T13:00:00Z',
    endsAt: '2030-01-02T14:00:00Z',
  });

async function headerCells(page: Page) {
  return page.evaluate(() => {
    const weekday = new Intl.DateTimeFormat(navigator.language, {
      weekday: 'short',
      timeZone: 'UTC',
    });
    const dayOf = (iso: string) => {
      const [year, month, day] = iso.split('-').map(Number);
      return new Date(Date.UTC(year, month - 1, day));
    };
    const firstWeek = [
      ...document.querySelectorAll<HTMLElement>(
        '.fc-daygrid-body tr:first-child .fc-daygrid-day[data-date]'
      ),
    ].map((cell) => cell.dataset.date ?? '');
    return [
      ...document.querySelectorAll<HTMLElement>('.fc-col-header-cell'),
    ].map((cell, index) => {
      const date = cell.dataset.date ?? firstWeek[index] ?? '';
      const label = (
        cell.querySelector('.calendar-day-header-weekday') ?? cell
      ).textContent?.trim();
      return { date, label, expected: weekday.format(dayOf(date)) };
    });
  });
}

// Class web-cal-weekday-headers: when this fails, a column's weekday name is
// not the weekday of the days under it (west of UTC the month read "Sat" over
// Sundays), or the first column ignores the week-start setting.
for (const timezoneId of ['America/New_York', 'Asia/Tokyo'] as const) {
  for (const locale of ['en-US', 'de-DE'] as const) {
    test.describe(`weekday headers in ${timezoneId}, ${locale}`, () => {
      test.use({ timezoneId, locale });
      for (const weekStartsOn of [0, 1] as const) {
        for (const view of locale === 'en-US'
          ? (['month', 'week', 'day', 'threeDay'] as const)
          : (['month'] as const)) {
          test(`${view}, week starting ${weekStartsOn ? 'Monday' : 'Sunday'}`, async ({
            page,
          }) => {
            await page.clock.setFixedTime(new Date('2030-01-02T15:00:00Z'));
            await answerCalendar(page, { events: [standup()] });
            await openFixture(
              page,
              `/grid.html?surface=page&view=${view}&weekStartsOn=${weekStartsOn}`
            );
            await expect(page.locator('.fc-event').first()).toBeVisible();

            const cells = await headerCells(page);
            expect(cells.length).toBeGreaterThan(0);
            for (const cell of cells)
              expect(cell.label, cell.date).toBe(cell.expected);
            if (view === 'month' || view === 'week')
              await expect(
                page.locator('.fc-col-header-cell').first()
              ).toHaveClass(weekStartsOn ? /fc-day-mon/ : /fc-day-sun/);
          });
        }
      }
    });
  }
}
