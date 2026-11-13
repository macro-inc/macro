import { expect, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === '127.0.0.1') {
      const response = await route.fetch();
      await route.fulfill({ response });
    } else {
      await route.abort();
    }
  });
});

test('translates and restores rich text and long HTML without replacing resources', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  const channel = page.getByTestId('channel');
  const email = page.getByTestId('email');
  const channelButton = channel.getByRole('button', { name: 'Translate' });
  await expect(channelButton).toBeVisible();
  await channelButton.click();
  await expect(channel).toContainText('Hello world');
  await expect(channel).toContainText('const x = 1');
  await expect(channel.getByRole('link', { name: 'Link' })).toHaveAttribute(
    'href',
    'https://example.com'
  );
  await expect(
    channel.getByRole('button', { name: 'Show original' })
  ).toHaveAttribute('aria-pressed', 'true');
  await page.screenshot({
    path: `/tmp/translation-${testInfo.project.name}-channel.png`,
  });
  await channel.getByRole('button', { name: 'Show original' }).click();
  await expect(channel).toContainText('Bonjour monde');

  const image = email.getByAltText('sample');
  await image.evaluate((element) =>
    element.setAttribute('data-proof', 'retained')
  );
  await email.hover();
  await email.getByRole('button', { name: 'Translate' }).click();
  await expect(
    email.getByRole('button', { name: 'Show original' })
  ).toBeVisible();
  await expect(email.locator('p').first()).toContainText('Hello world');
  await expect(email.locator('p').last()).toHaveText('Hello world');
  await expect(image).toHaveAttribute('data-proof', 'retained');
  await expect(email.getByRole('link')).toHaveAttribute(
    'href',
    'https://example.com'
  );
  await expect(email.locator('blockquote')).toHaveText('Thanks');
  await page.screenshot({
    path: `/tmp/translation-${testInfo.project.name}-email.png`,
  });
  await email.getByRole('button', { name: 'Show original' }).click();
  await expect(email.locator('p').first()).toContainText('Bonjour monde');
  await expect(image).toHaveAttribute('data-proof', 'retained');
  await page.reload();

  await page.getByLabel('Fail requests').check();
  await channelButton.click();
  await expect(page.getByRole('alert')).toContainText('original restored');
  await expect(channel).toContainText('Bonjour monde');
  await page.getByLabel('Translation enabled').uncheck();
  await expect(channel.getByRole('button')).toHaveCount(0);
  await expect(email.getByRole('button')).toHaveCount(0);
});

for (const [ending, selector] of [
  ['list', 'li'],
  ['heading', 'h2'],
] as const) {
  test(`keeps the action beside the timestamp for a final ${ending}`, async ({
    page,
  }) => {
    await page.goto(`/?ending=${ending}`);
    const channel = page.getByTestId('channel');
    const endingElement = channel.locator(selector).last();
    const button = channel
      .getByTestId('timestamp')
      .getByRole('button', { name: 'Translate' });
    await expect(button).toBeVisible();
    await button.click();
    await expect(endingElement).toContainText('Thanks');
    await channel
      .getByTestId('timestamp')
      .getByRole('button', { name: 'Show original' })
      .click();
    await expect(endingElement).toContainText('Merci');
  });
}
