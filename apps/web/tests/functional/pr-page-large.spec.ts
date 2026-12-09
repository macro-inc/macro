import { expect, type Page, test } from '@playwright/test';
import type {} from './changes-pane-large/fixture';
import type {} from './pr-page-large/fixture';

const FIXTURE = '/tests/functional/pr-page-large/index.html';
const CHANGES_PANE_FIXTURE = '/tests/functional/changes-pane-large/index.html';
const HUGE_PATH = 'src/generated/huge_table.ts';

const scroller = (page: Page) => page.locator('.pr-status-tint');

type HighlightWatch = {
  sawPlain: boolean;
  highlighted: boolean;
  longestFrame: number;
};

/**
 * Watches one diff every frame from now until its tokens appear. A worker
 * paints the rows as plain text first; the main thread paints them highlighted
 * in one go, in a frame that lasts as long as the highlight.
 */
async function watchHighlight(
  page: Page,
  target: { path: string } | { excerpt: string }
) {
  await page.evaluate((target) => {
    const state = { sawPlain: false, highlighted: false, longestFrame: 0 };
    Object.assign(window, { highlightWatch: state });
    const host = () =>
      'path' in target
        ? document.querySelector(`[data-path="${target.path}"] diffs-container`)
        : [...document.querySelectorAll('[data-pager-swipe-ignore]')]
            .find((node) => node.textContent?.includes(target.excerpt))
            ?.querySelector('diffs-container');
    let last = performance.now();
    const tick = (now: number) => {
      state.longestFrame = Math.max(state.longestFrame, now - last);
      last = now;
      const root = host()?.shadowRoot;
      if (root?.querySelector('[data-line]')) {
        if (root.querySelector('[data-line] span[style*="--diffs"]'))
          state.highlighted = true;
        else state.sawPlain = true;
      }
      if (!state.highlighted) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, target);
}

async function highlightWatched(page: Page) {
  await expect
    .poll(
      () =>
        page.evaluate(
          () =>
            (window as unknown as { highlightWatch: HighlightWatch })
              .highlightWatch.highlighted
        ),
      { timeout: 30_000 }
    )
    .toBe(true);
  return page.evaluate(
    () =>
      (window as unknown as { highlightWatch: HighlightWatch }).highlightWatch
  );
}

/** Scrolls the page scroller to its end a step per frame, as a person would. */
async function scrollToEnd(page: Page) {
  await scroller(page).evaluate(
    (element) =>
      new Promise<void>((resolve) => {
        const tick = () => {
          element.scrollTop += 600;
          const atEnd =
            element.scrollTop + element.clientHeight >=
            element.scrollHeight - 2;
          if (atEnd) resolve();
          else requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      })
  );
}

async function openFixture(page: Page) {
  await page.goto(FIXTURE);
  await expect(
    page.getByText('Review summary 1.', { exact: true })
  ).toBeVisible({ timeout: 30_000 });
}

/** Picks a segment of a segmented control by its visible label. */
async function pick(page: Page, group: string, label: string) {
  await page
    .getByRole('radiogroup')
    .filter({ hasText: group })
    .getByText(label, { exact: true })
    .click();
}

async function openChanges(page: Page) {
  await pick(page, 'Overview', 'Changes');
  await expect(page.locator('[data-path]').first()).toBeVisible({
    timeout: 30_000,
  });
}

test.describe('large pull request', () => {
  test('renders only the discussion entries near the viewport', async ({
    page,
  }) => {
    await openFixture(page);
    const rows = page.locator('[data-timeline-key]');
    expect(await rows.count()).toBeLessThan(60);
    await scrollToEnd(page);
    await expect(
      page.getByText('Discussion comment 200 about the generated files.')
    ).toBeVisible();
    expect(await rows.count()).toBeLessThan(60);
  });

  test('keeps a reply being written when its entry scrolls far away', async ({
    page,
  }) => {
    await openFixture(page);
    await page.getByRole('button', { name: 'Reply' }).first().click();
    const composer = page.getByRole('textbox', { name: 'Reply' });
    await composer.fill('Draft that must survive');
    await scrollToEnd(page);
    await scroller(page).evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(composer).toHaveValue('Draft that must survive');
  });

  test('keeps the Changes DOM bounded and the page length stable', async ({
    page,
  }) => {
    await openFixture(page);
    await openChanges(page);
    await expect(page.locator('[data-path]')).toHaveCount(500);
    await scrollToEnd(page);
    await expect
      .poll(() => page.locator('[data-path] diffs-container').count())
      .toBeLessThan(25);
    // A released body leaves its measured height, so scrolling back up does
    // not move the cards above the viewport.
    const before = await scroller(page).evaluate(
      (element) => element.scrollHeight
    );
    await scroller(page).evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(
      page.locator('[data-path] diffs-container').first()
    ).toBeVisible();
    const after = await scroller(page).evaluate(
      (element) => element.scrollHeight
    );
    expect(Math.abs(after - before)).toBeLessThan(before * 0.02);
  });

  test('keeps an inline reply being written after scrolling far away', async ({
    page,
  }) => {
    await openFixture(page);
    await openChanges(page);
    const first = page.locator('[data-path]').first();
    await first.getByRole('button', { name: 'Reply' }).first().click();
    const composer = first.getByRole('textbox', { name: 'Reply' });
    await composer.fill('Inline draft that must survive');
    await scrollToEnd(page);
    await scroller(page).evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(composer).toHaveValue('Inline draft that must survive');
  });

  test('jumps from the file tree to a file not rendered yet', async ({
    page,
  }) => {
    await openFixture(page);
    await openChanges(page);
    await page
      .getByRole('group', { name: 'Files' })
      .getByRole('button', { name: /^generated_498\.ts/ })
      .click();
    const card = page.locator('[data-path$="/generated_498.ts"]');
    await expect(card.locator('diffs-container')).toBeAttached();
    await expect(card).toBeInViewport();
  });

  test('reveals a line deep in a windowed file from a code link', async ({
    page,
  }) => {
    // Agent sessions open code links at a line; the pull request page opens
    // files only. Both share the stack and its line windowing.
    await page.goto(CHANGES_PANE_FIXTURE);
    await expect
      .poll(() => page.evaluate(() => !!window.changesPane))
      .toBe(true);
    await page.evaluate((path) => {
      window.changesPane?.layout.open();
      window.changesPane?.review.activate(path, {
        path,
        lineNumber: 4_800,
        endLineNumber: 4_800,
        side: 'additions',
      });
    }, HUGE_PATH);
    const card = page.locator(`[data-path="${HUGE_PATH}"]`);
    await expect(card.locator('[data-line="4800"]').first()).toBeInViewport({
      timeout: 20_000,
    });
    // Pierre renders only rows near the viewport of the 5,000-line file.
    expect(await card.locator('[data-line]').count()).toBeLessThan(1_000);
  });

  test('aligns the empty checks state with its section heading', async ({
    page,
  }) => {
    await page.goto(`${FIXTURE}?view=details-no-checks`);
    const heading = page.getByText('Checks', { exact: true });
    const empty = page.getByText('No checks', { exact: true });
    await expect(empty).toBeVisible({ timeout: 30_000 });
    const headingBox = await heading.boundingBox();
    const emptyBox = await empty.boundingBox();
    expect(emptyBox?.x).toBeCloseTo(headingBox?.x ?? Number.NaN, 0);
  });

  test('keeps collapse state and the split view across far scrolls', async ({
    page,
  }) => {
    await openFixture(page);
    await openChanges(page);
    const first = page.locator('[data-path]').first();
    await first.locator('header [aria-expanded="true"]').first().click();
    await expect(first.locator('header [aria-expanded="false"]')).toHaveCount(
      1
    );
    await pick(page, 'Unified', 'Split');
    await scrollToEnd(page);
    await scroller(page).evaluate((element) => {
      element.scrollTop = 0;
    });
    await expect(first.locator('header [aria-expanded="false"]')).toHaveCount(
      1
    );
    const second = page.locator('[data-path]').nth(1);
    await expect(second.locator('diffs-container')).toBeAttached();
    await expect
      .poll(() =>
        second
          .locator('diffs-container')
          .evaluate(
            (element) =>
              element.shadowRoot?.querySelector('[data-diff-type="split"]') !==
              null
          )
      )
      .toBe(true);
  });

  test('highlights a long excerpt in a worker without blocking the page', async ({
    page,
  }) => {
    await openFixture(page);
    // Opening Changes loads the diffs the discussion's excerpts crop.
    await openChanges(page);
    await pick(page, 'Changes', 'Overview');
    // The first thread on the long hunk: the others share its crop, so they
    // may paint from the pool's cache.
    const label = `${HUGE_PATH}:1200`;
    await watchHighlight(page, { excerpt: label });
    await scroller(page).evaluate(
      (element, label) =>
        new Promise<void>((resolve) => {
          const tick = () => {
            const found = [
              ...document.querySelectorAll('[data-pager-swipe-ignore]'),
            ].find((node) => node.textContent?.includes(label));
            if (found) {
              found.scrollIntoView({ block: 'center' });
              resolve();
            } else {
              element.scrollTop += 600;
              requestAnimationFrame(tick);
            }
          };
          requestAnimationFrame(tick);
        }),
      label
    );
    const watch = await highlightWatched(page);
    expect(watch.sawPlain).toBe(true);
    // On the main thread one such excerpt was a multi-second frame.
    expect(watch.longestFrame).toBeLessThan(1_500);
  });

  test('highlights a long file in Changes in a worker without freezing', async ({
    page,
  }) => {
    // Wide enough for the file tree to sit beside the stack.
    await page.setViewportSize({ width: 1440, height: 900 });
    await openFixture(page);
    await openChanges(page);
    await watchHighlight(page, { path: HUGE_PATH });
    await page
      .getByRole('group', { name: 'Files' })
      .getByRole('button', { name: /^huge_table\.ts/ })
      .click();
    const watch = await highlightWatched(page);
    expect(watch.sawPlain).toBe(true);
    // On the main thread the file's first highlight was a frame of seconds.
    expect(watch.longestFrame).toBeLessThan(1_500);
    await expect(page.locator(`[data-path="${HUGE_PATH}"]`)).toBeInViewport();
  });
});
