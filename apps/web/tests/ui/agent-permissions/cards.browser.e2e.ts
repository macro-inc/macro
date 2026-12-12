import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

/** Set to a directory to save one screenshot per state there. */
const SHOTS = process.env.AGENT_PERMISSIONS_SCREENSHOT_DIR;

const STATES = [
  'approval-approver',
  'approval-waiting',
  'approval-view-only',
  'approval-subagent',
  'approval-subagent-waiting',
  'held-call-subagent',
  'outcome-denied',
  'outcome-allowed-once',
  'outcome-allowed-session',
  'outcome-cancelled',
  'outcome-expired',
  'blocked',
  'declined',
  'program',
  'show',
  'proposal-tasks',
  'proposal-channels',
  'proposal-method',
  'proposal-applied',
  'proposal-not-owner',
  'proposal-not-changed',
];

async function open(page: Page, state: string) {
  await page.goto(`/cards.html?state=${state}`);
  const fixture = page.locator(`[data-fixture="${state}"]`);
  await expect(fixture).toBeVisible();
  return fixture;
}

const calls = (page: Page) => page.evaluate(() => window.permissionCalls);

test('every state renders, and is saved when screenshots are asked for', async ({
  page,
}, info) => {
  // The gallery shows every state at once: one load per theme.
  test.setTimeout(120_000);
  for (const theme of ['dark', 'light']) {
    await page.goto(`/cards.html?theme=${theme}`);
    for (const state of STATES) {
      const fixture = page.locator(`[data-fixture="${state}"]`);
      await expect(fixture).toBeVisible();
      if (SHOTS) {
        const dir = join(SHOTS, info.project.name, theme);
        mkdirSync(dir, { recursive: true });
        await fixture.screenshot({ path: join(dir, `${state}.png`) });
      }
    }
  }
});

test('the approver allows once, for the session, denies, or edits', async ({
  page,
}) => {
  const card = await open(page, 'approval-approver');
  await expect(
    card.locator('[data-permission-approval="approver"]')
  ).toBeVisible();
  for (const [name, call] of [
    ['Deny', 'deny'],
    ['Allow once', 'approve'],
    ['Allow in this session', 'approve_and_remember'],
    ['Edit permissions', 'edit-permissions'],
  ] as const) {
    await card.getByRole('button', { name, exact: true }).click();
    expect((await calls(page)).at(-1)).toBe(call);
  }
});

test('the approver can see exactly what will run', async ({ page }) => {
  const card = await open(page, 'approval-approver');
  const toggle = card.getByRole('button', { name: 'What will run' });
  await expect(card.locator('[data-what-will-run]')).toHaveCount(0);
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  const details = card.locator('[data-what-will-run]');
  await expect(details.locator('[data-method="crm.search"]')).toBeVisible();
  await expect(details.locator('[data-method="Contact.notes"]')).toBeVisible();
  await expect(
    details.getByText('macro.crm.search', { exact: false })
  ).toBeVisible();
  await expect(
    details.getByText('export function summarize', { exact: false })
  ).toBeVisible();
  if (SHOTS) {
    mkdirSync(SHOTS, { recursive: true });
    await card.screenshot({
      path: join(SHOTS, 'approval-approver-expanded.png'),
    });
  }
});

test('someone else waits for the owner and may only cancel', async ({
  page,
}) => {
  const card = await open(page, 'approval-waiting');
  await expect(
    card.locator('[data-permission-approval="waiting"]')
  ).toBeVisible();
  await expect(card.getByRole('button', { name: 'Allow once' })).toHaveCount(0);
  await card.getByRole('button', { name: 'Cancel request' }).click();
  expect((await calls(page)).at(-1)).toBe('cancel');

  const viewOnly = await open(page, 'approval-view-only');
  await expect(viewOnly.getByRole('button')).toHaveCount(0);
});

