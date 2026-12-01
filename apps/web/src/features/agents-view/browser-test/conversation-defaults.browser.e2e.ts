import { expect, type Page, test } from '@playwright/test';

type SavedDefaults = {
  chat: { agentId: string; model: string | null } | null;
  code: { agentId: string; model: string | null } | null;
};

/**
 * Serves `/agent-defaults` from memory, as the harness stores them, and
 * nothing else beyond the fixture's seeded catalogs.
 */
// The first test pays for the fixture's cold module load.
test.beforeEach(() => test.setTimeout(120_000));

async function mockServices(page: Page) {
  const store: { saved: SavedDefaults; writes: SavedDefaults[] } = {
    saved: { chat: null, code: null },
    writes: [],
  };
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.route('**/agent-defaults', (route) => {
    if (route.request().method() === 'PUT') {
      store.saved = route.request().postDataJSON();
      store.writes.push(store.saved);
    }
    return route.fulfill({ json: store.saved });
  });
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
  return store;
}

const trigger = (page: Page) =>
  page.getByRole('button', { name: 'Choose an agent or model' });
const footer = (page: Page) =>
  page.getByRole('group', { name: 'Default for new conversations' });
const started = (page: Page) => page.getByRole('region', { name: 'Started' });

async function pickModel(page: Page, name: string) {
  await trigger(page).click();
  await page.getByRole('dialog').getByRole('button').first().click();
  await page
    .getByRole('dialog')
    .locator('[data-model-choice]', { hasText: name })
    .click();
  // Picking returns to the card; close it.
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
}

async function send(page: Page, prompt: string) {
  await page.getByRole('textbox').first().click();
  await page.keyboard.type(prompt);
  await page.getByRole('button', { name: 'Send' }).click();
}

test('a saved default starts every new chat; a swap lasts one conversation', async ({
  page,
}) => {
  const store = await mockServices(page);
  await page.goto('/?catalog=full');
  await page.getByText('Chat', { exact: true }).click({ timeout: 90_000 });

  // Nothing saved: the card invites saving the current choice.
  await pickModel(page, 'Opus 5.5');
  await trigger(page).click();
  await expect(footer(page)).toContainText('Use this for every new chat?');
  await footer(page).getByRole('button', { name: 'Set as default' }).click();
  await expect(footer(page)).toContainText('Your default');
  expect(store.writes).toHaveLength(1);
  expect(store.saved.chat?.agentId).toBe('macro');
  const savedModel = store.saved.chat?.model;
  expect(savedModel).toMatch(/opus/i);
  await page.keyboard.press('Escape');

  await send(page, 'First');
  await expect(started(page).getByText(/^Started Macro: First/)).toContainText(
    `on ${savedModel}`
  );

  // A different model for one conversation leaves the default alone.
  await pickModel(page, 'Sonnet 5.5');
  await trigger(page).click();
  await expect(footer(page)).toContainText('Default: Opus 5.5');
  await page.keyboard.press('Escape');
  await send(page, 'Second');
  await expect(
    started(page).getByText(/^Started Macro: Second/)
  ).not.toContainText(`on ${savedModel}`);

  // The next new conversation is back on the default.
  await expect(trigger(page)).toHaveText(/Opus 5\.5/);
  await send(page, 'Third');
  await expect(started(page).getByText(/^Started Macro: Third/)).toContainText(
    `on ${savedModel}`
  );
  expect(store.writes).toHaveLength(1);
});

test('Use default from the card undoes a swap', async ({ page }) => {
  const store = await mockServices(page);
  store.saved = {
    chat: { agentId: 'macro', model: null },
    code: null,
  };
  await page.goto('/?catalog=full');
  await page.getByText('Chat', { exact: true }).click({ timeout: 90_000 });
  const original = await trigger(page).textContent();

  await pickModel(page, 'Gemini 4 Hydrogen');
  await expect(trigger(page)).toHaveText(/Gemini 4 Hydrogen/);
  await trigger(page).click();
  await footer(page).getByRole('button', { name: 'Use default' }).click();
  await expect(trigger(page)).toHaveText(original ?? '');
  await expect(footer(page)).toContainText('Your default');
  expect(store.writes).toHaveLength(0);
});
