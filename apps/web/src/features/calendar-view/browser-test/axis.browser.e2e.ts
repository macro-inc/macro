import { expect, type Page, test } from '@playwright/test';

test.use({ timezoneId: 'America/New_York' });
test.skip(
  ({ isMobile }) => !isMobile,
  'Only the phone time grid has the fixed hour gutter'
);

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
  await page.goto(`/axis.html?view=${view}`);
  const axis = page.locator('[data-calendar-hour-axis]');
  await expect(axis.getByText(label, { exact: true })).toBeVisible();
  return axis;
}

/** Hour labels a person can see whose text touches the current time's text. */
const hoursUnderNow = (page: Page, now: string) =>
  page.evaluate((now) => {
    const axis = document.querySelector('[data-calendar-hour-axis]');
    const texts = [...(axis?.querySelectorAll('div') ?? [])].filter(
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
