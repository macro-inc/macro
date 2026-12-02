import { expect, type Page, test } from '@playwright/test';

declare global {
  interface Window {
    loadedImage?: string;
    frameShifts: number[];
  }
}

/** The first message whose top is inside the scroller, with that top's offset. */
const readingAnchor = (page: Page) =>
  page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (!scroller) throw new Error('No scroller');
    const top = scroller.getBoundingClientRect().top;
    const [first] = [
      ...document.querySelectorAll<HTMLElement>('[data-message]'),
    ]
      .map((row) => ({
        id: row.dataset.message ?? '',
        offset: row.getBoundingClientRect().top - top,
      }))
      .filter((row) => row.offset >= 0)
      .sort((a, b) => a.offset - b.offset);
    if (!first) throw new Error('No visible message');
    return first;
  });

const offsetOf = (page: Page, id: string) =>
  page.evaluate((id) => {
    const scroller = document.querySelector('[data-channel-scroll]');
    const row = document.querySelector(`[data-message="${id}"]`);
    if (!scroller || !row) return undefined;
    return (
      row.getBoundingClientRect().top - scroller.getBoundingClientRect().top
    );
  }, id);

const distanceFromBottom = (page: Page) =>
  page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (!scroller) throw new Error('No scroller');
    return scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop;
  });

const settle = async (page: Page) => {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
  await page.waitForTimeout(200);
};

/** Opening a session beside the channel narrows its pane; closing it widens it again. */
const setPaneWidth = async (page: Page, width: string) => {
  await page.evaluate((width) => window.setPaneWidth(width), width);
  await settle(page);
};

const readHistory = async (page: Page) => {
  await page.goto('/');
  await expect(page.locator('[data-message="message-199"]')).toBeVisible();
  await page.locator('[data-channel-scroll]').hover();
  for (let step = 0; step < 12; step++) {
    await page.mouse.wheel(0, -800);
    await settle(page);
  }
  await page.waitForTimeout(300);
};

const expectAnchorKept = async (
  page: Page,
  anchor: { id: string; offset: number }
) => {
  const offset = await offsetOf(page, anchor.id);
  expect(offset).toBeDefined();
  expect(Math.abs((offset ?? Infinity) - anchor.offset)).toBeLessThanOrEqual(1);
};

test('narrowing and widening the pane keeps the message being read in place', async ({
  page,
}) => {
  await readHistory(page);
  const anchor = await readingAnchor(page);

  await setPaneWidth(page, '50%');
  await expectAnchorKept(page, anchor);

  await setPaneWidth(page, '100%');
  await expectAnchorKept(page, anchor);
});

test('reopening the channel at another width keeps the message being read in place', async ({
  page,
}) => {
  await readHistory(page);
  const anchor = await readingAnchor(page);

  // Restored row sizes were measured at the old width and rewrap on mount.
  await page.evaluate(() => {
    window.setPaneWidth('50%');
    window.reopenChannel();
  });
  await settle(page);
  await expectAnchorKept(page, anchor);
});

test('reopening on a window loaded around another message keeps the message being read in place', async ({
  page,
}) => {
  await readHistory(page);
  const anchor = await readingAnchor(page);
  const index = Number(anchor.id.replace('message-', ''));

  // Back after the cached window was dropped: only the rows around the one
  // being read are loaded, so the old absolute offset means another message.
  await page.evaluate(
    (index) => window.reopenChannel({ first: index - 40, last: index + 40 }),
    index
  );
  await settle(page);
  await expect(page.locator('[data-message="message-0"]')).toHaveCount(0);
  await expectAnchorKept(page, anchor);
});

test('scrolling up after the pane narrows moves only by the scroll', async ({
  page,
}) => {
  await readHistory(page);
  await setPaneWidth(page, '50%');
  await page.locator('[data-channel-scroll]').hover();

  // Rows above were measured at the old width and rewrap as they mount.
  for (let step = 0; step < 10; step++) {
    const anchor = await readingAnchor(page);
    await page.mouse.wheel(0, -300);
    await settle(page);
    await expectAnchorKept(page, { ...anchor, offset: anchor.offset + 300 });
  }
});

test('a pane that narrows at the latest message stays at the latest message', async ({
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('[data-message="message-199"]')).toBeVisible();

  await setPaneWidth(page, '50%');
  expect(await distanceFromBottom(page)).toBeLessThanOrEqual(1);
  await expect(page.locator('[data-message="message-199"]')).toBeInViewport();
});

/**
 * Scrolls up through the list as a mouse wheel does, a few pixels a frame,
 * and on the gesture's tenth scroll event loads the image of a mounted
 * message well above the viewport. Returns how far the message being read
 * moved on screen in each frame.
 */
const scrollUpWhileImageLoads = async (page: Page, imageHeight: number) => {
  await page.evaluate((imageHeight) => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (!scroller) throw new Error('No scroller');
    const topOf = (row: Element) =>
      row.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    let scrolls = 0;
    scroller.addEventListener('scroll', function load() {
      scrolls += 1;
      if (scrolls < 10) return;
      scroller.removeEventListener('scroll', load);
      const [above] = [
        ...document.querySelectorAll<HTMLElement>('[data-message]'),
      ]
        .filter((row) => topOf(row) + row.offsetHeight < -100)
        .sort((a, b) => topOf(b) - topOf(a));
      if (!above?.dataset.message) throw new Error('No message above');
      window.loadImage(above.dataset.message, imageHeight);
      window.loadedImage = above.dataset.message;
    });
    const read =
      [...document.querySelectorAll<HTMLElement>('[data-message]')].find(
        (row) => topOf(row) >= 0
      )?.dataset.message ?? '';
    window.frameShifts = [];
    let last: number | undefined;
    const frame = () => {
      const row = document.querySelector(`[data-message="${read}"]`);
      if (!row) return;
      const top = topOf(row);
      if (last !== undefined) window.frameShifts.push(top - last);
      last = top;
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, imageHeight);
  const cdp = await page.context().newCDPSession(page);
  const box = await page.locator('[data-channel-scroll]').boundingBox();
  if (!box) throw new Error('No scroller box');
  await cdp.send('Input.synthesizeScrollGesture', {
    x: box.x + box.width / 2,
    y: box.y + box.height / 2,
    yDistance: 400,
    speed: 400,
    gestureSourceType: 'mouse',
  });
  await settle(page);
  return page.evaluate(() => ({
    loaded: window.loadedImage,
    shifts: window.frameShifts,
  }));
};

test('an image loading above the viewport while scrolling up does not move the message being read', async ({
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('[data-message="message-199"]')).toBeVisible();

  const { loaded, shifts } = await scrollUpWhileImageLoads(page, 240);

  expect(loaded).toBeDefined();
  // The whole gesture moved the message, a few pixels a frame; the image
  // is 240 tall.
  expect(shifts.reduce((total, shift) => total + shift, 0)).toBeGreaterThan(
    300
  );
  expect(Math.max(...shifts.map(Math.abs))).toBeLessThan(40);
});
