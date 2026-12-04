import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto('/src/features/block-email/browser-test/reply-keys.html');
  await expect(page.getByText('Third message.')).toBeAttached();
  await expect(page.getByTestId('thread-frame')).toBeFocused();
});

/** The focusable card around a message's body. */
const card = (page: Page, id: string) =>
  page
    .locator(`[data-message-body-id="${id}"]`)
    .locator('xpath=ancestor-or-self::*[@tabindex="0"][1]');

const reply = (page: Page) => page.locator('[data-lexical-editor="true"]');

/** Selects the middle message and opens a reply under it. */
async function replyToSecond(page: Page) {
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('r');
  await expect(
    card(page, 'second').locator('[data-lexical-editor="true"]')
  ).toBeFocused();
}

/**
 * Waits until the message list has neither scrolled nor changed height for
 * ten frames: a reply left by Escape still grows a few pixels as it settles.
 */
const settled = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        const list = document
          .querySelector('[data-message-body-id]')
          ?.closest<HTMLElement>('.overflow-y-scroll');
        let last = '';
        let still = 0;
        const tick = () => {
          const top = `${list?.scrollTop ?? 0}:${list?.scrollHeight ?? 0}`;
          still = top === last ? still + 1 : 0;
          last = top;
          if (still >= 10) resolve();
          else requestAnimationFrame(tick);
        };
        tick();
      })
  );

function escapeChecks() {
  // When this fails, the first Escape leaves the keyboard on the page body,
  // where no thread key works.
  test('Escape in a reply with text keeps the draft and returns to its message', async ({
    page,
  }) => {
    await replyToSecond(page);
    await page.keyboard.type('Hi');
    await page.keyboard.press('Escape');

    await expect(card(page, 'second')).toBeFocused();
    // The reply's own focus, queued as it opened, must not take it back.
    await settled(page);
    await expect(card(page, 'second')).toBeFocused();
    await expect(reply(page)).toHaveText('Hi');
  });

  test('Escape in an empty reply closes it and returns to its message', async ({
    page,
  }) => {
    await replyToSecond(page);
    await page.keyboard.press('Escape');

    await expect(reply(page)).toHaveCount(0);
    await expect(card(page, 'second')).toBeFocused();
  });
}

escapeChecks();

// The desktop thread at phone width; touch devices reply in a full-screen
// composer, whose dialog keeps its own Escape.
test.describe('in a 390px window', () => {
  test.use({ viewport: { width: 390, height: 844 } });
  escapeChecks();
});

test('Escape closes an open emoji search before it leaves the reply', async ({
  page,
}) => {
  await replyToSecond(page);
  await page.keyboard.type('Hi :smi');
  await page.keyboard.press('Escape');

  await expect(reply(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(card(page, 'second')).toBeFocused();
  await expect(reply(page)).toContainText('Hi :smi');
});

test('Up in an empty reply selects the last message', async ({ page }) => {
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'r'])
    await page.keyboard.press(key);
  await expect(
    card(page, 'third').locator('[data-lexical-editor="true"]')
  ).toBeFocused();

  await page.keyboard.press('ArrowUp');
  await expect(card(page, 'third')).toBeFocused();
});

// When this fails, N or P puts the text cursor in the reply and the next
// letter types into it.
test('N and P step over a reply that new mail arrived below', async ({
  page,
}) => {
  // A reply started at the bottom of the thread, under the newest message.
  for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'r'])
    await page.keyboard.press(key);
  await expect(
    card(page, 'third').locator('[data-lexical-editor="true"]')
  ).toBeFocused();
  await page.keyboard.type('Draft');
  await page.evaluate(() => window.deliverNewMail());
  await expect(page.getByText('Fourth message.')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(card(page, 'third')).toBeFocused();
  await settled(page);

  for (const key of ['n', 'p']) {
    await test.step(`press ${key}`, async () => {
      await page.keyboard.press(key);
      await settled(page);
      await expect(reply(page)).not.toBeFocused();
    });
  }
  await expect(reply(page)).toHaveText('Draft');

  // Down enters the reply only from the message it answers, where P landed.
  await page.keyboard.press('ArrowDown');
  await expect(reply(page)).toBeFocused();
});
