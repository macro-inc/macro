import { expect, type Page, test } from '@playwright/test';

const PAGE = '/src/features/command/views/browser-test/searching-line.html';

const listHeight = (page: Page) =>
  page
    .getByRole('listbox')
    .evaluate((list) => list.getBoundingClientRect().height);

/** Starts a search that runs past the line's 300 ms delay and answers
 * `answerAfter` ms after the line appears. `busyTasks` 20 ms tasks queued just
 * before the answer keep the thread busy, with frames between them, so
 * whatever the answer schedules runs late. `busyFirst` ms of work right as the
 * line appears hold off the frame its fade starts on. Resolves with when the
 * line appeared, how many animations it had by then, and when the answer's
 * scheduled work had run. */
const searchAnsweringAfterTheLine = (
  page: Page,
  answerAfter: number,
  busyTasks = 0,
  busyFirst = 0
) =>
  page.evaluate(
    ([wait, tasks, first]) =>
      new Promise<{ shownAt: number; animations: number; settledAt: number }>(
        (resolve) => {
          const observer = new MutationObserver(() => {
            const line = document.querySelector(
              '[role="listbox"] p[role="status"]'
            );
            if (!line) return;
            observer.disconnect();
            const shownAt = performance.now();
            const animations = line.getAnimations().length;
            while (performance.now() < shownAt + first) {
              // Busy before the line's first frame.
            }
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
                () =>
                  resolve({
                    shownAt,
                    animations,
                    settledAt: performance.now(),
                  }),
                0
              );
            }, wait);
          });
          observer.observe(document.body, { childList: true, subtree: true });
          window.setSearching(true);
        }
      ),
    [answerAfter, busyTasks, busyFirst] as const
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

test('a busy thread after the answer never lets the line fade in fully', async ({
  page,
}) => {
  const errors = collectErrors(page);

  // The answer lands inside the fade and the thread then stays busy past the
  // fade's end; the line fades back from where it was when the answer landed.
  await searchAnsweringAfterTheLine(page, 100, 10);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  expect(Math.max(...frames.map((frame) => frame.opacity))).toBeLessThan(0.9);
  expect(errors).toEqual([]);
});

test('a late first frame never lets the line fade in after the answer', async ({
  page,
}) => {
  const errors = collectErrors(page);

  // The thread stays busy past the fade's length as the line appears, so the
  // fade has barely started, if at all, when the answer lands right after.
  const { shownAt, animations } = await searchAnsweringAfterTheLine(
    page,
    0,
    0,
    200
  );
  // The fade had been started before the busy work, as in the app.
  expect(animations).toBe(1);
  await expect(page.getByText('Searching…')).toHaveCount(0);

  const frames = await page.evaluate(() => window.lineFrames);
  expect(frames.every((frame) => frame.opacity < 0.3)).toBe(true);
  expect(frames.every((frame) => frame.at - shownAt < 350)).toBe(true);
  expect(errors).toEqual([]);
});

test('a slow first frame never lets the line fade in after the answer', async ({
  page,
}) => {
  const errors = collectErrors(page);

  // The line's first frame does 200 ms of work before it paints and the fade
  // starts, as right after a return to the tab; the answer lands just after
  // that frame.
  const shownAt = await page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        const observer = new MutationObserver(() => {
          if (!document.querySelector('[role="listbox"] p[role="status"]'))
            return;
          observer.disconnect();
          const shownAt = performance.now();
          requestAnimationFrame(() => {
            const until = performance.now() + 200;
            while (performance.now() < until) {
              // Busy inside the frame.
            }
            setTimeout(() => {
              window.setSearching(false);
              resolve(shownAt);
            }, 0);
          });
        });
        observer.observe(document.body, { childList: true, subtree: true });
        window.setSearching(true);
      })
  );
  await expect(page.getByText('Searching…')).toHaveCount(0);

  // Held, it would fade in after the answer and stay half a second.
  const frames = await page.evaluate(() => window.lineFrames);
  expect(frames.every((frame) => frame.at - shownAt < 400)).toBe(true);
  expect(errors).toEqual([]);
});

test('a line whose fade ran on screen holds, though a busy thread had not seen it start', async ({
  page,
}) => {
  const errors = collectErrors(page);

  // The fade's first frame runs, then a long task, at whose end the answer
  // lands. The fade plays on the compositor meanwhile, while the main thread
  // still reports it not started.
  const shownAt = await page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        const observer = new MutationObserver(() => {
          if (!document.querySelector('[role="listbox"] p[role="status"]'))
            return;
          observer.disconnect();
          const shownAt = performance.now();
          requestAnimationFrame(() =>
            setTimeout(() => {
              const until = performance.now() + 300;
              while (performance.now() < until) {
                // Busy, as while the answer is processed.
              }
              window.setSearching(false);
              resolve(shownAt);
            }, 0)
          );
        });
        observer.observe(document.body, { childList: true, subtree: true });
        window.setSearching(true);
      })
  );
  await expect(page.getByText('Searching…')).toHaveCount(0);

  // Held, it stays half a second from when it appeared.
  const frames = await page.evaluate(() => window.lineFrames);
  expect(frames.at(-1)!.at - shownAt).toBeGreaterThan(450);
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
