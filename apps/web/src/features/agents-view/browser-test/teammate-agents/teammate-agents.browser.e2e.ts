import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/agents-view/browser-test/teammate-agents/';

async function open(page: Page, query = '') {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') console.log('[page]', message.text());
  });
  await page.goto(`${fixture}${query}`);
  const list = page.getByRole('navigation', { name: 'Your agent teammates' });
  await expect(list).toBeVisible();
  return { errors, list };
}

test('lists teammates newest first with their badge and line, five then more', async ({
  page,
}) => {
  const { errors, list } = await open(page);
  const rows = list.locator('[data-teammate-agent]');

  await expect(rows).toHaveCount(5);
  expect(
    await rows.evaluateAll((elements) =>
      elements.map((element) => element.getAttribute('data-teammate-agent'))
    )
  ).toEqual(
    ['cy', 'bo', 'ada', 'gus', 'flo'].map(
      (name) => `macro|${name}-agent@example.test`
    )
  );
  await expect(rows.nth(0)).toHaveAttribute('data-presence', 'working');
  await expect(rows.nth(0)).toContainText('Drafting the release notes');
  await expect(rows.nth(1)).toHaveAttribute('data-presence', 'waiting');
  await expect(rows.nth(1)).toContainText('Closed three support tickets');
  await expect(rows.nth(2)).toHaveAttribute('data-presence', 'online');
  await expect(rows.nth(2)).toContainText('Sent the November close');
  await expect(rows.nth(3)).toContainText("Gus's job");

  await page.getByText('2 more').click();
  await expect(rows).toHaveCount(7);
  await expect(rows.nth(5)).toHaveAttribute('data-presence', 'settingUp');
  await expect(rows.nth(5)).toContainText('Setting up');
  await expect(rows.nth(6)).toHaveAttribute('data-presence', 'offline');
  await expect(rows.nth(6)).toContainText('Offline');
  await page.getByText('Show fewer').click();
  await expect(rows).toHaveCount(5);

  await expect(
    page.getByRole('button', { name: 'Invite agent' })
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test('a row opens the teammate DM and reads as selected', async ({ page }) => {
  const { list } = await open(page);

  await list.getByRole('button', { name: 'Bo', exact: true }).click();

  await expect(page.getByTestId('selected')).toHaveText('dm-bo');
  await expect(
    list.getByRole('button', { name: 'Bo', exact: true })
  ).toHaveAttribute('aria-current', 'page');

  // A teammate without a DM yet is opened by its account, which makes one.
  await list.getByRole('button', { name: 'Cy', exact: true }).click();
  await expect(page.getByTestId('selected')).toHaveText(
    'teammate:macro|cy-agent@example.test'
  );

  // Invite agent opens the agent creator's draft conversation.
  await page.getByRole('button', { name: 'Invite agent' }).click();
  await expect(page.getByTestId('selected')).toHaveText(/^agent-draft-/);
});

test('the sidebar search filters teammates by name', async ({ page }) => {
  const { list } = await open(page, '?search=fl');

  await expect(list.locator('[data-teammate-agent]')).toHaveCount(1);
  await expect(list.getByRole('button', { name: 'Flo' })).toBeVisible();
});
