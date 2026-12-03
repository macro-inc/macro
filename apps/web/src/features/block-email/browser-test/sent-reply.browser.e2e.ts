import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto('/src/features/block-email/browser-test/sent-reply.html');
  await expect(page.getByText('Message 6 of the thread.')).toBeVisible();
});

const replyBox = (page: Page) =>
  page.getByRole('textbox', { name: /^Reply( all)? — / });
// Marked once opened, so a box that remounts shows as a new element.
const boxInUse = (page: Page) => page.locator('[data-in-use]');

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
  await replyToSentReply(page, 'Second');

  await page.evaluate(() => window.deliverSend('server-copy'));
  await expect(
    page.locator('[data-message-body-id="server-copy"]')
  ).toBeVisible();

  await expect(boxInUse(page)).toBeFocused();
  await page.keyboard.type(' reply');
  await expect(boxInUse(page)).toHaveText('Second reply');
  await expect(replyBox(page)).toHaveCount(1);
});
