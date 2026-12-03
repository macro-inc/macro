import { expect, type Page, test } from '@playwright/test';

async function mockServices(page: Page) {
  // Never reach a real service; the composer reads only model catalogs.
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
          : [{ id: 'chat-default', name: 'Chat Default' }],
      },
    });
  });
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
}

// Over mockServices: Auto among Macro's models, and an answer to the question
// its send asks, Code for a prompt about a build and Chat for any other.
async function offerAuto(page: Page) {
  await page.route('**/agent-models/load', (route) => {
    if (route.request().postDataJSON()?.harness === 'cursor') {
      return route.fallback();
    }
    return route.fulfill({
      json: {
        status: 'available',
        currentModel: 'chat-default',
        models: [
          { id: 'auto', name: 'Auto' },
          { id: 'chat-default', name: 'Chat Default' },
        ],
      },
    });
  });
  await page.route('**/agent-mode-choice', (route) => {
    const coding = route.request().postDataJSON()?.prompt.includes('build');
    return route.fulfill({ json: { mode: coding ? 'code' : 'chat' } });
  });
}

async function mention(page: Page, search: string, name: string) {
  await page.keyboard.type(`@${search}`, { delay: 60 });
  await expect(page.getByText(new RegExp(`^${name}`)).first()).toBeVisible();
  await page.keyboard.press('Enter');
}

test('an @mentioned agent becomes the active agent and gets the prompt', async ({
  page,
}) => {
  await mockServices(page);
  await page.goto('/');
  // Its toggle is on while a coding agent is the active one.
  const repository = page.getByRole('button', {
    name: 'Work in a repository',
  });
  await expect(repository).toHaveAttribute('aria-pressed', 'false');

  await page.getByRole('textbox').first().click();
  await mention(page, 'Cur', 'Cursor');
  await expect(repository).toHaveAttribute('aria-pressed', 'true');
  await expect(
    page.getByRole('heading', { name: 'What should we build?' })
  ).toBeVisible();
  await page.keyboard.type('fix the flaky build', { delay: 30 });
  await page.screenshot({
    path: test.info().outputPath('cursor-selected.png'),
  });
  await page.getByRole('button', { name: 'Send' }).click();
  await expect(
    page.getByRole('region', { name: 'Started' }).getByText(/^Started Cursor:/)
  ).toBeVisible();

  await page.getByRole('textbox').first().click();
  await mention(page, 'Mac', 'Macro');
  await expect(repository).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.type('summarize my week', { delay: 30 });
  await page.getByRole('button', { name: 'Send' }).click();
  await expect(
    page.getByRole('region', { name: 'Started' }).getByText(/^Started Macro:/)
  ).toBeVisible();
});

test('Auto sends a coding prompt to the coding agent and any other to Macro', async ({
  page,
}) => {
  await mockServices(page);
  await offerAuto(page);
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
  await offerAuto(page);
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

test('a coding agent picked while Auto is choosing is checked before it gets the prompt', async ({
  page,
}) => {
  await mockServices(page);
  await offerAuto(page);
  await page.addInitScript(() => {
    // The viewer's default repository, which a coding agent would be sent.
    localStorage.setItem(
      'agents-default-repository-v1:macro%7Cviewer%40example.com',
      'https://github.com/acme/widgets'
    );
    // No deadline here, so the choice stays pending until it is answered,
    // however long the steps in between take.
    AbortSignal.timeout = () => new AbortController().signal;
  });
  // Both are answered only when the test says so.
  let answerChoice = () => {};
  const choiceAnswered = new Promise<void>((resolve) => {
    answerChoice = resolve;
  });
  await page.route('**/agent-mode-choice', async (route) => {
    await choiceAnswered;
    await route.fulfill({ json: { mode: 'code' } });
  });
  let listRepositories = () => {};
  const repositoriesListed = new Promise<void>((resolve) => {
    listRepositories = resolve;
  });
  await page.route('**/agent-repositories', async (route) => {
    await repositoriesListed;
    await route.fulfill({
      json: {
        repositories: [
          { url: 'https://github.com/acme/widgets', defaultBranch: 'main' },
        ],
      },
    });
  });
  await page.goto('/');
  const trigger = page.getByRole('button', {
    name: 'Choose an agent or model',
  });
  await expect(trigger).toHaveText('Auto');
  const input = page.getByRole('textbox').first();
  const send = page.getByRole('button', { name: 'Send' });
  const started = page
    .getByRole('region', { name: 'Started' })
    .getByText(/^Started/);

  await input.click();
  await page.keyboard.type('fix the flaky build', { delay: 30 });
  const asked = page.waitForRequest('**/agent-mode-choice');
  await send.click();
  const choice = await asked;

  // While the choice is pending: pick the coding agent, whose repositories
  // start loading, and type something more.
  await trigger.click();
  const listing = page.waitForRequest('**/agent-repositories');
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Cursor', exact: true })
    .click();
  await listing;
  await expect(trigger).toHaveText('Cursor');
  // The pick leaves the selector on the agent's card.
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await input.click();
  await page.keyboard.type('and the docs', { delay: 30 });

  // The answer arrives while the repositories are still loading: nothing
  // starts, and the prompt is back ahead of what was typed since.
  answerChoice();
  expect(await choice.response()).not.toBeNull();
  // The editor's text runs its two paragraphs together.
  await expect(input).toHaveText(/^fix the flaky build\s*and the docs$/);
  await expect(send).toBeDisabled();
  await expect(started).toHaveCount(0);

  // Once they have loaded, the picked agent gets all of it: the prompt, a
  // blank line, and what was typed since. A pattern, unlike a string, is
  // matched against the text with its whitespace as written.
  listRepositories();
  await send.click();
  await expect(started).toHaveText(
    /^Started Cursor: fix the flaky build\n\nand the docs$/
  );
});

test('the repository toggle starts a coding agent and turns off again', async ({
  page,
}) => {
  await mockServices(page);
  await offerAuto(page);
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
