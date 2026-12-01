import { expect, type Page, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.LOCKED_MODELS_SCREENSHOT_DIR;

/** A free user's Macro catalog: model discovery lists only the free model. */
async function mockFreePlan(page: Page) {
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.route('**/agent-models/load', (route) => {
    const cursor = route.request().postDataJSON()?.harness === 'cursor';
    return route.fulfill({
      json: {
        status: 'available',
        currentModel: cursor ? 'cursor-default' : 'google/gemini-4-hydrogen',
        models: cursor
          ? [{ id: 'cursor-default', name: 'Cursor Default' }]
          : [{ id: 'google/gemini-4-hydrogen', name: 'Gemini 4 Hydrogen' }],
      },
    });
  });
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
}

async function shoot(page: Page, name: string) {
  if (SCREENSHOT_DIR)
    await page.screenshot({ path: `${SCREENSHOT_DIR}/${name}` });
}

test('a free user sees the paid models locked and a pick opens the paywall', async ({
  page,
}) => {
  await mockFreePlan(page);
  await page.goto('/?plan=free');
  await page.getByText('Chat', { exact: true }).click();
  // A CSS locator: the open paywall hides the page from the accessibility tree.
  const trigger = page.locator('button[aria-label="Choose an agent or model"]');
  await trigger.click();
  // The card's model name opens the model list.
  await page.getByRole('dialog').getByRole('button').first().click();
  const opus = page.getByRole('button', { name: 'Opus 5.5, upgrade required' });
  await expect(opus).toBeVisible();
  await shoot(page, 'locked-suggested.png');
  await page.getByRole('button', { name: 'More models' }).click();
  await expect(
    page.getByRole('button', { name: 'GPT-6 Astra, upgrade required' })
  ).toBeVisible();
  await shoot(page, 'locked-more-models.png');
  await page
    .getByRole('button', { name: 'Sonnet 5.5, upgrade required' })
    .click();
  await expect(
    page.getByText('Upgrade to use Macro’s most capable AI models.')
  ).toBeVisible();
  await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  await shoot(page, 'paywall.png');
});
