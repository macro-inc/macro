import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto(
    '/src/features/block-email/browser-test/hidden-messages.html'
  );
  await expect(hiddenRow(page)).toBeVisible();
});

const hiddenRow = (page: Page) =>
  page.getByRole('button', { name: 'Show 3 hidden messages' });
const card = (page: Page, id: string) =>
  page.locator(`[data-message-body-id="${id}"]`);
const selected = (page: Page) => page.locator('[data-selected]');

// When this fails, the keyboard lands on the hidden-messages row (a stop, as
// Enter there opens the messages) but nothing marks it, so the selection
// seems to vanish.
for (const key of ['ArrowDown', 'n']) {
  test(`${key} from the first message selects the hidden-messages row`, async ({
    page,
  }) => {
    await card(page, 'first').click({ position: { x: 40, y: 6 } });
    await page.keyboard.press(key);

    await expect(selected(page)).toHaveCount(1);
    await expect(hiddenRow(page)).toHaveAttribute('data-selected', '');
    // The row's band takes a selected card's wash.
    await expect(hiddenRow(page).locator('..')).toHaveCSS(
      'background-image',
      /gradient/
    );

    await page.keyboard.press('Enter');
    await expect(hiddenRow(page)).toHaveCount(0);
    await expect(selected(page)).toHaveAttribute(
      'data-message-body-id',
      'second'
    );
  });
}

// When this fails, a reply opened from the hidden-messages row leaves the row
// marked selected while the reply is written.
test('a reply opened from the hidden-messages row leaves it unselected', async ({
  page,
}) => {
  await card(page, 'first').click({ position: { x: 40, y: 6 } });
  await page.keyboard.press('ArrowDown');
  await expect(hiddenRow(page)).toHaveAttribute('data-selected', '');

  await page.keyboard.press('r');
  await expect(page.locator('[data-lexical-editor="true"]')).toBeFocused();
  await expect(hiddenRow(page)).not.toHaveAttribute('data-selected');
});
