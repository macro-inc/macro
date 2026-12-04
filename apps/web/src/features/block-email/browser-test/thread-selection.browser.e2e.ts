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

const card = (page: Page, id: string) =>
  page.locator(`[data-message-body-id="${id}"]`);
const selected = (page: Page) =>
  page.locator('[data-message-body-id][data-selected]');
const reply = (page: Page) => page.locator('[data-lexical-editor="true"]');
/** A click on the card's top padding, clear of its rounded corner and of its
 * links and buttons. */
const clickCard = (page: Page, id: string) =>
  card(page, id).click({ position: { x: 40, y: 6 } });

/** The selection is on `id` and the keyboard is back on the thread, so no
 * other card keeps a focus outline. */
async function expectSelected(page: Page, id: string) {
  await expect(selected(page)).toHaveCount(1);
  await expect(selected(page)).toHaveAttribute('data-message-body-id', id);
  await expect(page.getByTestId('thread-frame')).toBeFocused();
}

// When these fail, the clicked card keeps its focus outline while the
// selection moves to another message.
for (const [from, key, to] of [
  ['third', 'ArrowUp', 'second'],
  ['third', 'p', 'second'],
  ['first', 'ArrowDown', 'second'],
  ['first', 'n', 'second'],
] as const) {
  test(`${key} after a click on the ${from} message selects the ${to}`, async ({
    page,
  }) => {
    await clickCard(page, from);
    await expect(card(page, from)).toBeFocused();

    await page.keyboard.press(key);
    await expectSelected(page, to);
  });
}

test('P after Escape from a reply selects the message above', async ({
  page,
}) => {
  for (const key of ['ArrowDown', 'ArrowDown', 'r'])
    await page.keyboard.press(key);
  await page.keyboard.type('Hi');
  await page.keyboard.press('Escape');
  await expect(card(page, 'second')).toBeFocused();

  await page.keyboard.press('p');
  await expectSelected(page, 'first');
  await expect(reply(page)).toHaveText('Hi');
});

test('Escape that unselects a clicked message leaves no outline, and R then answers the newest', async ({
  page,
}) => {
  await clickCard(page, 'second');
  await expect(selected(page)).toHaveAttribute(
    'data-message-body-id',
    'second'
  );

  // The click opened the message: the first Escape closes it, the second
  // unselects it.
  await page.keyboard.press('Escape');
  await expect(selected(page)).toHaveAttribute(
    'data-message-body-id',
    'second'
  );
  await page.keyboard.press('Escape');
  await expect(selected(page)).toHaveCount(0);
  await expect(page.getByTestId('thread-frame')).toBeFocused();

  // With nothing selected, R replies to the newest message, never the one
  // Escape left.
  await page.keyboard.press('r');
  await expect(
    card(page, 'third').locator('[data-lexical-editor="true"]')
  ).toBeFocused();
  await expect(
    card(page, 'second').locator('[data-lexical-editor]')
  ).toHaveCount(0);
});
