import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/agent-cards/browser-test/message-cards.html';
// Set to keep a PNG of each card for review.
const shots = process.env.AGENT_CARDS_SCREENSHOT_DIR;

const phone = () => test.info().project.name.startsWith('phone');

async function open(page: Page, query = '') {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(`${fixture}${query}`);
  await expect(page.locator('[data-case]').first()).toBeVisible();
  return errors;
}

function message(page: Page, name: string): Locator {
  return page.locator(`[data-case="${name}"]`);
}

async function shot(page: Page, name: string, suffix = '') {
  if (!shots) return;
  const target = message(page, name);
  await target.scrollIntoViewIfNeeded();
  await target.screenshot({
    path: `${shots}/${test.info().project.name}-${name}${suffix}.png`,
    animations: 'disabled',
  });
}

test('every card kind renders its title and state', async ({ page }) => {
  const errors = await open(page);

  const titles: Record<string, string> = {
    event: 'Design review',
    'event-unavailable': 'Event · Not on your calendar',
    routine: 'Weekly cost report',
    'agent-session-running': 'Reading the invoice',
    'agent-session-done': 'Filed the invoice and paid it.',
    'pr-open': 'Add retries to the sync worker',
    'pr-merged': 'Fix the invoice export',
    task: 'Pay invoice 1042',
    reference: 'Q4 vendor notes',
    'email-thread-access': 'Re: Q4 vendor contract',
    'email-thread-no-access': 'Email thread',
    'agent-mail-attachments': 'Invoice 1042 for November',
    'agent-mail-plain': 'Welcome to the vendor portal',
    'agent-mail-malformed': 'Email from Atlas’s mailbox',
    'agent-mail-missing': 'Email from Atlas’s mailbox',
  };
  for (const [name, title] of Object.entries(titles)) {
    await expect(message(page, name).getByText(title).first()).toBeVisible();
    await shot(page, name);
  }

  await expect(
    message(page, 'routine').getByText('Active', { exact: true })
  ).toBeVisible();
  await expect(message(page, 'pr-open').getByText('+120')).toBeVisible();
  await expect(message(page, 'pr-merged').getByText('+8')).toBeVisible();
  expect(errors).toEqual([]);
});

test('an email thread card offers Open, and nothing without access', async ({
  page,
}) => {
  await open(page);
  const withAccess = message(page, 'email-thread-access');
  await expect(
    withAccess.getByText('Grace Hopper, Ada Lovelace')
  ).toBeVisible();
  await expect(withAccess.locator('[data-card-action="open"]')).toBeVisible();

  const noAccess = message(page, 'email-thread-no-access');
  await expect(noAccess.locator('[data-card-title]')).toHaveText(
    'Email thread'
  );
  await expect(noAccess).toContainText("You can't open this thread");
  await expect(noAccess.locator('[data-card-action]')).toHaveCount(0);
  await expect(noAccess.locator('[data-card-excerpt]')).toHaveCount(0);
});

test('an agent mail snapshot shows its mailbox, people, excerpt and files', async ({
  page,
}) => {
  await open(page);
  const card = message(page, 'agent-mail-attachments');
  await expect(card.getByText('Atlas’s mailbox')).toBeVisible();
  await expect(card.locator('[data-card-people]')).toContainText(
    'From Billing <billing@vendor.example> to atlas@agents.example, finance@team.example'
  );
  await expect(card.locator('[data-card-excerpt]')).toContainText(
    'your invoice for November is attached'
  );
  await expect(card.getByText('2 attachments')).toBeVisible();

  const plain = message(page, 'agent-mail-plain');
  await expect(plain.getByText('Welcome to the vendor portal')).toBeVisible();
  await expect(plain.getByText(/attachment/)).toHaveCount(0);

  // A malformed or missing snapshot shows where it came from, nothing else.
  for (const name of ['agent-mail-malformed', 'agent-mail-missing']) {
    const neutral = message(page, name);
    await expect(neutral.locator('[data-card-excerpt]')).toHaveCount(0);
    await expect(neutral.locator('[data-card-action]')).toHaveCount(0);
  }
});

test('a loading snapshot holds the loaded card’s height', async ({ page }) => {
  await open(page);
  const loading = message(page, 'agent-mail-loading').locator(
    '[data-agent-card="agent-mail"]'
  );
  const loaded = message(page, 'agent-mail-plain').locator(
    '[data-agent-card="agent-mail"]'
  );
  await expect(loading).toHaveAttribute('aria-busy', 'true');
  await expect(loaded.locator('[data-card-excerpt]')).toBeVisible();
  const loadingBox = await loading.boundingBox();
  const loadedBox = await loaded.boundingBox();
  // Same height, to the pixel: layout can land a hair off a whole pixel.
  expect(loadingBox?.height ?? 0).toBeCloseTo(loadedBox?.height ?? -1, 0);
  await shot(page, 'agent-mail-loading');
});

test('a failed snapshot read retries', async ({ page }) => {
  await open(page);
  const card = message(page, 'agent-mail-failed');
  await expect(card.getByText('Couldn’t load this email')).toBeVisible();
  await shot(page, 'agent-mail-failed');
  await card.locator('[data-card-action="retry"]').click();
  await expect(card.getByText('Welcome to the vendor portal')).toBeVisible();
});

test('asking the agent to reply drafts the request to the agent', async ({
  page,
}) => {
  await open(page);
  const card = message(page, 'agent-mail-attachments');
  const ask = card.locator('[data-card-action="ask-reply"]');
  await expect(ask).toHaveText('Ask Atlas to reply');
  await ask.click();

  // The DM's composer, which sends to the agent, holds the request.
  const composer = page.getByRole('textbox', { name: 'Message Atlas' });
  await expect(composer).toHaveValue('Reply to "Invoice 1042 for November": ');
});

test('a team admin opens the agent’s Mail pane from the card', async ({
  page,
}) => {
  await open(page);
  const card = message(page, 'agent-mail-attachments');
  if (phone()) {
    // One main action on a phone; the rest wait in a sheet.
    await expect(
      card.locator('[data-card-action="open-mailbox"]')
    ).toBeHidden();
    await card.locator('[data-card-action="more"]').click();
    const sheet = page.getByRole('dialog');
    await expect(sheet).toBeVisible();
    if (shots) {
      await page.screenshot({
        path: `${shots}/${test.info().project.name}-agent-mail-sheet.png`,
      });
    }
    await sheet.locator('[data-card-action="open-mailbox"]').click();
  } else {
    await card.locator('[data-card-action="open-mailbox"]').click();
  }
  await expect(page.locator('[data-mail-pane-open]')).toBeVisible();
});

test('a member sees no Mail pane action', async ({ page }) => {
  await open(page, '?role=member');
  const card = message(page, 'agent-mail-attachments');
  await expect(card.locator('[data-card-action="ask-reply"]')).toBeVisible();
  await expect(card.locator('[data-card-action="open-mailbox"]')).toHaveCount(
    0
  );
  await expect(card.locator('[data-card-action="more"]')).toHaveCount(0);
  await shot(page, 'agent-mail-attachments', '-member');
});
