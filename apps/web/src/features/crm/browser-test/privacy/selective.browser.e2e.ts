import { expect, type Page, test } from '@playwright/test';

// Synthetic owner data; exercise the real settings, query and decision layers.
test.beforeEach(async ({ page }) => {
  await page.route('**/*', (route) =>
    ['fetch', 'xhr'].includes(route.request().resourceType())
      ? route.fulfill({
          status: 503,
          contentType: 'application/json',
          body: '{}',
        })
      : route.continue()
  );
  await page.route('https://**', (route) => route.abort());
  await page.routeWebSocket('**/*', (socket) => socket.close());
});

async function openSettings(page: Page, query: string) {
  await page.goto(query);
  // The fixture dynamically imports the shared app graph after Prism.
  await expect(page.getByTestId('policy-calls')).toBeAttached({
    timeout: 30_000,
  });
}

test('read-only overview, aligned rule kinds, automatic validation and verified history', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing');
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toBeVisible();
  const calls = page.getByTestId('policy-calls');
  await expect(calls).not.toContainText('replace');
  await expect(calls).not.toContainText('validate');
  await expect(page.getByText(/Updated by your agent/i)).toBeVisible();
  const company = page.getByText('Company', { exact: true });
  const description = page.getByText(
    'Current company domains only. Add people with contact rules.',
    { exact: true }
  );
  await description.scrollIntoViewIfNeeded();
  const labelBox = await company.boundingBox();
  const descriptionBox = await description.boundingBox();
  expect(labelBox).toBeTruthy();
  expect(descriptionBox).toBeTruthy();
  expect(labelBox!.y).toBeLessThan(descriptionBox!.y + descriptionBox!.height);
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await expect(
    page.getByRole('button', { name: 'Validate', exact: true })
  ).toHaveCount(0);
  const draft = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  await expect(draft).toHaveValue(
    /^\{\n {2}"schema_version": 1,\n {2}"include": \[/
  );
  await draft.fill(JSON.stringify(JSON.parse(await draft.inputValue())));
  await page
    .getByRole('button', { name: 'Save and share', exact: true })
    .click();
  await expect(
    page.getByRole('status').filter({ hasText: /saved/ })
  ).toBeVisible();
  await expect(draft).toHaveValue(
    /^\{\n {2}"schema_version": 1,\n {2}"include": \[/
  );
  const sequence: string[] = JSON.parse((await calls.textContent()) ?? '[]');
  expect(sequence).toContain('validate');
  expect(sequence).toContain('replace');
  expect(sequence.indexOf('validate')).toBeLessThan(
    sequence.indexOf('replace')
  );
  await page.getByRole('button', { name: 'CRM', exact: true }).last().click();
  await page.getByRole('button', { name: 'History', exact: true }).click();
  await expect(page.getByText(/your agent/i)).toBeVisible();
  await expect(page.getByText(/You ·/).first()).toBeVisible();
  await page
    .getByRole('button', { name: 'View rules', exact: true })
    .first()
    .click();
  await expect(page.locator('pre')).toContainText('schema_version');
  await expect(
    page.getByRole('textbox', { name: 'Sharing rules JSON' })
  ).toHaveCount(0);
});

test('keeps the open sharing draft through CRM access retirement', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&retirement');
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  const draft = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const edited =
    '{"schema_version":1,"include":[{"kind":"domain","domain":"draft.example.com"}]}';
  await draft.fill(edited);
  await page.getByRole('button', { name: 'Retire CRM cache' }).click();
  await expect(page.getByTestId('retirement-complete')).toHaveText('true');
  await expect(draft).toHaveValue(edited);
  await expect(page.getByTestId('policy-calls')).not.toContainText('replace');
});

for (const pending of ['policy-pending', 'policy-flag-pending']) {
  test(`${pending} retains the overview layout`, async ({ page }) => {
    await openSettings(page, `/?selective-settings&contributing&${pending}`);
    const loading = page.getByRole('status').filter({
      hasText: 'Loading email settings…',
    });
    await expect(loading).toBeVisible();
    await expect(page.locator('[data-settings-page]')).toBeVisible();
    await expect(
      page.getByText(
        'Manage email sharing and shape your team’s deal pipeline.'
      )
    ).toBeVisible();
    expect(
      await loading.evaluate((element) =>
        Boolean(element.closest('[data-settings-page]'))
      )
    ).toBe(true);
    if (pending === 'policy-pending') {
      await page.getByRole('button', { name: 'Finish policy load' }).click();
      await expect(
        page.getByRole('heading', { name: 'Sharing rules', exact: true })
      ).toBeVisible();
    }
  });
}

test('pending exclusions do not appear empty while sharing rules are available', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&privacy-pending');
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toBeVisible();
  await expect(page.getByText('Loading email settings…')).toBeVisible();
  await expect(page.getByText('No domains blocked.')).toHaveCount(0);
  await expect(
    page.getByRole('textbox', { name: 'Domain to block for the team' })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Finish privacy load' }).click();
  await expect(
    page.getByText('team.example.com', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('personal.example.com', { exact: true })
  ).toBeVisible();
});

test('failed exclusions offer retry without claiming an empty blocklist', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&privacy-retry');
  await expect(
    page.getByText('Email settings could not be loaded.')
  ).toBeVisible();
  await expect(page.getByText('No domains blocked.')).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(
    page.getByText('team.example.com', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('personal.example.com', { exact: true })
  ).toBeVisible();
});

test('a failed exclusion refresh retains the last known blocklists', async ({
  page,
}) => {
  await openSettings(
    page,
    '/?selective-settings&contributing&privacy-refresh-failed'
  );
  await page
    .getByRole('textbox', { name: 'Domain to block for the team' })
    .fill('added.example.com');
  await page
    .getByRole('button', { name: 'Add domain', exact: true })
    .first()
    .click();
  await expect(
    page.getByText('Email settings could not be loaded.')
  ).toBeVisible();
  await expect(
    page.getByText('team.example.com', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('added.example.com', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('personal.example.com', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Retry', exact: true })
  ).toBeVisible();
  await expect(page.getByText('No domains blocked.')).toHaveCount(0);
});

test('a conflict retains the draft until the member inspects and accepts current rules', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&conflict');
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  const draft = page.getByRole('textbox', { name: 'Sharing rules JSON' });
  const json =
    '{"schema_version":1,"include":[{"kind":"domain","domain":"draft.example.com"}]}';
  await draft.fill(json);
  const save = page.getByRole('button', {
    name: 'Save and share',
    exact: true,
  });
  await save.click();
  await expect(
    page.getByRole('heading', { name: 'Sharing changed since you opened this' })
  ).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(draft).toHaveValue(json);
  await expect(save).toBeDisabled();
  const sequence: string[] = JSON.parse(
    (await page.getByTestId('policy-calls').textContent()) ?? '[]'
  );
  expect(sequence.filter((call) => call === 'replace')).toHaveLength(1);
  await page
    .getByRole('button', { name: 'View current rules', exact: true })
    .click();
  await expect(
    page.getByText('partner.example.com', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: /I reviewed these rules/ }).click();
  await expect(draft).toHaveValue(json);
  await expect(save).toBeEnabled();
  await save.click();
  await expect(
    page.getByRole('status').filter({ hasText: /saved/ })
  ).toBeVisible();
  await expect(draft).toHaveValue(JSON.stringify(JSON.parse(json), null, 2));
});

test('limit refusals stay inline and do not save', async ({ page }) => {
  await openSettings(page, '/?selective-settings&contributing&limit');
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await page
    .getByRole('button', { name: 'Save and share', exact: true })
    .click();
  await expect(page.getByRole('alert')).toHaveText(
    'Rule discovery limit exceeded: 2000 addresses.'
  );
  await expect(page.getByTestId('policy-calls')).not.toContainText('replace');
});

test('a long blocked domain wraps beside Remove, lined up with short rows', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&long-domain&admin');
  const long = 'regional-sales-office.north-america.example.com';
  for (const [title, short] of [
    ['Blocked domains', 'team.example.com'],
    ['My blocked domains', 'personal.example.com'],
  ]) {
    const section = page
      .getByRole('heading', { name: title, exact: true })
      .locator('xpath=ancestor::section');
    await expect(
      section.getByRole('button', { name: `Remove ${short}`, exact: true })
    ).toBeVisible();
    // Both rows in one frame, so the phone sheet's opening animation moves
    // them together.
    const rows = () =>
      section.evaluate(
        (node, domains) =>
          domains.map((domain) => {
            const label = [...node.querySelectorAll('*')].find(
              (element) =>
                element.childElementCount === 0 &&
                element.textContent?.trim() === domain
            );
            const remove = node.querySelector(
              `button[aria-label="Remove ${domain}"]`
            );
            if (!label || !remove) return undefined;
            const l = label.getBoundingClientRect();
            const r = remove.getBoundingClientRect();
            return {
              labelRight: l.right,
              labelBottom: l.bottom,
              x: r.x,
              y: r.y,
            };
          }),
        [long, short]
      );
    await expect
      .poll(async () => {
        const [a, b] = await rows();
        return (
          !!a &&
          !!b &&
          // Beside the domain, not on a line of its own below it.
          a.x >= a.labelRight &&
          a.y < a.labelBottom &&
          b.x >= b.labelRight &&
          b.y < b.labelBottom &&
          Math.abs(a.x - b.x) < 1
        );
      })
      .toBe(true);
  }
});

test('gate off retains selected rules, history and single-action withdrawal', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&policy-gate-off');
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Edit JSON', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toBeEnabled();
  const contribution = page
    .getByText('Primary mailbox · Selected by rules', { exact: true })
    .locator('xpath=ancestor::section');
  await expect(
    contribution.getByText(
      'Stopping withdraws your email from CRM. You can then remove the companies and people only your mailbox added.',
      { exact: true }
    )
  ).toBeVisible();
  await contribution
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await expect(page.getByTestId('last-change')).toHaveText(
    '{"action":"set_consent","enabled":false}'
  );
});

test('stopping after an unsaved edit is not a change made elsewhere', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing');
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
  await page.getByRole('button', { name: 'CRM', exact: true }).last().click();
  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await page.getByRole('button', { name: 'Back to CRM', exact: true }).click();
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('heading', { name: 'Sharing changed since you opened this' })
  ).toHaveCount(0);
});

test('a disconnected mailbox connects without enabling selected sharing', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&disconnected');
  await expect(page.getByText('No email connected')).toBeVisible();
  const connect = page.getByRole('button', {
    name: 'Connect email',
    exact: true,
  });
  await connect.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText('member@example.com')).toBeVisible();
  await expect(connect).toHaveCount(0);
  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Review both blocked-domain lists below before you share.', {
      exact: true,
    })
  ).toBeVisible();
  await expect(page.getByTestId('policy-calls')).not.toContainText('replace');
  await expect(page.getByTestId('last-change')).toHaveText('');
});

