import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/teammate-sidebar/browser-test/sidebar.html';
// Set to keep a PNG of each pane for review.
const shots = process.env.TEAMMATE_SIDEBAR_SCREENSHOT_DIR;

async function open(page: Page, query: string) {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') console.log('[page]', message.text());
  });
  await page.goto(`${fixture}?${query}`);
  const sheet = test.info().project.name === 'phone';
  if (sheet) {
    // The phone sheet starts closed; the header's button opens it.
    await page.getByRole('button', { name: 'Show teammate details' }).click();
  }
  const sidebar = sheet
    ? page.getByRole('dialog')
    : page.locator('[data-teammate-sidebar]');
  await expect(
    sidebar.getByRole('heading', { name: 'Atlas', exact: true })
  ).toBeVisible();
  const pane = new URLSearchParams(query).get('pane');
  if (pane && pane !== 'tasks') await choose(sidebar, pane);
  return { errors, sidebar };
}

const PANE_LABELS: Record<string, string> = {
  tasks: 'Tasks',
  computer: 'Computer',
  mail: 'Mail',
  access: 'Access',
  costs: 'Costs',
};

/** Picks a pane from the switcher, as a person does. */
async function choose(sidebar: Locator, pane: string) {
  await sidebar
    .getByRole('radiogroup', { name: 'Teammate details' })
    .getByText(PANE_LABELS[pane] ?? pane, { exact: true })
    .click();
  await expect(sidebar.locator(`[data-teammate-pane="${pane}"]`)).toBeVisible();
}

async function shot(page: Page, name: string) {
  if (!shots) return;
  await page.screenshot({
    path: `${shots}/${test.info().project.name}-${name}.png`,
  });
}

test('the header shows the teammate, its role and status', async ({ page }) => {
  const { errors, sidebar } = await open(page, 'pane=tasks');
  await expect(
    sidebar.getByText('Ops teammate: watches cloud costs')
  ).toBeVisible();
  await expect(sidebar.getByRole('status').getByText('Online')).toBeVisible();
  await expect(
    sidebar.getByRole('radio', { name: 'Tasks', checked: true })
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test('Tasks lists the tasks assigned to the teammate', async ({ page }) => {
  const { errors, sidebar } = await open(page, 'pane=tasks');
  await expect(
    sidebar.getByText('Find why the AWS bill jumped 18%')
  ).toBeVisible();
  await expect(
    sidebar.getByText('Weekly cost report for #finance')
  ).toBeVisible();
  await shot(page, 'tasks');
  expect(errors).toEqual([]);
});

test('switching panes keeps one pane at a time', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=tasks');
  await choose(sidebar, 'costs');
  await expect(sidebar.locator('[data-teammate-costs]')).toBeVisible();
  await expect(sidebar.locator('[data-teammate-tasks]')).toHaveCount(0);
});

test('Computer shows the live screen and takes over', async ({ page }) => {
  const { errors, sidebar } = await open(page, 'pane=computer');
  await expect(sidebar.getByText('Live')).toBeVisible();
  await expect(
    sidebar.getByText('4 vCPU · 8 GB memory · 100 GB disk')
  ).toBeVisible();
  await shot(page, 'computer');
  await sidebar.getByRole('button', { name: 'Take over' }).click();
  await expect(
    sidebar.getByRole('button', { name: 'Hand back' })
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test('Mail lists the mailbox and opens a message read-only', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=mail');
  await expect(sidebar.locator('[data-teammate-mail-address]')).toBeVisible();
  await expect(sidebar.locator('[data-teammate-mail-row]')).toHaveCount(3);
  await shot(page, 'mail');
  await sidebar.getByText('Re: Who owns export-nightly?').click();
  await expect(
    sidebar.getByText('export-nightly is ours', { exact: false })
  ).toBeVisible();
  await expect(
    sidebar.locator('[data-teammate-pane]').getByRole('textbox')
  ).toHaveCount(0);
  // The address stays on top while a message is open.
  await expect(sidebar.locator('[data-teammate-mail-address]')).toBeVisible();
  await shot(page, 'mail-message');
  await sidebar.getByRole('button', { name: 'Back to mail' }).click();
  await expect(sidebar.locator('[data-teammate-mail-row]')).toHaveCount(3);
  expect(errors).toEqual([]);
});

test('Access approves a waiting request and lists channels', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=access');
  await expect(sidebar.getByText('AWS console')).toBeVisible();
  await expect(sidebar.getByText('Asks to use', { exact: true })).toBeVisible();
  await expect(sidebar.getByText('GitHub deploy bot')).toBeVisible();
  await expect(sidebar.getByRole('button', { name: 'ops' })).toBeVisible();
  await shot(page, 'access');
  await sidebar.getByRole('button', { name: 'Allow view' }).click();
  await expect(sidebar.getByRole('button', { name: 'Allow view' })).toHaveCount(
    0
  );
  await expect(sidebar.getByText('Can use', { exact: true })).toBeVisible();
  expect(errors).toEqual([]);
});

test('Costs shows the month to date per day', async ({ page }) => {
  const { errors, sidebar } = await open(page, 'pane=costs');
  await expect(sidebar.locator('[data-teammate-costs-total]')).toContainText(
    '$'
  );
  await expect(
    sidebar.getByRole('list', { name: 'Per day' }).getByRole('listitem').first()
  ).toBeVisible();
  await shot(page, 'costs');
  expect(errors).toEqual([]);
});

test('a brand-new teammate says what will show', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=mail&state=empty');
  await expect(sidebar.getByText('Setting up Atlas’s mailbox…')).toBeVisible();
  await choose(sidebar, 'tasks');
  await expect(sidebar.getByText('No tasks yet')).toBeVisible();
  await choose(sidebar, 'costs');
  await expect(sidebar.getByText('No usage this month')).toBeVisible();
});

test('desktop: closing the sidebar keeps the conversation', async ({
  page,
}) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  const { sidebar } = await open(page, 'pane=tasks');
  await sidebar.getByRole('button', { name: 'Hide teammate details' }).click();
  // Collapsed like the left sidebar: still mounted, out of the layout.
  await expect(page.locator('[data-teammate-sidebar]')).toBeHidden();
  await expect(page.getByText('Can you dig into why')).toBeVisible();
  await page.getByRole('button', { name: 'Show teammate details' }).click();
  await expect(page.locator('[data-teammate-sidebar]')).toBeVisible();
});

test('desktop: dragging the divider resizes the sidebar and the width stays', async ({
  page,
}) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  const { sidebar } = await open(page, 'pane=tasks');
  const before = (await sidebar.boundingBox())!.width;
  expect(before).toBe(360);
  const handle = page
    .locator('[data-teammate-sidebar-frame]')
    .getByRole('separator');
  const bounds = (await handle.boundingBox())!;
  await page.mouse.move(bounds.x + bounds.width / 2, 300);
  await page.mouse.down();
  await page.mouse.move(bounds.x - 120, 300, { steps: 20 });
  await page.mouse.up();
  await expect
    .poll(async () => (await sidebar.boundingBox())!.width)
    .toBeGreaterThan(460);
  const dragged = (await sidebar.boundingBox())!.width;
  await shot(page, 'resized');

  // Hidden and shown again, and after a reload, it opens at that width.
  await sidebar.getByRole('button', { name: 'Hide teammate details' }).click();
  await page.getByRole('button', { name: 'Show teammate details' }).click();
  await expect
    .poll(async () => (await sidebar.boundingBox())!.width)
    .toBe(dragged);
  await page.reload();
  await expect(
    sidebar.getByRole('heading', { name: 'Atlas', exact: true })
  ).toBeVisible();
  await expect
    .poll(async () => (await sidebar.boundingBox())!.width)
    .toBe(dragged);
});

