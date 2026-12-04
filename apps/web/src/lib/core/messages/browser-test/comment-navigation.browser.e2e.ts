import { expect, type Page, test } from '@playwright/test';

declare global {
  interface Window {
    openLink: () => void;
    resolveLink: () => void;
  }
}

/** The linked comment's top, measured from the viewport's top edge. */
const commentTop = (page: Page) =>
  page.evaluate(() => {
    const viewport = document.querySelector('#viewport')!;
    const target = document.querySelector('[data-message-id="target"]')!;
    return (
      target.getBoundingClientRect().top - viewport.getBoundingClientRect().top
    );
  });

/** Grows the document body above the comment, as an image loading does. */
const growBody = (page: Page) =>
  page.evaluate(async () => {
    document.querySelector<HTMLElement>('#body')!.style.height = '2700px';
    // Resize observers run before the frame after the reflow is painted.
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
  });

test.beforeEach(async ({ page }) => {
  await page.goto('/');
  // WebKit has no CSS scroll anchoring: nothing but the app keeps the comment
  // in place as the body above it reflows.
  await page
    .locator('#viewport')
    .evaluate((viewport) =>
      viewport.style.setProperty('overflow-anchor', 'none')
    );
});

test('jumps straight to the linked comment', async ({ page }) => {
  const landed = await page.evaluate(() => {
    document.querySelector<HTMLElement>('#navigate')!.click();
    const viewport = document
      .querySelector('#viewport')!
      .getBoundingClientRect();
    const target = document
      .querySelector('[data-message-id="target"]')!
      .getBoundingClientRect();
    return target.top >= viewport.top && target.bottom <= viewport.bottom;
  });
  expect(landed).toBe(true);
});

test('keeps the comment in place while the body above it settles', async ({
  page,
}) => {
  const { landedAt, settledAt } = await page.evaluate(async () => {
    const viewport = document.querySelector('#viewport')!;
    const target = document.querySelector('[data-message-id="target"]')!;
    const top = () =>
      target.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
    document.querySelector<HTMLElement>('#navigate')!.click();
    const landedAt = top();
    // An image in the body above loads just after the jump.
    document.querySelector<HTMLElement>('#body')!.style.height = '2700px';
    // Resize observers run before the frame after the reflow is painted.
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    return { landedAt, settledAt: top() };
  });
  expect(landedAt).toBeGreaterThan(0);
  expect(landedAt).toBeLessThan(400);
  expect(Math.abs(settledAt - landedAt)).toBeLessThanOrEqual(1);
});

test('lets the reader scroll away from the comment while it is held', async ({
  page,
}) => {
  await page.getByRole('button', { name: 'Open comment' }).click();
  const target = page.locator('[data-message-id="target"]');
  await expect(target).toBeInViewport({ ratio: 1 });

  await page.locator('#viewport').hover();
  await page.mouse.wheel(0, -1500);
  await expect(target).not.toBeInViewport();
  const scrolledTo = await page
    .locator('#viewport')
    .evaluate((viewport) => viewport.scrollTop);

  await growBody(page);
  expect(
    await page.locator('#viewport').evaluate((viewport) => viewport.scrollTop)
  ).toBe(scrolledTo);
  await expect(target).not.toBeInViewport();

  // A later link to the same comment still lands on it.
  await page.getByRole('button', { name: 'Open comment' }).click();
  await expect(target).toBeInViewport({ ratio: 1 });
});

test('leaves a comment that is already on screen where it is', async ({
  page,
}) => {
  await page.locator('#viewport').evaluate((viewport) => {
    viewport.scrollTop = 2400 - 250;
  });
  const before = await commentTop(page);
  await expect(page.locator('[data-message-id="target"]')).toBeInViewport({
    ratio: 1,
  });

  const tops = await page.evaluate(async () => {
    const viewport = document.querySelector('#viewport')!;
    const target = document.querySelector('[data-message-id="target"]')!;
    document.querySelector<HTMLElement>('#navigate')!.click();
    const seen: number[] = [];
    for (let frame = 0; frame < 20; frame++) {
      await new Promise(requestAnimationFrame);
      seen.push(
        target.getBoundingClientRect().top -
          viewport.getBoundingClientRect().top
      );
    }
    return seen;
  });
  expect(new Set(tops)).toEqual(new Set([before]));
});

test('leaves a reader who scrolls after a link opens, before its comment is found', async ({
  page,
}) => {
  const viewport = page.locator('#viewport');
  const target = page.locator('[data-message-id="target"]');
  await page.evaluate(() => window.openLink());
  await viewport.hover();
  await page.mouse.wheel(0, 300);
  await expect
    .poll(() => viewport.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(0);
  const scrolledTo = await viewport.evaluate((element) => element.scrollTop);

  await page.evaluate(async () => {
    window.resolveLink();
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
  });
  expect(await viewport.evaluate((element) => element.scrollTop)).toBe(
    scrolledTo
  );
  await expect(target).not.toBeInViewport();

  // The next link the reader follows lands again.
  await page.evaluate(() => {
    window.openLink();
    window.resolveLink();
  });
  await expect(target).toBeInViewport({ ratio: 1 });
});
