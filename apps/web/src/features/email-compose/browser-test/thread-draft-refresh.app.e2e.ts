import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto(
    '/src/features/email-compose/browser-test/thread-draft-refresh.html'
  );
  // The first load bundles the app's modules.
  await expect(editor(page)).toContainText('Original reply', {
    timeout: 60_000,
  });
});

const editor = (page: Page) => page.locator('[contenteditable="true"]');
const button = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true });

async function expectRewriteWithoutSave(page: Page) {
  await expect(editor(page)).toContainText('Rewritten reply');
  await expect(editor(page)).not.toContainText('Original reply');
  // Longer than the composer's save debounce.
  await page.waitForTimeout(1_500);
  await expect(page.getByTestId('save-count')).toHaveText('0');
}

test('a reopened thread shows the server rewrite and saves nothing', async ({
  page,
}) => {
  await button(page, 'Leave thread').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Open thread').click();
  await expectRewriteWithoutSave(page);
});

test('coming back to the thread shows the server rewrite and saves nothing', async ({
  page,
}) => {
  await button(page, 'Look away').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Come back').click();
  await expectRewriteWithoutSave(page);
});

test('the Rewrite session finishing shows the rewrite in the thread left in view', async ({
  page,
}) => {
  await button(page, 'Rewrite').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Finish agent turn').click();
  await expectRewriteWithoutSave(page);
});

test('an edited reply keeps the person’s text', async ({ page }) => {
  await editor(page).click();
  await page.keyboard.press('End');
  await page.keyboard.type(' and more');
  await expect(page.getByTestId('save-count')).not.toHaveText('0');
  await button(page, 'Rewrite').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Finish agent turn').click();
  await button(page, 'Look away').click();
  await button(page, 'Come back').click();
  await page.waitForTimeout(1_500);
  await expect(editor(page)).toContainText('Original reply and more');
  await expect(editor(page)).not.toContainText('Rewritten reply');
});
