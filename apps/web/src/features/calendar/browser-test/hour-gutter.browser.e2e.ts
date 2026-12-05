import { expect, test } from '@playwright/test';

// The all-day row's label is hidden, so a long translation of it ("Toute la
// journée") must not widen the hour gutter and narrow every day beside it.
const ALL_DAY = {
  'en-US': 'All day',
  'de-DE': 'Ganztägig',
  'fr-FR': 'Toute la journée',
} as const;

for (const [locale, allDay] of Object.entries(ALL_DAY)) {
  test.describe(`a week in ${locale}`, () => {
    test.use({ locale });

    test('fits the hour gutter to its hour labels', async ({ page }) => {
      await page.goto('/grid.html?view=week');
      await expect(page.locator('.fc-timegrid-axis-cushion').last()).toHaveText(
        allDay
      );
      await expect
        .poll(() =>
          page.evaluate(() => {
            const width = (element: Element | null) =>
              element?.getBoundingClientRect().width ?? 0;
            const gutter = width(
              document.querySelector('td.fc-timegrid-slot-label')
            );
            const hours = Math.max(
              ...[
                ...document.querySelectorAll(
                  '.fc-timegrid-slot-label .fc-scrollgrid-shrink-cushion'
                ),
              ].map(width)
            );
            return Math.round(gutter - hours);
          })
        )
        .toBe(0);
    });
  });
}