test('gate off preserves the legacy all-mail settings', async ({ page }) => {
  await openSettings(
    page,
    '/?selective-settings&contributing&policy-gate-off&all-mail'
  );
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toHaveCount(0);
});

test('unavailable policy prevents enabling sharing and retains withdrawal', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&policy-unavailable');
  await expect(
    page.getByRole('button', { name: 'Share my emails with CRM', exact: true })
  ).toBeDisabled();
  await expect(page.getByTestId('last-change')).toBeEmpty();
  await openSettings(
    page,
    '/?selective-settings&policy-unavailable&contributing'
  );
  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await expect(page.getByTestId('last-change')).toContainText(
    '"enabled":false'
  );
});

test('preview is explicit, count-only and never activates sharing', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&contributing&partial');
  await page
    .getByRole('button', { name: 'Preview counts', exact: true })
    .click();
  await expect(page.getByTestId('policy-calls')).not.toContainText(
    'start-preview'
  );
  await page.getByRole('button', { name: 'Run preview', exact: true }).click();
  await expect(page.getByText('At least 214', { exact: true })).toBeVisible();
  const calls = page.getByTestId('policy-calls');
  const before: string[] = JSON.parse((await calls.textContent()) ?? '[]');
  await page
    .getByRole('button', { name: 'Refresh counts', exact: true })
    .click();
  await expect(calls).not.toHaveText(JSON.stringify(before));
  const after: string[] = JSON.parse((await calls.textContent()) ?? '[]');
  expect(after.filter((call) => call === 'preview').length).toBeGreaterThan(
    before.filter((call) => call === 'preview').length
  );
  await expect(page.getByTestId('policy-calls')).not.toContainText('replace');
});

test('CRM settings shows one team domain list and the personal list', async ({
  page,
}) => {
  await openSettings(page, '/?selective-settings&admin');
  await expect(page.getByText('Blocked domains', { exact: true })).toHaveCount(
    1
  );
  await expect(
    page.getByRole('heading', { name: 'My blocked domains', exact: true })
  ).toHaveCount(1);
  await expect(page.getByText(/blacklist/i)).toHaveCount(0);
  await expect(
    page.getByRole('switch', { name: 'Keep personal emails out' })
  ).toBeAttached();
});

test('settings search opens the current blocked domains control', async ({
  page,
  isMobile,
}) => {
  await openSettings(page, '/?selective-settings&admin');
  if (isMobile)
    await page
      .getByRole('button', { name: 'Back to settings', exact: true })
      .click();
  const search = page.getByRole('searchbox', {
    name: 'Search settings',
    exact: true,
  });
  await search.fill('team crm');
  await expect(page.getByText('Team CRM', { exact: true })).toHaveCount(0);
  await search.fill('blocked domains');
  await page.getByRole('button', { name: /Blocked domains/ }).click();
  await expect(
    page.locator('[data-settings-target="blocked-domains"]')
  ).toBeFocused();
});
