import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto('/src/features/block-email/browser-test/sent-reply.html');
  // The first test waits for the dev server to build the fixture.
  await expect(page.getByText('Message 6 of the thread.')).toBeVisible({
    timeout: 30_000,
  });
});

const replyBox = (page: Page) =>
  page.getByRole('textbox', { name: /^Reply( all)? — / });
// Marked once opened, so a box that remounts shows as a new element.
const boxInUse = (page: Page) => page.locator('[data-in-use]');
/** The message whose card has the keyboard, and the newest message shown. */
const cards = (page: Page) =>
  page.evaluate(() => ({
    focused:
      document.activeElement?.closest<HTMLElement>('[data-message-body-id]')
        ?.dataset.messageBodyId ?? null,
    newest:
      [...document.querySelectorAll<HTMLElement>('[data-message-body-id]')]
        .filter((card) => !card.closest('[aria-hidden="true"]'))
        .at(-1)?.dataset.messageBodyId ?? null,
  }));

/** Replies to the newest message and sends it before any draft save. */
async function sendFirstReply(page: Page) {
  await page.getByRole('button', { name: 'Reply...' }).click();
  await expect(replyBox(page)).toBeFocused();
  await page.keyboard.type('First reply');
  await page.getByRole('button', { name: /^Send/ }).last().click();
  await expect.poll(() => page.evaluate(() => window.sendCount())).toBe(1);
}

/** Opens a reply on the sent reply and starts typing in it. */
async function replyToSentReply(page: Page, text: string) {
  await page.getByRole('button', { name: 'Reply...' }).click();
  await expect(replyBox(page)).toBeFocused();
  await replyBox(page).evaluate((box) => {
    box.dataset.inUse = 'true';
  });
  await page.keyboard.type(text);
}

test("a reply on a sent reply stays open when the server's copy replaces it", async ({
  page,
}) => {
  await sendFirstReply(page);
  // Nothing else is being typed, so the sent reply takes the keyboard.
  await expect
    .poll(async () => {
      const { focused, newest } = await cards(page);
      return focused !== null && focused === newest;
    })
    .toBe(true);
  await replyToSentReply(page, 'Second');

  await page.evaluate(() => window.deliverSend('server-copy'));
  await expect(
    page.locator('[data-message-body-id="server-copy"]')
  ).toBeVisible();

  await expect(boxInUse(page)).toBeFocused();
  await page.keyboard.type(' reply');
  await expect(boxInUse(page)).toHaveText('Second reply');
  await expect(replyBox(page)).toHaveCount(1);

  // The server knows the sent reply only by its copy's id.
  await page.getByRole('button', { name: /^Send/ }).last().click();
  await expect.poll(() => page.evaluate(() => window.sendCount())).toBe(2);
  expect(await page.evaluate(() => window.lastReplyingTo())).toBe(
    'server-copy'
  );
});

test('a reply opened right after Send keeps the keyboard once that send is accepted', async ({
  page,
}) => {
  await page.evaluate(() => {
    window.holdSends = true;
  });
  await sendFirstReply(page);
  await replyToSentReply(page, 'Hold');

  // Keys typed while focus is away would go to the thread's shortcuts.
  const leftBox = await boxInUse(page).evaluate(async (box) => {
    let left = false;
    box.addEventListener('blur', () => {
      left = true;
    });
    window.acceptSend();
    // The accepted send's composer finishes, then reveals after a frame.
    for (let frame = 0; frame < 3; frame++)
      await new Promise(requestAnimationFrame);
    return left;
  });

  expect(leftBox).toBe(false);
  await expect(boxInUse(page)).toBeFocused();
  await page.keyboard.type(' on');
  await expect(boxInUse(page)).toHaveText('Hold on');
});

