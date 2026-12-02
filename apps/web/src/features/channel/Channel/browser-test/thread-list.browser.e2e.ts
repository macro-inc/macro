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
 * message: one well above the viewport, or the one whose top is above it and
 * whose bottom is in view. Returns how far the first message that started in
 * view moved on screen in each frame.
 */
const scrollUpWhileImageLoads = async (
  page: Page,
  imageHeight: number,
  where: 'above' | 'top edge'
) => {
  await page.evaluate(
    ([imageHeight, where]) => {
      const scroller = document.querySelector('[data-channel-scroll]');
      if (!scroller) throw new Error('No scroller');
      const topOf = (row: Element) =>
        row.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
      let scrolls = 0;
      scroller.addEventListener('scroll', function load() {
        scrolls += 1;
        if (scrolls < 10) return;
        scroller.removeEventListener('scroll', load);
        const [row] = [
          ...document.querySelectorAll<HTMLElement>('[data-message]'),
        ]
          .filter((row) => {
            const bottom = topOf(row) + row.offsetHeight;
            return where === 'above'
              ? bottom < -100
              : topOf(row) < 0 && bottom > 0 && bottom < scroller.clientHeight;
          })
          .sort((a, b) => topOf(b) - topOf(a));
        if (!row?.dataset.message) throw new Error(`No message ${where}`);
        window.loadImage(row.dataset.message, imageHeight);
        window.loadedImage = row.dataset.message;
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
    },
    [imageHeight, where] as const
  );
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

for (const where of ['above', 'top edge'] as const) {
  test(`an image loading ${where === 'above' ? 'above the viewport' : 'in a message across the top edge'} while scrolling up does not move the messages below it`, async ({
    page,
  }) => {
    await page.goto('/');
    await expect(page.locator('[data-message="message-199"]')).toBeVisible();

    const { loaded, shifts } = await scrollUpWhileImageLoads(page, 240, where);

    expect(loaded).toBeDefined();
    // The whole gesture moved the message, a few pixels a frame; the image
    // is 240 tall.
    expect(shifts.reduce((total, shift) => total + shift, 0)).toBeGreaterThan(
      300
    );
    expect(Math.max(...shifts.map(Math.abs))).toBeLessThan(40);
  });
}

test('a message across the top edge that grows at rest keeps its visible part in place', async ({
  page,
}) => {
  await readHistory(page);
  // A disclosure opened, or an image loaded, in the message the reader is
  // looking at: it opens downward instead of scrolling out of view.
  const edge = await page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (!scroller) throw new Error('No scroller');
    const top = scroller.getBoundingClientRect().top;
    const row = [...document.querySelectorAll<HTMLElement>('[data-message]')]
      .map((row) => ({
        id: row.dataset.message ?? '',
        top: row.getBoundingClientRect().top - top,
        bottom: row.getBoundingClientRect().bottom - top,
      }))
      .find((row) => row.top < 0 && row.bottom > 0);
    if (!row) throw new Error('No message across the top edge');
    return row;
  });

  await page.evaluate((id) => window.loadImage(id, 240), edge.id);
  await settle(page);

  await expectAnchorKept(page, { id: edge.id, offset: edge.top });
});

/**
 * Places a 330px message holding a 20px reply 260px down across the top edge
 * of the list, then, a few events into an upward wheel gesture, acts on the
 * reply (follows a link to it, or presses it to open something) or presses
 * the next message, and grows the message by 240px below the reply in the
 * same frame. Returns how far the element acted on moved on screen in each of
 * the next frames.
 */
const actWhileScrollingUp = async (
  page: Page,
  action: 'jump' | 'press' | 'press next'
) => {
  await page.goto('/');
  await expect(page.locator('[data-message="message-199"]')).toBeVisible();
  await page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (!scroller) throw new Error('No scroller');
    scroller.scrollTop = scroller.scrollHeight - 3 * scroller.clientHeight;
  });
  await settle(page);
  await page.evaluate(() => {
    const row = [
      ...document.querySelectorAll<HTMLElement>('[data-message]'),
    ].find((row) => row.getBoundingClientRect().top > 30);
    if (!row) throw new Error('No message in view');
    row.style.position = 'relative';
    const reply = document.createElement('div');
    reply.id = 'reply';
    reply.style.cssText = 'position:absolute;top:260px;height:20px';
    row.append(reply);
    const below = document.createElement('div');
    below.id = 'below-reply';
    below.style.height = `${330 - row.offsetHeight}px`;
    row.append(below);
  });
  await settle(page);
  await page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    const row = document.getElementById('reply')?.parentElement;
    if (!scroller || !row) throw new Error('No reply');
    scroller.scrollTop +=
      row.getBoundingClientRect().top -
      scroller.getBoundingClientRect().top +
      150;
  });
  await settle(page);

  await page.evaluate((action) => {
    const scroller = document.querySelector('[data-channel-scroll]');
    const reply = document.getElementById('reply');
    const below = document.getElementById('below-reply');
    const index = Number(
      reply?.closest<HTMLElement>('[data-index]')?.dataset.index
    );
    const next = document.querySelector<HTMLElement>(
      `[data-index="${index + 1}"] [data-message]`
    );
    if (!scroller || !reply || !below || !next) throw new Error('No reply');
    const acted = action === 'press next' ? next : reply;
    window.frameShifts = [];
    let scrolls = 0;
    scroller.addEventListener('scroll', function act() {
      scrolls += 1;
      if (scrolls < 3) return;
      scroller.removeEventListener('scroll', act);
      requestAnimationFrame(() => {
        if (action === 'jump' && !window.jumpTo(reply))
          throw new Error('Jump refused');
        if (action !== 'jump')
          acted.dispatchEvent(
            new PointerEvent('pointerdown', { bubbles: true })
          );
        below.style.height = `${below.offsetHeight + 240}px`;
        window.loadedImage = 'reply';
        let last = acted.getBoundingClientRect().top;
        const frame = () => {
          const top = acted.getBoundingClientRect().top;
          window.frameShifts.push(top - last);
          last = top;
          if (window.frameShifts.length < 10) requestAnimationFrame(frame);
        };
        requestAnimationFrame(frame);
      });
    });
  }, action);
  const cdp = await page.context().newCDPSession(page);
  const box = await page.locator('[data-channel-scroll]').boundingBox();
  if (!box) throw new Error('No scroller box');
  await cdp.send('Input.synthesizeScrollGesture', {
    x: box.x + box.width / 2,
    y: box.y + box.height / 2,
    yDistance: 92,
    speed: 200,
    gestureSourceType: 'mouse',
  });
  await settle(page);
  return page.evaluate(() => ({
    acted: window.loadedImage,
    shifts: window.frameShifts,
  }));
};

const ACTED_ON = {
  jump: 'a reply jumped to while scrolling up stays in place as its message grows',
  press:
    'a reply pressed while scrolling up stays in place as its message grows',
  'press next':
    'a message pressed while scrolling up stays in place as the message above it grows',
};

for (const action of ['jump', 'press', 'press next'] as const) {
  test(ACTED_ON[action], async ({ page }) => {
    const { acted, shifts } = await actWhileScrollingUp(page, action);

    expect(acted).toBeDefined();
    expect(shifts.length).toBeGreaterThan(5);
    expect(Math.max(...shifts.map(Math.abs))).toBeLessThan(40);
  });
}
