import { expect, type Page, test } from '@playwright/test';

const PAGE = '/src/features/command/views/browser-test/searching-line.html';

const listHeight = (page: Page) =>
  page
    .getByRole('listbox')
    .evaluate((list) => list.getBoundingClientRect().height);

/** Starts a search that runs past the line's 300 ms delay and answers
 * `answerAfter` ms after the line appears. `busyTasks` 20 ms tasks queued just
 * before the answer keep the thread busy, with frames between them, so
 * whatever the answer schedules runs late. Resolves with when the line
 * appeared and when the answer's scheduled work had run. */
const searchAnsweringAfterTheLine = (
  page: Page,
  answerAfter: number,
  busyTasks = 0
) =>
  page.evaluate(
    ([wait, tasks]) =>
      new Promise<{ shownAt: number; settledAt: number }>((resolve) => {
        const observer = new MutationObserver(() => {
          if (!document.querySelector('[role="listbox"] p[role="status"]'))
            return;
          observer.disconnect();
          const shownAt = performance.now();
          setTimeout(() => {
            for (let task = 0; task < tasks; task++)
              setTimeout(() => {
                const until = performance.now() + 20;
                while (performance.now() < until) {
                  // Busy, as right after returning to the tab.
                }
              }, 0);
            window.setSearching(false);
            setTimeout(
              () => resolve({ shownAt, settledAt: performance.now() }),
              0
            );
          }, wait);
        });
        observer.observe(document.body, { childList: true, subtree: true });
        window.setSearching(true);
      }),
    [answerAfter, busyTasks] as const
  );

const collectErrors = (page: Page) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  return errors;
};

test.beforeEach(async ({ page }) => {
  await page.goto(PAGE);
  // The first load pre-bundles the app's dependencies.
  await expect(page.getByRole('option')).toHaveCount(3, { timeout: 60_000 });
});

test('an answer landing while the line fades in fades it back out instead of holding it', async ({
  page,
}) => {
  const errors = collectErrors(page);
  const rowsHeight = await listHeight(page);

  const { shownAt, settledAt } = await searchAnsweringAfterTheLine(page, 60);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  // Held, the line would stay 500 ms from when it appeared.
  expect(frames.at(-1)!.at - shownAt).toBeLessThan(300);
  const peak = Math.max(...frames.map((frame) => frame.opacity));
  expect(peak).toBeLessThan(0.9);
  // It fades back from where it got to rather than vanishing.
  const fadingBack = frames.filter(
    (frame) => frame.at > settledAt && frame.opacity > 0 && frame.opacity < peak
  );
  expect(fadingBack.length).toBeGreaterThanOrEqual(2);
  // Its space opened with it and closes once it has faded out.
  expect(Math.max(...frames.map((frame) => frame.listHeight))).toBeGreaterThan(
    rowsHeight
  );
  await expect.poll(() => listHeight(page)).toBe(rowsHeight);
  expect(errors).toEqual([]);
});

test('an answer landing as the line appears never shows it', async ({
  page,
}) => {
  const errors = collectErrors(page);

  const { shownAt } = await searchAnsweringAfterTheLine(page, 0);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  // Its fade had not started: reversed, it would have played back from fully
  // shown.
  const frames = await page.evaluate(() => window.lineFrames);
  expect(frames.every((frame) => frame.opacity < 0.1)).toBe(true);
  expect(frames.every((frame) => frame.at - shownAt < 100)).toBe(true);
  expect(errors).toEqual([]);
});

test('a line dropped late by a busy thread still fades out', async ({
  page,
}) => {
  const errors = collectErrors(page);

  // The answer lands inside the fade, but the thread is busy until the fade
  // has finished, so the line is dropped fully shown.
  const { settledAt } = await searchAnsweringAfterTheLine(page, 100, 10);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  const fadingOut = frames.filter(
    (frame) => frame.at > settledAt && frame.opacity > 0 && frame.opacity < 1
  );
  expect(fadingOut.length).toBeGreaterThanOrEqual(2);
  expect(errors).toEqual([]);
});

test('a slow search fades the line in fully and keeps it at least half a second', async ({
  page,
}) => {
  const errors = collectErrors(page);

  const { shownAt } = await searchAnsweringAfterTheLine(page, 250);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  expect(Math.max(...frames.map((frame) => frame.opacity))).toBe(1);
  expect(frames.at(-1)!.at - shownAt).toBeGreaterThan(450);
  expect(errors).toEqual([]);
});
