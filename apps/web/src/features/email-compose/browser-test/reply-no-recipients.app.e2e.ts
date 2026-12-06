import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
});

// Phones label the row "To:".
const row = (page: Page, label: string) =>
  page.getByText(new RegExp(`^${label}:?$`)).locator('..');

const NO_RECIPIENT = 'Please select at least one recipient';

// Send on a reply whose recipients were all removed used to raise only a
// short toast, with nothing on the reply to say why it stayed unsent.
test('Send on a reply without recipients says so under To until someone is added', async ({
  page,
}) => {
  const phone = test.info().project.name === 'phone';
  await page.goto(
    `/src/features/email-compose/browser-test/recipient-hotkeys.html?composer=reply${phone ? '&mobile&fullscreen' : ''}`
  );
  const body = page.locator('[contenteditable="true"]');
  await body.waitFor();
  // A phone shows Send once the reply has text.
  await body.click();
  await page.keyboard.type('Thanks');
  if (!phone) {
    await page.getByRole('button', { name: /^Replying to/ }).click();
  }
  const to = row(page, 'To').getByRole('combobox');
  await to.click();
  await page.keyboard.press('Backspace');
  await expect(row(page, 'To').locator('[draggable="true"]')).toHaveCount(0);
  if (!phone) {
    // A press outside the reply folds its recipients into an empty
    // "Replying to", the state the refused Send used to leave unexplained.
    await page.mouse.click(5, 5);
    await expect(
      page.getByRole('button', { name: 'Replying to', exact: true })
    ).toBeVisible();
  }

  await page.getByRole('button', { name: 'Send email' }).click();
  await expect(page.getByText(NO_RECIPIENT)).toBeVisible();
  await expect(row(page, 'To').getByRole('combobox')).toBeVisible();
  await page.screenshot({
    path: test
      .info()
      .outputPath(`no-recipient-${test.info().project.name}.png`),
  });

  await row(page, 'To').getByRole('combobox').click();
  await page.keyboard.type('sender@example.com');
  await page.keyboard.press('Enter');
  await expect(row(page, 'To').locator('[draggable="true"]')).toHaveCount(1);
  await expect(page.getByText(NO_RECIPIENT)).toHaveCount(0);
});
