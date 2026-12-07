import { expect, type Page, test } from '@playwright/test';
import {
  openFixture,
  serveFromNode,
} from '../../calendar/browser-test/serve-from-node';

test.use({ timezoneId: 'America/New_York' });
test.skip(
  ({ isMobile }) => !isMobile,
  'Only the phone time grid has the fixed hour gutter'
);
test.beforeEach(({ page }) => serveFromNode(page));

const VIEWS = ['day', '3days', 'week'] as const;

// Times around 10am, New York time, and how the gutter writes each.
const NEAR_TEN = [
  ['09:55', '9:55'],
  ['10:00', '10'],
  ['10:05', '10:05'],
  ['10:12', '10:12'],
] as const;

async function openAt(page: Page, view: string, time: string, label: string) {
  await page.clock.setFixedTime(new Date(`2030-01-02T${time}:00-05:00`));
  await openFixture(page, `/axis.html?view=${view}`);
  const axis = page.locator('[data-calendar-hour-axis]');
  await expect(axis.getByText(label, { exact: true })).toBeVisible();
  return axis;
}

/** Hour labels a person can see whose text touches the current time's text. */
const hoursUnderNow = (page: Page, now: string) =>
  page.evaluate((now) => {
    const axis = document.querySelector('[data-calendar-hour-axis]');
    const texts = [...(axis?.querySelectorAll('div, span') ?? [])].filter(
      (element) => element.childElementCount === 0 && element.textContent
    );
    const box = (element: Element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      return range.getBoundingClientRect();
    };
    const clock = texts.find((element) => element.textContent === now);
    if (!clock) return ['no current time'];
    const time = box(clock);
    return texts
      .filter(
        (element) =>
          element !== clock &&
          getComputedStyle(element).visibility === 'visible'
      )
      .filter((element) => {
        const hour = box(element);
        return hour.top < time.bottom && time.top < hour.bottom;
      })
      .map((element) => element.textContent);
  }, now);

test.describe('the phone hour gutter at the current time', () => {
  for (const view of VIEWS) {
    test(`${view}: an hour label the current time would overlap gives way to it`, async ({
      page,
    }) => {
      for (const [time, label] of NEAR_TEN) {
        await openAt(page, view, time, label);
        expect(await hoursUnderNow(page, label), time).toEqual([]);
      }
      const axis = await openAt(page, view, '10:05', '10:05');
      await expect(axis.getByText('10am', { exact: true })).toBeHidden();
      await expect(axis.getByText('11am', { exact: true })).toBeVisible();

      await openAt(page, view, '10:30', '10:30');
      const ten = axis.getByText('10am', { exact: true });
      await expect(ten).toBeVisible();
      // As on the calendar page, an hour label sits across its hour's line.
      const label = (await ten.boundingBox())!;
      const line = (await page
        .locator('.fc-timegrid-slot-lane[data-time="10:00:00"]')
        .boundingBox())!;
      expect(label.y).toBeLessThan(line.y);
      expect(label.y + label.height).toBeGreaterThan(line.y);
      await expect(axis.getByText('11am', { exact: true })).toBeVisible();
    });
  }
});

// The width of the localized labels depends on the browser's fallback fonts.
const GUTTERS = [
  { locale: 'en-US', hour: '10am' },
  { locale: 'ja-JP', hour: '午前10時' },
  { locale: 'ko-KR', hour: '오전 10시' },
] as const;

for (const gutter of GUTTERS) {
  test.describe(`the phone hour gutter in ${gutter.locale}`, () => {
    test.use({ locale: gutter.locale });

    // Class web-cal-interface-language: when this fails, a phone's hour
    // labels in the interface language break over two lines or run off the
    // screen's edge, or the day columns slide under the gutter.
    test('fits every hour label on one line, the days beside it', async ({
      page,
    }) => {
      const axis = await openAt(page, 'week', '10:30', '10:30');
      await expect(axis.getByText(gutter.hour, { exact: true })).toBeVisible();
      const fit = await page.evaluate(async () => {
        await document.fonts.ready;
        const axis = document.querySelector('[data-calendar-hour-axis]')!;
        const box = axis.getBoundingClientRect();
        const gap = Number.parseFloat(
          getComputedStyle(axis).getPropertyValue('--calendar-phone-axis-gap')
        );
        const labels = [...axis.querySelectorAll('[data-axis-label]')].map(
          (label) => ({
            lines: new Set(
              [...label.getClientRects()].map((rect) => Math.round(rect.top))
            ).size,
            left: label.getBoundingClientRect().left,
            right: label.getBoundingClientRect().right,
          })
        );
        const firstDay = document
          .querySelector('.fc-timegrid-axis + .fc-timegrid-col')!
          .getBoundingClientRect();
        return {
          width: Math.round(box.width),
          wrapped: labels.filter((label) => label.lines > 1).length,
          tightestLeft: Math.min(
            ...labels.map((label) => label.left - box.left)
          ),
          widestRight: Math.max(...labels.map((label) => label.right)),
          gutterRight: box.right,
          gap,
          dayStart: Math.round(firstDay.left),
        };
      });
      expect(fit.wrapped).toBe(0);
      expect(fit.tightestLeft).toBeGreaterThanOrEqual(fit.gap - 1);
      expect(fit.widestRight).toBeLessThanOrEqual(
        fit.gutterRight - fit.gap + 1
      );
      expect(fit.dayStart).toBe(fit.width);
      expect(fit.width).toBeGreaterThanOrEqual(46);
      if (gutter.locale === 'en-US') expect(fit.width).toBe(46);
    });
  });
}