for (const sent of [
  'by the Send button',
  'with the keyboard in the box',
] as const)
  test(`R pressed while a reply sends answers that reply once it shows, sent ${sent}`, async ({
    page,
  }) => {
    await page.evaluate(() => {
      window.holdOutbox = true;
      window.holdSends = true;
    });
    await page.getByRole('button', { name: 'Reply...' }).click();
    await expect(replyBox(page)).toBeFocused();
    await page.keyboard.type('First reply');
    const send = page.getByRole('button', { name: /^Send/ }).last();
    // Cmd+Enter sends without moving the keyboard, as a script's click does.
    if (sent === 'by the Send button') await send.click();
    else await send.evaluate((button: HTMLButtonElement) => button.click());
    await expect.poll(() => page.evaluate(() => window.sendCount())).toBe(1);
    // The box can't be typed in while it sends: the message it answers has
    // the keyboard.
    expect((await cards(page)).focused).toBe('message-6');

    // Before the outbox shows the send, and again before it is accepted.
    await page.keyboard.press('r');
    await page.evaluate(() => window.writeOutbox());
    await expect
      .poll(async () => (await cards(page)).newest)
      .not.toBe('message-6');
    const { newest: sentReply } = await cards(page);
    await page.keyboard.press('r');
    await page.evaluate(() => window.acceptSend());

    await expect(replyBox(page)).toBeFocused();
    await expect(replyBox(page)).toHaveCount(1);
    await page.keyboard.type('Next');
    await expect(replyBox(page)).toHaveText('Next');
    expect((await cards(page)).newest).toBe(sentReply);
    await page.evaluate(() => {
      window.holdOutbox = false;
      window.holdSends = false;
    });
    await page.getByRole('button', { name: /^Send/ }).last().click();
    await expect.poll(() => page.evaluate(() => window.sendCount())).toBe(2);
    expect(await page.evaluate(() => window.lastReplyingTo())).toBe(sentReply);
  });

test('Reply... clicked where it first shows, while the reply sends, opens a reply on the sent reply', async ({
  page,
}) => {
  await page.evaluate(() => {
    window.holdSends = true;
  });
  await page.getByRole('button', { name: 'Reply...' }).click();
  await expect(replyBox(page)).toBeFocused();
  await page.keyboard.type('First reply');
  const shown = page.evaluate(
    () =>
      new Promise<{ x: number; y: number; tops: number[] }>((resolve) => {
        const bar = () =>
          [...document.querySelectorAll('button')].find(
            (button) => !!button.textContent?.trim().endsWith('Reply...')
          );
        const tops: number[] = [];
        let first: DOMRect | undefined;
        // Where the bar is painted: read after each frame, once resize
        // observers have run.
        const painted = () => {
          const rect = bar()?.getBoundingClientRect();
          if (rect) tops.push(Math.round(rect.top));
          first ??= rect;
          if (!first || tops.length < 10) return nextFrame();
          resolve({
            x: first.left + first.width / 2,
            y: first.top + first.height / 2,
            tops,
          });
        };
        const nextFrame = () =>
          requestAnimationFrame(() => setTimeout(painted));
        nextFrame();
      })
  );
  await page.getByRole('button', { name: /^Send/ }).last().click();
  const { x, y, tops } = await shown;
  const { newest: sentReply } = await cards(page);
  expect(sentReply).not.toBe('message-6');
  // The bar stays where it first shows, so a click aimed at it lands.
  expect(tops).toEqual(tops.map(() => tops[0]));

  // A person's click, without waiting for the page to settle.
  await page.mouse.click(x, y);
  await expect(replyBox(page)).toBeFocused();
  await page.evaluate(() => window.acceptSend());
  // The accepted send's composer finishes, then reveals after a frame.
  for (let frame = 0; frame < 3; frame++)
    await page.evaluate(() => new Promise(requestAnimationFrame));

  await expect(replyBox(page)).toBeFocused();
  await expect(replyBox(page)).toHaveCount(1);
  await page.keyboard.type('Next');
  await expect(replyBox(page)).toHaveText('Next');
  await page.evaluate(() => {
    window.holdSends = false;
  });
  await page.getByRole('button', { name: /^Send/ }).last().click();
  await expect.poll(() => page.evaluate(() => window.sendCount())).toBe(2);
  expect(await page.evaluate(() => window.lastReplyingTo())).toBe(sentReply);
});

test('a newer reply stays open when cancellation removes the sent card below it', async ({
  page,
}) => {
  const original = page.locator('[data-message-body-id="message-6"]');
  const reply = original.getByRole('button', { name: 'Reply', exact: true });
  await sendFirstReply(page);
  await expect
    .poll(async () => (await cards(page)).newest)
    .not.toBe('message-6');
  await expect(reply).toHaveCount(0);
  await original.click();
  await original.getByText('Message 6 of the thread.').hover();
  await reply.click();
  await expect(replyBox(page)).toBeFocused();
  await replyBox(page).evaluate((box) => {
    box.dataset.inUse = 'true';
  });
  await page.keyboard.type('Newer reply');

  await page.evaluate(() => window.cancelSend());
  await expect.poll(async () => (await cards(page)).newest).toBe('message-6');
  await expect(boxInUse(page)).toBeFocused();
  await page.keyboard.type(' still open');
  await expect(boxInUse(page)).toHaveText('Newer reply still open');
});

