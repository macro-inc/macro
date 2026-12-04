import { expect, type Locator, type Page, test } from '@playwright/test';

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

  // Invite agent opens the agent creator.
  await page.getByRole('button', { name: 'Invite agent' }).click();
  await expect(page.getByTestId('selected')).toHaveText(/^agent-draft-/);
});

test('the sidebar search filters teammates by name', async ({ page }) => {
  const { list } = await open(page, '?search=fl');

  await expect(list.locator('[data-teammate-agent]')).toHaveCount(1);
  await expect(
    list.getByRole('button', { name: 'Flo', exact: true })
  ).toBeVisible();
});

test('+ opens an agent being invited as a row above the teammates', async ({
  page,
}) => {
  const { errors, list } = await open(page);
  const count = page.locator('[data-teammate-agents] .tabular-nums').first();
  const teammates = Number(await count.textContent());
  await page.getByRole('button', { name: 'Invite agent' }).click();

  const draft = list.locator('[data-agent-draft]');
  await expect(draft).toHaveCount(1);
  // Not one of the team's agents until it is added.
  await expect(count).toHaveText(String(teammates));
  await expect(draft).toContainText('New agent');
  await expect(draft).toContainText('Not added yet');
  await expect(
    draft.getByRole('button', { name: 'New agent', exact: true })
  ).toHaveAttribute('aria-current', 'page');
  expect(
    await list
      .locator('[data-agent-draft], [data-teammate-agent]')
      .first()
      .getAttribute('data-agent-draft')
  ).toMatch(/^agent-draft-/);

  // Named as it is typed, and + again reopens the same one.
  await page.evaluate(() => window.agentDraft.name('Juno'));
  await expect(draft).toContainText('Juno');
  const shots = process.env.TEAMMATE_AGENTS_SCREENSHOT_DIR;
  if (shots) await page.screenshot({ path: `${shots}/agent-draft-row.png` });
  await page.getByRole('button', { name: 'Invite agent' }).click();
  await expect(draft).toHaveCount(1);

  // Its X ends it at once; + starts a new one.
  await draft.getByRole('button', { name: 'Dismiss Juno' }).click();
  await expect(draft).toHaveCount(0);
  await page.getByRole('button', { name: 'Invite agent' }).click();
  await expect(draft).toHaveCount(1);
  await page.evaluate(() => window.agentDraft.name('Juno'));

  // Added, it opens the agent's DM until a teammate's row has that DM.
  await page.evaluate(() => window.agentDraft.add('dm-juno'));
  await expect(count).toHaveText(String(teammates + 1));
  await draft.getByRole('button', { name: 'Juno', exact: true }).click();
  await expect(page.getByTestId('selected')).toHaveText('dm-juno');
  expect(errors).toEqual([]);
});

test("an owner removes a teammate from its row's ⋯; its open DM stays @phone", async ({
  page,
}) => {
  const { errors, list } = await open(page);
  const phone = test.info().project.name === 'phone';
  const press = (target: Locator) => (phone ? target.tap() : target.click());

  await press(list.getByRole('button', { name: 'Bo', exact: true }));
  await expect(page.getByTestId('selected')).toHaveText('dm-bo');

  // On hover or focus on desktop, always on touch.
  const more = list.getByRole('button', { name: 'Actions for Bo' });
  if (!phone)
    await list.getByRole('button', { name: 'Bo', exact: true }).hover();
  await expect(more).toBeVisible();
  await press(more);
  await press(page.getByRole('menuitem', { name: 'Remove agent' }));

  // The confirmation Members' ⋯ asks with.
  const confirm = page.getByRole('dialog').filter({ hasText: 'Remove Bo?' });
  await expect(confirm).toContainText("This can't be undone.");
  await press(confirm.getByRole('button', { name: 'Remove', exact: true }));
  await expect(confirm).toBeHidden();

  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'teammateRemovals')))
    .toEqual(['macro|bo-agent@example.test']);
  await expect(
    list.locator('[data-teammate-agent="macro|bo-agent@example.test"]')
  ).toHaveCount(0);
  await expect(page.getByTestId('selected')).toHaveText('dm-bo');
  expect(errors).toEqual([]);
});

test('a member gets no ⋯ on teammate rows', async ({ page }) => {
  const { list } = await open(page, '?role=member');

  await expect(list.locator('[data-teammate-agent]')).toHaveCount(5);
  await expect(list.getByRole('button', { name: /^Actions for / })).toHaveCount(
    0
  );
});
