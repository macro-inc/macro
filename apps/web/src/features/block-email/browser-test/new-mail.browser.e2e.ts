import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto('/src/features/block-email/browser-test/new-mail.html');
  await expect(page.getByText('Message 6 of the thread.')).toBeVisible();
});

/** Each card's id and height once nothing has moved for ten frames. */
const settledCards = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<string[]>((resolve) => {
        const read = () =>
          [...document.querySelectorAll<HTMLElement>('[data-message-body-id]')]
            .filter((card) => !card.closest('[aria-hidden="true"]'))
            .map(
              (card) =>
                `${card.dataset.messageBodyId}:${Math.round(card.getBoundingClientRect().height)}`
            );
        let last = '';
        let still = 0;
        const tick = () => {
          const cards = read();
          const key = cards.join(' ');
          still = key === last ? still + 1 : 0;
          last = key;
          if (still >= 10) resolve(cards);
          else requestAnimationFrame(tick);
        };
        tick();
      })
  );

const replyBox = (page: Page) =>
  page.getByRole('textbox', { name: /^Reply( all)? — / });

// When this fails, new mail landing in an open thread folds a card the
// reader sees, or takes away the reply they started at the bottom of the
// thread, with their text and focus.
test('new mail lands below a reply being written without folding a card or taking the reply', async ({
  page,
}) => {
  await page.getByRole('button', { name: 'Reply...' }).click();
  await expect(replyBox(page)).toBeFocused();
  await page.keyboard.type('Half a reply');
  await expect(replyBox(page)).toHaveText('Half a reply');
  await replyBox(page).evaluate((box) => {
    box.dataset.keptAcrossNewMail = 'true';
  });
  const hidden = await page.locator('[data-hidden-messages]').textContent();
  const before = await settledCards(page);

  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Message 7 of the thread.')).toBeVisible();

  const after = await settledCards(page);
  expect(after.slice(0, before.length)).toEqual(before);
  expect(after.at(-1)).toMatch(/^message-7:/);
  await expect(page.locator('[data-hidden-messages]')).toHaveText(hidden ?? '');
  const kept = page.locator('[data-kept-across-new-mail]');
  await expect(kept).toBeFocused();
  await expect(kept).toHaveText('Half a reply');
  await page.keyboard.type(', finished');
  await expect(kept).toHaveText('Half a reply, finished');
});

const arrivalsSeen = (page: Page) =>
  page.evaluate(() => window.arrivalsSeen ?? 0);

/** Lets visibility observers report what the last frames painted. */
const settleFrames = (page: Page) =>
  page.evaluate(
    () =>
      new Promise((resolve) => {
        let frames = 5;
        const tick = () =>
          --frames ? requestAnimationFrame(tick) : resolve(0);
        requestAnimationFrame(tick);
      })
  );

const setTabHidden = (page: Page, hidden: boolean) =>
  page.evaluate((value) => {
    Object.defineProperty(document, 'hidden', {
      configurable: true,
      get: () => value,
    });
    document.dispatchEvent(new Event('visibilitychange'));
  }, hidden);

// When these fail, new mail in an open thread stays unread while the reader
// sees it, or is marked read before they can: in a background tab, below the
// screen, or mail the thread opened with that opening it did not mark.
test('new mail is marked read once it is on screen in a foreground tab', async ({
  page,
}) => {
  await setTabHidden(page, true);
  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Message 7 of the thread.')).toBeVisible();
  await settleFrames(page);
  expect(await arrivalsSeen(page)).toBe(0);

  await setTabHidden(page, false);
  await expect.poll(() => arrivalsSeen(page)).toBe(1);
});

test('new mail below the screen is marked read once it is scrolled into view', async ({
  page,
}) => {
  // A short pane, its list scrolled to the oldest mail: new mail lands below
  // what the reader sees.
  await page.getByTestId('thread-frame').evaluate((frame) => {
    const pane = frame.parentElement;
    if (pane) pane.style.height = '300px';
  });
  await page.locator('[data-message-body-id="message-1"]').evaluate((card) => {
    let list = card.parentElement;
    while (list && getComputedStyle(list).overflowY !== 'scroll') {
      list = list.parentElement;
    }
    list?.scrollTo({ top: 0, behavior: 'instant' });
  });
  await settleFrames(page);
  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Message 7 of the thread.')).toBeAttached();
  await settleFrames(page);
  expect(await arrivalsSeen(page)).toBe(0);

  await page.getByText('Message 7 of the thread.').scrollIntoViewIfNeeded();
  await expect.poll(() => arrivalsSeen(page)).toBe(1);
});

test('mail that is unread when the thread opens is not marked as new mail, mail after it is', async ({
  page,
}) => {
  await page.goto(
    '/src/features/block-email/browser-test/new-mail.html?unread'
  );
  await expect(page.getByText('Message 6 of the thread.')).toBeVisible();
  await settleFrames(page);
  expect(await arrivalsSeen(page)).toBe(0);

  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Message 7 of the thread.')).toBeVisible();
  await expect.poll(() => arrivalsSeen(page)).toBe(1);
  await settleFrames(page);
  expect(await arrivalsSeen(page)).toBe(1);
});

const selectedText = (page: Page) =>
  page.evaluate(() => getSelection()?.toString() ?? '');

// When this fails, a thread refresh (new mail arriving, or another message
// marked unread) rebuilds a message body and clears the text the reader
// selected in it.
test('a thread refresh keeps text selected in a plain-text or HTML body', async ({
  page,
}) => {
  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Message 7 of the thread.')).toBeVisible();

  for (const [text, markUnread] of [
    ['Message 6 of the thread.', undefined],
    ['Message 6 of the thread.', 'message-3'],
    ['Message 7 of the thread.', undefined],
    ['Message 7 of the thread.', 'message-4'],
  ] as const) {
    await page.getByText(text).evaluate((element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(range);
      element.dataset.keptAcrossRefresh = 'true';
    });
    expect(await selectedText(page)).toBe(text);

    await page.evaluate((id) => window.refreshThread(id), markUnread);
    await page.evaluate(
      () =>
        new Promise((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(resolve))
        )
    );

    await expect(page.locator('[data-kept-across-refresh]')).toHaveText(text);
    expect(await selectedText(page)).toBe(text);
    await page
      .locator('[data-kept-across-refresh]')
      .evaluate((element) => delete element.dataset.keptAcrossRefresh);
  }
});