test('a card the reader opened before sending still folds with motion afterwards', async ({
  page,
}) => {
  const opened = page.locator('[data-message-body-id="message-5"]');
  await opened.click();
  await expect(page.getByText('Message 5 of the thread.')).toBeVisible();
  await sendFirstReply(page);
  await expect
    .poll(async () => (await cards(page)).newest)
    .not.toBe('message-6');
  // Past the frames in which the send folds the cards above its reply.
  for (let frame = 0; frame < 3; frame++)
    await page.evaluate(() => new Promise(requestAnimationFrame));
  await expect(page.getByText('Message 5 of the thread.')).toBeVisible();

  await opened.getByText('Ada').first().click();
  const moving = await opened.evaluate(async (card) => {
    for (let frame = 0; frame < 2; frame++)
      await new Promise(requestAnimationFrame);
    return card
      .getAnimations()
      .some((animation) => animation.playState === 'running');
  });
  expect(moving).toBe(true);
});

test('R pressed while a reply sends leaves the keyboard in a reply opened on another message since', async ({
  page,
}) => {
  await page.evaluate(() => {
    window.holdOutbox = true;
  });
  await sendFirstReply(page);
  await page.keyboard.press('r');
  await page.getByText('Message 5 of the thread.').click();
  await expect.poll(async () => (await cards(page)).focused).toBe('message-5');
  await page.keyboard.press('r');
  const elsewhere = page.locator(
    '[data-message-body-id="message-5"] [role="textbox"]'
  );
  await expect(elsewhere).toBeFocused();
  await page.keyboard.type('Hold');

  await page.evaluate(() => window.writeOutbox());
  await expect
    .poll(async () => (await cards(page)).newest)
    .not.toBe('message-6');
  // The accepted send's composer finishes, then reveals after a frame.
  for (let frame = 0; frame < 3; frame++)
    await page.evaluate(() => new Promise(requestAnimationFrame));

  await expect(elsewhere).toBeFocused();
  await page.keyboard.type(' on');
  await expect(elsewhere).toHaveText('Hold on');
  await expect(replyBox(page)).toHaveCount(1);
});

test("a sent reply keeps one card and its date when a read shows the server's copy before the outbox names it", async ({
  page,
}) => {
  await sendFirstReply(page);
  const { newest: sentReply } = await cards(page);
  const sentCards = page
    .locator('[data-message-body-id]')
    .filter({ hasText: 'First reply' });
  const sentDate = () =>
    page.evaluate((id) => {
      const card = document.querySelector(
        `[data-message-body-id="${CSS.escape(id ?? '')}"]`
      );
      return card?.closest('[tabindex="0"]')?.querySelector('.tabular-nums')
        ?.textContent;
    }, sentReply);
  await expect(sentCards).toHaveCount(1);
  const shownDate = await sentDate();
  expect(shownDate).toBeTruthy();

  await page.evaluate(() => window.readHeldCopy('server-copy'));
  await expect(sentCards).toHaveCount(1);
  await expect(
    page.locator('[data-message-body-id="server-copy"]')
  ).toHaveCount(0);

  await page.evaluate(() => window.answerSend('server-copy'));
  await expect(
    page.locator('[data-message-body-id="server-copy"]')
  ).toBeVisible();
  await expect(sentCards).toHaveCount(1);
  expect(
    await page.evaluate(
      () =>
        document
          .querySelector('[data-message-body-id="server-copy"]')
          ?.closest('[tabindex="0"]')
          ?.querySelector('.tabular-nums')?.textContent
    )
  ).toBe(shownDate);

  await page.evaluate(() => window.deliverSend('server-copy'));
  await expect(
    page.locator(`[data-message-body-id="${sentReply}"]`)
  ).toHaveCount(0);
  await expect(
    page.locator('[data-message-body-id="server-copy"]')
  ).toHaveCount(1);
});