test("a subagent's hold names the subagent and answers like any other", async ({
  page,
}) => {
  const card = await open(page, 'approval-subagent');
  await expect(card.locator('[data-permission-subagent]')).toBeVisible();
  await card.getByRole('button', { name: 'Allow once', exact: true }).click();
  expect((await calls(page)).at(-1)).toBe('approve');

  const waiting = await open(page, 'approval-subagent-waiting');
  await expect(waiting.locator('[data-permission-subagent]')).toBeVisible();
  await expect(
    waiting.locator('[data-permission-approval="waiting"]')
  ).toBeVisible();

  const own = await open(page, 'approval-approver');
  await expect(own.locator('[data-permission-subagent]')).toHaveCount(0);

  const app = await open(page, 'held-call-subagent');
  await expect(app.locator('[data-tool-approval-subagent]')).toBeVisible();
  await app.getByRole('button', { name: 'Approve', exact: true }).click();
  expect((await calls(page)).at(-1)).toBe('approve');
});

test('an answered hold says how it ended', async ({ page }) => {
  for (const [state, status] of [
    ['outcome-denied', 'denied'],
    ['outcome-allowed-once', 'approved'],
    ['outcome-allowed-session', 'approved'],
    ['outcome-cancelled', 'cancelled'],
    ['outcome-expired', 'expired'],
  ] as const) {
    const fixture = await open(page, state);
    await expect(
      fixture.locator(`[data-permission-outcome="${status}"]`)
    ).toBeVisible();
  }
});

test('a blocked program sums up what was denied and links to settings', async ({
  page,
}) => {
  const card = await open(page, 'blocked');
  await expect(card.locator('[data-method]')).toHaveCount(0);
  await card.getByRole('button', { name: 'Edit permissions' }).click();
  expect((await calls(page)).at(-1)).toBe('edit-permissions');
});

test('a declined program is one row', async ({ page }) => {
  const fixture = await open(page, 'declined');
  await expect(
    fixture.locator('[data-permission-declined="denied"]')
  ).toBeVisible();
});

test('a permissions program opens to its sdk and module', async ({ page }) => {
  const fixture = await open(page, 'program');
  const row = fixture.locator('[data-code-execution-program]');
  await row.getByRole('button').first().click();
  await expect(row.locator('[data-what-will-run]')).toBeVisible();
});

test('ShowPermissions lists each target and links to settings', async ({
  page,
}) => {
  const card = await open(page, 'show');
  await expect(card.locator('[data-state]')).toHaveCount(5);
  await card.getByRole('button', { name: 'Edit permissions' }).click();
  expect((await calls(page)).at(-1)).toBe('edit-permissions');
});

test('a proposal applies the Proposed column as edited', async ({ page }) => {
  const card = await open(page, 'proposal-tasks');
  await card.getByRole('button', { name: /Delete/ }).click();
  await page.getByRole('option', { name: 'Ask' }).click();
  await card.getByRole('button', { name: 'Apply changes' }).click();
  expect((await calls(page)).at(-1)).toBe('apply:allow,ask');
  await expect(
    card.locator('[data-permission-proposal="applied"]')
  ).toBeVisible();
  await expect(card.getByRole('button', { name: 'Apply changes' })).toHaveCount(
    0
  );
});

test('denying a proposal collapses it', async ({ page }) => {
  const card = await open(page, 'proposal-channels');
  await card.getByRole('button', { name: 'Deny' }).click();
  expect((await calls(page)).at(-1)).toBe('deny-proposal');
  await expect(
    card.locator('[data-permission-proposal="not_changed"]')
  ).toBeVisible();
});

test('only the owner can answer a proposal', async ({ page }) => {
  const card = await open(page, 'proposal-not-owner');
  await expect(card.getByRole('button')).toHaveCount(0);
});

test('a single-method row names its entity and action, with the key beneath', async ({
  page,
}) => {
  const show = await open(page, 'show');
  const row = show.locator('[data-state]').last();
  await expect(row).toContainText('Tasks');
  await expect(row).toContainText('Task.rename');
  await expect(row).toContainText('Write');
  const proposal = await open(page, 'proposal-method');
  await expect(proposal).toContainText('Tasks');
  await expect(proposal).toContainText('Task.delete');
  await expect(proposal).toContainText('Delete');
});
