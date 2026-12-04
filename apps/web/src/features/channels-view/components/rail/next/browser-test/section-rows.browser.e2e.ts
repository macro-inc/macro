import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/features/channels-view/components/rail/next/browser-test/section-rows.html';

// The rows each section lists before its own: the row in view and the
// virtualizer's overscan below it.
const ROWS_BELOW_THE_FOLD = 7;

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

test('a section scrolled into view lists the rows in view', async ({
  page,
}) => {
  await openSidebar(page);

  await page.getByTestId('sidebar').evaluate((sidebar) => {
    const section = sidebar.querySelector('[data-section="channels"]');
    if (!section) return;
    sidebar.scrollTop +=
      section.getBoundingClientRect().top - sidebar.getBoundingClientRect().top;
  });
  await frames(page, 10);

  await expect(page.locator('[data-row="channels-0"]')).toBeInViewport();
  await expect(page.locator('[data-row="channels-12"]')).toBeInViewport();
});
