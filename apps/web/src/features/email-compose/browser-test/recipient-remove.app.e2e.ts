import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
});

// Phones label the row "To:".
const row = (page: Page) => page.getByText(/^To:?$/).locator('..');

async function open(page: Page, composer: string) {
  const mobile = test.info().project.name === 'phone' ? '&mobile' : '';
  await page.goto(
    `/src/features/email-compose/browser-test/recipient-hotkeys.html?composer=${composer}&directory${mobile}`
  );
  await page.locator('[contenteditable="true"]').waitFor();
  // Replies open with their recipients collapsed into a summary.
  if (composer === 'reply') {
    await page.getByRole('button', { name: /^Replying to/ }).click();
  }
}

// When this fails, a recipient's X can't be reached or pressed without a
// mouse, or a screen reader reads it as disabled on a touch device.
for (const composer of ['new', 'reply']) {
  test(`a recipient's remove button removes it in the ${composer} composer`, async ({
    page,
  }) => {
    await open(page, composer);
    const to = row(page).getByRole('combobox');
    await to.click();
    await page.keyboard.type('zed@example.com');
    await page.keyboard.press('Enter');
    const remove = row(page).getByRole('button', {
      name: 'Remove zed@example.com',
    });
    await expect(remove).toBeEnabled();

    if (test.info().project.name === 'phone') {
      await remove.tap();
    } else {
      await expect(remove).toHaveCSS('box-shadow', 'none');
      await page.keyboard.press('Shift+Tab');
      await expect(remove).toBeFocused();
      // The keyboard's place shows as a ring, not only as the hover colours.
      await expect(remove).toHaveCSS('box-shadow', /0px 0px 0px 2px/);
      await page.keyboard.press('Enter');
      await expect(to).toBeFocused();
    }
    await expect(remove).toHaveCount(0);
    await expect(row(page).getByText('zed@example.com')).toHaveCount(0);
  });
}
