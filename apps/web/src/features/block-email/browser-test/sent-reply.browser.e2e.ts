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