test('desktop: a narrow pane covers the conversation', async ({ page }) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  await open(page, 'pane=tasks&width=600');
  await expect(page.locator('[data-teammate-sidebar]')).not.toHaveAttribute(
    'data-docked'
  );
  await shot(page, 'narrow');
  // As over the left sidebar's overlay, a click beside it closes it.
  await page.mouse.click(40, 300);
  await expect(page.locator('[data-teammate-sidebar]')).toHaveCount(0);
  await expect(page.getByText('Can you dig into why')).toBeVisible();
});

test('Access has one account manager row, which approves after confirming', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=access');
  const row = sidebar.locator('[data-account-manager-row]');
  await expect(row).toContainText('Atlas wants to manage your account');
  await row.getByRole('button', { name: 'Approve' }).click();
  await expect(page.getByText('Approve account manager')).toBeVisible();
  await shot(page, 'account-manager');
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(row.getByRole('button', { name: 'Decline' })).toBeVisible();
  expect(errors).toEqual([]);
});

test('with no account manager the row offers to ask', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=access&manager=none');
  const row = sidebar.locator('[data-account-manager-row]');
  await expect(row).toContainText('Doesn’t manage your account');
  await row.getByRole('button', { name: 'Ask' }).click();
  await expect(page.getByText(/full access to your account/)).toBeVisible();
});

test('an owner renames the teammate and edits its role in place', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=tasks');
  const name = sidebar.getByRole('textbox', { name: 'Name' });
  await name.fill('Atlas Prime');
  await name.press('Enter');
  await sidebar.getByRole('button', { name: 'Edit role' }).click();
  const role = sidebar.getByRole('textbox', { name: 'Role' });
  await role.fill('Owns the release train');
  await role.press('Enter');
  await expect(
    sidebar.getByRole('button', { name: 'Edit role' })
  ).toContainText('Owns the release train');
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'teammateEdits')))
    .toEqual([
      { name: 'Atlas Prime' },
      { jobDescription: 'Owns the release train' },
    ]);
  expect(errors).toEqual([]);
});

test('the face opens the portrait editor', async ({ page }) => {
  const { errors, sidebar } = await open(page, 'pane=tasks');
  await sidebar.getByRole('button', { name: 'Change Atlas’s picture' }).click();
  const editor = page.locator('[data-teammate-face-dialog]');
  await expect(editor.locator('[data-agent-face-picker]')).toBeVisible();
  await shot(page, 'face-editor');
  await editor.getByRole('button', { name: 'Cancel' }).click();
  await expect(editor).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a member sees the head read only', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=tasks&viewer=member');
  await expect(sidebar.getByRole('textbox', { name: 'Name' })).toHaveCount(0);
  await expect(
    sidebar.getByRole('button', { name: 'Change Atlas’s picture' })
  ).toHaveCount(0);
  await expect(sidebar.getByRole('button', { name: 'Edit role' })).toHaveCount(
    0
  );
});

test('a mailbox whose setup failed says why and when it is tried again', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=mail&mailbox=failed');
  await expect(
    sidebar.getByText('Couldn’t set up Atlas’s mailbox')
  ).toBeVisible();
  await expect(
    sidebar.getByText(
      'The mail provider’s mailbox limit is reached. Trying again in 5 minutes.'
    )
  ).toBeVisible();
  await shot(page, 'mail-setup-failed');
  expect(errors).toEqual([]);
});
