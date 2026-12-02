import { expect, type Page, test } from '@playwright/test';

const PAGE = '/src/features/command/views/browser-test/searching-line.html';

const listHeight = (page: Page) =>
  page
    .getByRole('listbox')
    .evaluate((list) => list.getBoundingClientRect().height);

/** Starts a search that runs past the line's 300 ms delay and answers
 * `answerAfter` ms after the line appears; resolves with when it appeared. */
const searchAnsweringAfterTheLine = (page: Page, answerAfter: number) =>
  page.evaluate(
    (wait) =>
      new Promise<number>((resolve) => {
        const observer = new MutationObserver(() => {
          if (!document.querySelector('[role="listbox"] p[role="status"]'))
            return;
          observer.disconnect();
          setTimeout(() => window.setSearching(false), wait);
          resolve(performance.now());
        });
        observer.observe(document.body, { childList: true, subtree: true });
        window.setSearching(true);
      }),
    answerAfter
  );

test('an answer landing while the line fades in fades it back out instead of holding it', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(PAGE);
  await expect(page.getByRole('option')).toHaveCount(3);
  const rowsHeight = await listHeight(page);

  const shownAt = await searchAnsweringAfterTheLine(page, 40);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  // Held, the line would stay 500 ms from when it appeared.
  expect(frames.at(-1)!.at - shownAt).toBeLessThan(300);
  expect(Math.max(...frames.map((frame) => frame.opacity))).toBeLessThan(0.9);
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
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(PAGE);
  await expect(page.getByRole('option')).toHaveCount(3);

  const shownAt = await searchAnsweringAfterTheLine(page, 0);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  // Its fade had not started: reversed, it would have played back from fully
  // shown.
  const frames = await page.evaluate(() => window.lineFrames);
  expect(frames.every((frame) => frame.opacity < 0.1)).toBe(true);
  expect(frames.every((frame) => frame.at - shownAt < 100)).toBe(true);
  expect(errors).toEqual([]);
});

test('a slow search fades the line in fully and keeps it at least half a second', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(PAGE);
  await expect(page.getByRole('option')).toHaveCount(3);

  const shownAt = await searchAnsweringAfterTheLine(page, 250);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  expect(Math.max(...frames.map((frame) => frame.opacity))).toBe(1);
  expect(frames.at(-1)!.at - shownAt).toBeGreaterThan(450);
  expect(errors).toEqual([]);
});
