import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/features/channels-view/components/rail/next/browser-test/section-rows.html';

// The rows each section lists before its own: the row in view and the
// virtualizer's overscan below it.
const ROWS_BELOW_THE_FOLD = 7;
const ROW_HEIGHT = 34;

async function frames(page: Page, count: number) {
  await page.evaluate(
    (total) =>
      new Promise<void>((resolve) => {
        let seen = 0;
        const next = () => {
          seen += 1;
          if (seen >= total) resolve();
          else requestAnimationFrame(next);
        };
        requestAnimationFrame(next);
      }),
    count
  );
}

async function openSidebar(page: Page) {
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Open sidebar' }).click();
  await expect(page.locator('[data-row="team-0"]')).toBeVisible({
    timeout: 30_000,
  });
  // Sections measure and place themselves over the next frames.
  await frames(page, 30);
  return page.evaluate(() => window.readSectionRows());
}

const inSection = (rows: string[], section: string) =>
  rows.filter((row) => row.startsWith(`${section}-`));

test('opening the sidebar creates only the rows each section shows', async ({
  page,
}) => {
  const { created, mounted } = await openSidebar(page);

  // A row created and dropped again means a section listed rows as if it sat
  // somewhere it doesn't, which on a big account is most of the open's work.
  expect([...created].sort()).toEqual([...mounted].sort());
  expect(inSection(mounted, 'channels').length).toBeLessThanOrEqual(
    ROWS_BELOW_THE_FOLD
  );
  expect(inSection(mounted, 'dms').length).toBeLessThanOrEqual(
    ROWS_BELOW_THE_FOLD
  );
});

test('a section scrolled into view lists the rows in view and its overscan', async ({
  page,
}) => {
  await openSidebar(page);

  // Half a row into the channels section's sixteenth row, so no row sits on
  // the edge of the view.
  await page.getByTestId('sidebar').evaluate(
    (sidebar, { rowHeight }) => {
      const rows = sidebar.querySelector('[data-section-rows="channels"]');
      if (!rows) return;
      sidebar.scrollTop +=
        rows.getBoundingClientRect().top -
        sidebar.getBoundingClientRect().top +
        15.5 * rowHeight;
    },
    { rowHeight: ROW_HEIGHT }
  );
  await frames(page, 10);

  // The rows mounted follow from where the section starts in the sidebar's
  // scroll content: a start read from anywhere else moves them off the view.
  // Each is drawn in its own slot under the section's heading.
  const { inView, mounted, misplaced, overscan } = await page.evaluate(() =>
    window.readSectionRange('channels')
  );
  expect(misplaced).toEqual([]);
  expect(inView[0]).toBe(15);
  const first = Math.max(0, inView[0] - overscan);
  const last = Math.min(39, inView[inView.length - 1] + overscan);
  expect(mounted).toEqual(
    Array.from({ length: last - first + 1 }, (_, index) => first + index)
  );
});
