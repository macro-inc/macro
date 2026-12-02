import { expect, type Page, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.LOCKED_MODELS_SCREENSHOT_DIR;

// The fixture loads the whole composer from a dev server; give a cold or busy
// server time before the first click.
test.slow();

/** Never reach a real service; the fixture's `?plan=free` seeds the catalog. */
async function mockServices(page: Page) {
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
}

async function shoot(page: Page, name: string) {
  if (SCREENSHOT_DIR)
    await page.screenshot({
      path: `${SCREENSHOT_DIR}/${test.info().project.name}-${name}`,
    });
}

test('a free user sees the paid models as Pro models and a pick opens the paywall', async ({
  page,
}, info) => {
  const phone = info.project.name === 'phone';
  await mockServices(page);
  await page.goto('/?plan=free');
  // Phones label the mode tabs for screen readers only.
  await page
    .getByText('Chat', { exact: true })
    .first()
    .locator('xpath=..')
    .click();
  // The phone composer shows its controls once focused.
  if (phone) await page.locator('[contenteditable="true"]').first().click();
  // A CSS locator: the open paywall hides the page from the accessibility tree.
  const trigger = page.locator(
    'button[aria-label="Choose an agent or model"]:visible'
  );
  await trigger.click();
  // The card's model name opens the model list.
  await page.getByRole('dialog').getByRole('button').first().click();
  const planModels = page.getByRole('group', { name: 'Pro models' });
  await expect(
    planModels.getByRole('button', { name: 'Opus 5.5, requires Pro' })
  ).toBeVisible();
  // What the plan runs stays first and selectable.
  await expect(
    page
      .getByRole('group', { name: 'Suggested' })
      .getByRole('button', { name: 'Gemini 4 Hydrogen' })
  ).toBeVisible();
  await shoot(page, 'locked-suggested.png');
  await page.getByRole('button', { name: 'More models' }).click();
  await expect(
    page.getByRole('button', { name: 'GPT-6 Astra, requires Pro' })
  ).toBeVisible();
  await shoot(page, 'locked-more-models.png');
  await page.getByRole('button', { name: 'Sonnet 5.5, requires Pro' }).click();
  await expect(
    page.getByText('Upgrade to use Macro’s most capable AI models.')
  ).toBeVisible();
  // The paywall replaces the selector.
  await expect(page.getByPlaceholder('Search agents and models')).toBeHidden();
  await shoot(page, 'paywall.png');
});

test('the Pro models heading opens the paywall', async ({ page }, info) => {
  await mockServices(page);
  await page.goto('/?plan=free');
  await page
    .getByText('Chat', { exact: true })
    .first()
    .locator('xpath=..')
    .click();
  if (info.project.name === 'phone')
    await page.locator('[contenteditable="true"]').first().click();
  await page
    .locator('button[aria-label="Choose an agent or model"]:visible')
    .click();
  await page.getByRole('dialog').getByRole('button').first().click();
  await page
    .getByRole('group', { name: 'Pro models' })
    .getByRole('button', { name: 'Upgrade' })
    .click();
  await expect(page.getByText('Upgrade your plan')).toBeVisible();
});
