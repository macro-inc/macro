import { expect, type Page, test } from '@playwright/test';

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

test('insets that follow the published scroll state settle', async ({
  page,
}) => {
  await page.goto('/?insetsFromScroll');
  await expect(page.locator('[data-message="message-199"]')).toBeVisible();
  await settle(page);

  // Each publish hands the list new insets; a list that published again for
  // equal ones never let the page answer.
  const before = await page.evaluate(() => window.publishes);
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => window.publishes)).toBe(before);
});

const focused = (page: Page) =>
  page.evaluate(() => {
    const active = document.activeElement;
    if (active?.matches('[data-composer]')) return 'composer';
    if (active?.matches('[data-message-list]')) return 'message list';
    return active?.tagName.toLowerCase();
  });

const findFromComposer = async (page: Page) => {
  await page.goto('/?find');
  await page.locator('[data-composer]').click();
  await page.keyboard.press('End');
  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.keyboard.type('fix');
  await expect(page.getByPlaceholder('Find')).toHaveValue('fix');
};

test('Escape in the find bar gives the composer back with its caret', async ({
  page,
}) => {
  await findFromComposer(page);

  await page.keyboard.press('Escape');

  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
  expect(await focused(page)).toBe('composer');
  await page.keyboard.type('Z');
  expect(await page.evaluate(() => window.composerText())).toBe('hello worldZ');
});

test('the close button and the open shortcut give the focus back too', async ({
  page,
}) => {
  await findFromComposer(page);
  await page.keyboard.press('ControlOrMeta+f');
  expect(await focused(page)).toBe('composer');

  await page.locator('[data-message-list]').focus();
  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.getByRole('button', { name: 'Close find bar' }).click();
  expect(await focused(page)).toBe('message list');
});

test('closing the find bar goes back to where the field was last entered from', async ({
  page,
}) => {
  await findFromComposer(page);
  await page.locator('[data-message-list]').focus();
  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.keyboard.press('Escape');
  expect(await focused(page)).toBe('message list');

  await findFromComposer(page);
  await page.locator('[data-message-list]').click();
  await page.getByPlaceholder('Find').click();
  await page.keyboard.press('Escape');
  expect(await focused(page)).toBe('message list');
});

test('the composer keeps a caret it moved while the find bar was open', async ({
  page,
}) => {
  await findFromComposer(page);
  await page.locator('[data-composer]').click();
  await page.keyboard.press('End');
  await page.keyboard.type(' more');
  await page.getByPlaceholder('Find').click();

  await page.keyboard.press('Escape');

  expect(await focused(page)).toBe('composer');
  await page.keyboard.type('Z');
  expect(await page.evaluate(() => window.composerText())).toBe(
    'hello world moreZ'
  );
});

test('a find bar opened from a menu gives the focus to the message list', async ({
  page,
}) => {
  await page.goto('/?find');
  await page.getByRole('button', { name: 'Find in channel' }).click();
  await expect(page.getByPlaceholder('Find')).toBeFocused();

  await page.keyboard.press('Escape');

  expect(await focused(page)).toBe('message list');
});

const findListTop = (page: Page) =>
  page.locator('[data-message-list]').evaluate((list) => list.scrollTop);

test('find leaves a match scrolled away from alone until Enter, while its results are derived again', async ({
  page,
}) => {
  await page.goto('/?find');
  await page.getByRole('button', { name: 'Find in channel' }).click();
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.keyboard.type('fix');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  const navigated = await page.evaluate(() => window.findNavigations);
  expect(navigated).toHaveLength(2);

  await page.locator('[data-message-list]').hover();
  await page.mouse.wheel(0, 20_000);
  await expect
    .poll(() =>
      page
        .locator('[data-message-list]')
        .evaluate(
          (list) => list.scrollTop + list.clientHeight >= list.scrollHeight - 1
        )
    )
    .toBe(true);
  const bottom = await findListTop(page);

  await page.evaluate(() => window.deriveFindResultsAgain());
  await page.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))
      )
  );

  expect(await findListTop(page)).toBe(bottom);
  expect(await page.evaluate(() => window.findNavigations)).toEqual(navigated);

  await page.keyboard.press('Enter');
  await expect
    .poll(() => page.evaluate(() => window.findNavigations.length))
    .toBe(3);
  expect(await findListTop(page)).toBeLessThan(bottom);
});
