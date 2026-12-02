import { expect, type Page, test } from '@playwright/test';

async function mockServices(page: Page) {
  // Never reach a real service; the composer reads only model catalogs and
  // asks which kind of agent a prompt is for.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.route('**/agent-models/load', (route) => {
    const cursor = route.request().postDataJSON()?.harness === 'cursor';
    return route.fulfill({
      json: {
        status: 'available',
        currentModel: cursor ? 'cursor-default' : 'chat-default',
        models: cursor
          ? [{ id: 'cursor-default', name: 'Cursor Default' }]
          : [
              { id: 'auto', name: 'Auto' },
              { id: 'chat-default', name: 'Chat Default' },
            ],
      },
    });
  });
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
  await page.route('**/agent-mode-choice', (route) => {
    const coding = route.request().postDataJSON()?.prompt.includes('build');
    return route.fulfill({ json: { mode: coding ? 'code' : 'chat' } });
  });
}

test('Auto sends a coding prompt to the coding agent and any other to Macro', async ({
  page,
}) => {
  await mockServices(page);
  await page.goto('/');
  const trigger = page.getByRole('button', {
    name: 'Choose an agent or model',
  });
  await expect(trigger).toHaveText('Auto');
  await expect(
    page.getByRole('radiogroup', { name: 'Conversation mode' })
  ).toHaveCount(0);

  // Auto leads the picker and says what it picks.
  await trigger.click();
  const picker = page.getByRole('dialog');
  await expect(
    picker.getByRole('button', {
      name: 'Auto Picks chat or code and the model for you',
    })
  ).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('picker.png') });
  // Escape steps back from the list to the selection's card, then closes.
  await page.keyboard.press('Escape');
  await expect(picker.getByRole('textbox')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(picker).toHaveCount(0);

  await page.getByRole('textbox').first().click();
  await page.keyboard.type('fix the flaky build', { delay: 30 });
  await page.getByRole('button', { name: 'Send' }).click();
  await expect(
    page
      .getByRole('region', { name: 'Started' })
      .getByText('Started Cursor: fix the flaky build')
  ).toBeVisible();

  await page.getByRole('textbox').first().click();
  await page.keyboard.type('summarize my week', { delay: 30 });
  await page.getByRole('button', { name: 'Send' }).click();
  await expect(
    page
      .getByRole('region', { name: 'Started' })
      .getByText('Started Macro: summarize my week')
  ).toBeVisible();
});

test('Auto sends to Macro when the choice gets no answer', async ({ page }) => {
  await mockServices(page);
  // Never answered: the app gives the request up after 3s and sends as Chat.
  await page.route('**/agent-mode-choice', () => {});
  await page.goto('/');
  // Auto is selected, so the send below asks for the choice.
  await expect(
    page.getByRole('button', { name: 'Choose an agent or model' })
  ).toHaveText('Auto');
  await page.getByRole('textbox').first().click();
  await page.keyboard.type('fix the flaky build', { delay: 30 });
  const asked = page.waitForRequest('**/agent-mode-choice');
  await page.getByRole('button', { name: 'Send' }).click();
  await asked;
  await expect(
    page
      .getByRole('region', { name: 'Started' })
      .getByText('Started Macro: fix the flaky build')
  ).toBeVisible({ timeout: 10_000 });
});

test('the repository toggle starts a coding agent and turns off again', async ({
  page,
}) => {
  await mockServices(page);
  await page.goto('/');
  const repository = page.getByRole('button', {
    name: 'Work in a repository',
  });
  const picker = page.getByRole('button', { name: 'Repository', exact: true });
  // Closed, the input already has the row an open repository row gives it,
  // with the toggle among the controls under it.
  const input = (await page.locator('[data-composer-scroll]').boundingBox())!;
  expect(input.height).toBeGreaterThanOrEqual(58);
  expect((await repository.boundingBox())!.y).toBeGreaterThanOrEqual(
    input.y + input.height
  );
  await repository.click();
  await expect(repository).toHaveAttribute('aria-pressed', 'true');
  await expect(
    page.getByRole('heading', { name: 'What should we build?' })
  ).toBeVisible();
  await expect(picker).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('repository.png') });

  await page.getByRole('textbox').first().click();
  await page.keyboard.type('summarize my week', { delay: 30 });
  await page.getByRole('button', { name: 'Send' }).click();
  await expect(
    page
      .getByRole('region', { name: 'Started' })
      .getByText('Started Cursor: summarize my week')
  ).toBeVisible();

  await repository.click();
  await expect(repository).toHaveAttribute('aria-pressed', 'false');
  await expect(picker).toHaveCount(0);
});
