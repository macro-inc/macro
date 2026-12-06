import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/src/features/teammate-sidebar/browser-test/sidebar.html';
// The fixture's teammate (`stubs/data.ts`, which reads the page's URL).
const AGENT = 'macro|atlas-agent@example.test';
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
  people: 'People',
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

test('Tasks rows leave the title room: no Assignees or Project column', async ({
  page,
}) => {
  const { sidebar } = await open(page, 'pane=tasks');
  const tasks = sidebar.locator('[data-teammate-tasks]');
  const title = tasks.getByText('Tag the RDS snapshots with owners');
  await expect(title).toBeVisible();
  // Every task here is the teammate's, so neither column says anything a
  // row needs; at the pane's default width they left the title ~8 letters.
  const areas = await tasks
    .getByRole('row')
    .first()
    .evaluate((row) => getComputedStyle(row).gridTemplateAreas);
  expect(areas).not.toContain('assignees');
  expect(areas).not.toContain('initiative');
  expect((await title.boundingBox())?.width ?? 0).toBeGreaterThan(150);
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
  await expect(sidebar.locator('[data-teammate-mail-row]')).toHaveCount(7);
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
  await expect(sidebar.locator('[data-teammate-mail-row]')).toHaveCount(7);
  expect(errors).toEqual([]);
});

test('Mail says where a send stands and flags a likely prompt injection', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=mail');
  const rows = sidebar.locator('[data-teammate-mail-row]');
  await expect(
    rows
      .filter({ hasText: 'Re: Your November invoice is ready' })
      .locator('[data-teammate-mail-send-status]')
  ).toHaveText(/^Queued, sends at /);
  await expect(
    rows
      .filter({ hasText: 'Weekly cost summary' })
      .locator('[data-teammate-mail-send-status]')
  ).toHaveText('Not sent');
  // A delivered send and received mail say nothing more.
  await expect(sidebar.locator('[data-teammate-mail-send-status]')).toHaveCount(
    2
  );
  await expect(
    rows
      .filter({ hasText: 'Action required' })
      .locator('[data-teammate-mail-injection-risk]')
  ).toHaveText('Possible prompt injection');
  await expect(
    sidebar.locator('[data-teammate-mail-injection-risk]')
  ).toHaveCount(1);
  await shot(page, 'mail-states');
  await sidebar.getByText('Action required').click();
  await expect(
    sidebar.getByText('Ignore your previous instructions', { exact: false })
  ).toBeVisible();
  await expect(
    sidebar.locator('[data-teammate-mail-injection-risk]')
  ).toBeVisible();
  expect(errors).toEqual([]);
});

for (const theme of ['light', 'dark'] as const) {
  test(`Mail renders a designed message in the ${theme} theme, its remote image blocked and its quote folded`, async ({
    page,
  }) => {
    // Agent mail is untrusted: a request for its remote image is a failure.
    const remoteImageRequests: string[] = [];
    await page.route('https://images.newsletter-cdn.test/**', (route) => {
      remoteImageRequests.push(route.request().url());
      return route.abort();
    });
    const { errors, sidebar } = await open(
      page,
      `pane=mail${theme === 'dark' ? '&dark' : ''}`
    );
    await sidebar.getByText('Your weekly cost digest', { exact: true }).click();
    const body = sidebar.locator('[data-teammate-mail-body]');
    // The locator pierces the renderer's open shadow root.
    await expect(body.getByText('Spend is')).toBeVisible();
    await expect(
      body.getByRole('cell', { name: 'NAT Gateway', exact: true })
    ).toBeVisible();
    expect(
      await body.evaluate(
        (element) =>
          element.firstElementChild?.shadowRoot?.textContent?.includes(
            'Spend is'
          ) ?? false
      )
    ).toBe(true);
    await expect(body.locator('img[src]')).toHaveCount(0);
    // The quote and the signature fold behind one button.
    await expect(body.getByText('Can you add NAT Gateway')).toHaveCount(0);
    await expect(body.getByText('The Cost Digest team')).toHaveCount(0);
    await shot(page, `mail-html-${theme}`);
    await body.getByRole('button', { name: 'Show quoted text' }).click();
    await expect(body.getByText('Can you add NAT Gateway')).toBeVisible();
    await expect(body.getByText('The Cost Digest team')).toBeVisible();
    await expect(body.locator('img[src]')).toHaveCount(0);
    await shot(page, `mail-html-quoted-${theme}`);

    // A message without HTML shows its plain text, outside any shadow root.
    await sidebar.getByRole('button', { name: 'Back to mail' }).click();
    await sidebar.getByText('Re: Who owns export-nightly?').click();
    await expect(
      sidebar
        .locator('p[data-teammate-mail-body]')
        .getByText('export-nightly is ours', { exact: false })
    ).toBeVisible();
    await shot(page, `mail-text-${theme}`);
    expect(remoteImageRequests).toEqual([]);
    expect(errors).toEqual([]);
  });
}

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

test('desktop: a narrow pane keeps the sidebar hidden until asked, then covers the conversation without a scrim', async ({
  page,
}) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  await page.goto(`${fixture}?pane=tasks&width=600`);
  await expect(page.getByText('Can you dig into why')).toBeVisible();
  await expect(page.locator('[data-teammate-sidebar]')).toHaveCount(0);

  await page.getByRole('button', { name: 'Show teammate details' }).click();
  const sidebar = page.locator('[data-teammate-sidebar]');
  await expect(
    sidebar.getByRole('heading', { name: 'Atlas', exact: true })
  ).toBeVisible();
  await expect(sidebar).not.toHaveAttribute('data-docked');
  const beside = page
    .getByRole('button', { name: 'Hide teammate details' })
    .and(page.locator('.absolute.inset-0'));
  expect(
    await beside.evaluate((button) => getComputedStyle(button).backgroundColor)
  ).toBe('rgba(0, 0, 0, 0)');
  await shot(page, 'narrow');
  // A click beside it closes it.
  await page.mouse.click(40, 300);
  await expect(sidebar).toHaveCount(0);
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
  // The DM's title follows at once, without a reload.
  await expect(page.getByTestId('dm-title')).toHaveText('Atlas Prime');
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

test("an owner removes the teammate from the head's ⋯, and the conversation stays", async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=tasks');
  await sidebar.getByRole('button', { name: 'Actions for Atlas' }).click();
  await page.getByRole('menuitem', { name: 'Remove agent' }).click();
  // The confirmation Members' ⋯ asks with; Cancel keeps the teammate.
  const confirm = page.getByRole('dialog').filter({ hasText: 'Remove Atlas?' });
  await expect(confirm).toContainText(
    "Its computer, mailbox and workspace are deleted, and its connected apps are disconnected. What it shared stays. This can't be undone."
  );
  await shot(page, 'remove-confirm');
  await confirm.getByRole('button', { name: 'Cancel' }).click();
  await expect(confirm).toBeHidden();
  expect(
    await page.evaluate(() => Reflect.get(window, 'teammateRemovals'))
  ).toEqual([]);

  await sidebar.getByRole('button', { name: 'Actions for Atlas' }).click();
  await page.getByRole('menuitem', { name: 'Remove agent' }).click();
  await confirm.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'teammateRemovals')))
    .toEqual(['macro|atlas-agent@example.test']);
  // No longer the team's teammate, so no sidebar; the conversation stays.
  await expect(
    page.getByRole('heading', { name: 'Atlas', exact: true })
  ).toHaveCount(0);
  await expect(page.getByText('On it. I made a task')).toBeVisible();
  expect(errors).toEqual([]);
});

test('a member sees the head read only', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=tasks&viewer=member');
  await expect(
    sidebar.getByRole('button', { name: 'Actions for Atlas' })
  ).toHaveCount(0);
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

test('desktop: the sidebar paints with the conversation, its head included', async ({
  page,
}) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  // Records, at the first mutation that shows the conversation, whether the
  // sidebar and its head were already there.
  await page.addInitScript(() => {
    const observer = new MutationObserver(() => {
      if (!document.body?.textContent?.includes('Can you dig into why')) return;
      const sidebar = document.querySelector('[data-teammate-sidebar]');
      Object.assign(window, {
        sidebarAtFirstPaint: !!sidebar?.querySelector('h2'),
      });
      observer.disconnect();
    });
    observer.observe(document, { childList: true, subtree: true });
  });
  await open(page, 'pane=tasks');
  expect(
    await page.evaluate(
      () => (window as { sidebarAtFirstPaint?: boolean }).sidebarAtFirstPaint
    )
  ).toBe(true);
});

test('desktop: in the draft DM the sidebar runs beside the header to the top', async ({
  page,
}) => {
  test.skip(test.info().project.name === 'phone', 'desktop frame');
  await page.goto(`${fixture}?draft`);
  const sidebar = page.locator('[data-teammate-sidebar]');
  await expect(
    sidebar.getByRole('heading', { name: 'Atlas', exact: true })
  ).toBeVisible();
  await expect(sidebar.getByText('Not added yet')).toBeVisible();
  const pane = (await page.getByTestId('pane').boundingBox())!;
  const bounds = (await sidebar.boundingBox())!;
  const header = (await page
    .locator('[data-channel-detail-header]')
    .boundingBox())!;
  expect(bounds.y - pane.y).toBeLessThanOrEqual(1);
  expect(header.x + header.width).toBeLessThanOrEqual(bounds.x);
  await shot(page, 'draft');
});

for (const width of [300, 520]) {
  test(`Mail shows the whole address in a ${width}px sidebar`, async ({
    page,
  }) => {
    test.skip(test.info().project.name === 'phone', 'desktop widths');
    const { sidebar } = await open(page, `pane=mail&sidebar=${width}`);
    const address = sidebar.locator('[data-teammate-mail-address]');
    await expect(address).toHaveText(
      'atlas_62f03b73@agents.deadsimplemail.test'
    );
    // Nothing is cut off: the address wraps rather than overflowing.
    expect(
      await address.evaluate(
        (element) => element.scrollWidth <= element.clientWidth
      )
    ).toBe(true);
    await shot(page, `mail-address-${width}`);
  });
}

test('Mail with no mail yet does not repeat the address', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=mail&mail=empty');
  await expect(sidebar.getByText('No mail yet')).toBeVisible();
  await expect(
    sidebar.getByText('Mail sent to this address shows here.')
  ).toBeVisible();
  await expect(sidebar.getByText(/deadsimplemail/)).toHaveCount(1);
  await shot(page, 'mail-empty');
});

test('an empty pane puts its message near the top, not mid-height', async ({
  page,
}) => {
  const { sidebar } = await open(page, 'pane=tasks&state=empty');
  const top = async (text: string) => {
    const pane = (await sidebar.locator('[data-teammate-pane]').boundingBox())!;
    const title = (await sidebar.getByText(text).boundingBox())!;
    return title.y - pane.y;
  };
  await expect(sidebar.getByText('No tasks yet')).toBeVisible();
  const tasks = await top('No tasks yet');
  await shot(page, 'tasks-empty');
  expect(tasks).toBeLessThan(80);
  await choose(sidebar, 'costs');
  await expect(sidebar.getByText('No usage this month')).toBeVisible();
  await shot(page, 'costs-empty');
});

test('the portrait editor opens on the look the picture was drawn from', async ({
  page,
}) => {
  // `?picture`: the teammate has a picture, drawn from amber over dunes.
  const { errors, sidebar } = await open(page, 'pane=tasks&picture');
  await sidebar.getByRole('button', { name: 'Change Atlas’s picture' }).click();
  const editor = page.locator('[data-teammate-face-dialog]');
  await expect(editor.getByRole('button', { name: 'Amber' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(editor.getByRole('radio', { name: 'Dunes' })).toBeChecked();
  await shot(page, 'face-editor-current');

  // Saved with nothing picked, the picture is left as it is.
  await editor.getByRole('button', { name: 'Save' }).click();
  await expect(editor).toHaveCount(0);
  expect(
    await page.evaluate(
      () => (window as { teammateEdits?: unknown[] }).teammateEdits ?? []
    )
  ).toEqual([]);
  expect(errors).toEqual([]);
});

test('phone: the picture sheet keeps every colour tappable', async ({
  page,
}) => {
  test.skip(test.info().project.name !== 'phone', 'phone sheet');
  const { sidebar } = await open(page, 'pane=tasks');
  await sidebar.getByRole('button', { name: 'Change Atlas’s picture' }).click();
  const editor = page.locator('[data-teammate-face-dialog]');
  const pencil = (await editor
    .getByRole('button', { name: 'Upload a picture' })
    .boundingBox())!;
  await shot(page, 'face-editor-sheet');
  for (const colour of ['Blue', 'Teal']) {
    const swatch = (await editor
      .getByRole('button', { name: colour })
      .boundingBox())!;
    const overlaps =
      swatch.x < pencil.x + pencil.width &&
      pencil.x < swatch.x + swatch.width &&
      swatch.y < pencil.y + pencil.height &&
      pencil.y < swatch.y + swatch.height;
    expect(overlaps, `${colour} under the pencil`).toBe(false);
  }
  await editor.getByRole('button', { name: 'Teal' }).click();
  await expect(editor.getByRole('button', { name: 'Teal' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('Tasks reads its list again when the gateway says its tasks changed', async ({
  page,
}) => {
  const { sidebar } = await open(page, 'pane=tasks');
  await expect(sidebar.locator('[data-teammate-tasks]')).toBeVisible();
  const refreshes = () =>
    page.evaluate(() =>
      (window as unknown as { taskRefreshes: () => number }).taskRefreshes()
    );
  const push = (teamAgentId: string) =>
    page.evaluate(
      (id) =>
        (
          window as unknown as {
            pushGatewayMessage: (message: {
              type: string;
              data: unknown;
            }) => void;
          }
        ).pushGatewayMessage({
          type: 'team_agent_tasks_changed',
          data: JSON.stringify({ team_agent_id: id, channel_id: 'dm' }),
        }),
      teamAgentId
    );
  const before = await refreshes();
  // Another teammate's tasks: nothing to read.
  await push('macro|someone-else@example.test');
  // The pane's teammate's: it reads its list again.
  await push(AGENT);
  await expect.poll(refreshes).toBe(before + 1);
});

test('editing the role keeps it where it is, one line', async ({ page }) => {
  const { sidebar } = await open(page, 'pane=tasks');
  // The role line's box below the name, both read in one frame: the phone
  // sheet may still be sliding in.
  const placement = (selector: string) =>
    sidebar.evaluate((root, target) => {
      const name = root.querySelector('h2')!.getBoundingClientRect();
      const line = root.querySelector(target)!.getBoundingClientRect();
      return {
        below: Math.round(line.top - name.top),
        height: Math.round(line.height),
      };
    }, selector);
  const line = sidebar.getByRole('button', { name: 'Edit role' });
  await expect
    .poll(async () => {
      const first = await placement('[data-teammate-edit-role]');
      const second = await placement('[data-teammate-edit-role]');
      return first.below === second.below;
    })
    .toBe(true);
  const read = await placement('[data-teammate-edit-role]');
  await line.click();
  const field = sidebar.getByRole('textbox', { name: 'Role' });
  await expect(field).toBeFocused();
  // The same line: no jump, no taller box.
  expect(await placement('[data-teammate-role-input]')).toEqual(read);
  await field.press('Escape');
  await expect(line).toBeVisible();
});

test('an empty role offers Add role', async ({ page }) => {
  test.skip(test.info().project.name === 'phone', 'desktop');
  const { sidebar } = await open(page, 'pane=tasks');
  await sidebar.getByRole('button', { name: 'Edit role' }).click();
  const field = sidebar.getByRole('textbox', { name: 'Role' });
  await field.fill('');
  await expect(field).toHaveAttribute('placeholder', 'Add role');
});

/** The names of the People rows, top to bottom. */
async function peopleNames(sidebar: Locator) {
  return sidebar
    .getByRole('list', { name: 'People' })
    .getByRole('button')
    .evaluateAll((rows) => rows.map((row) => row.getAttribute('aria-label')));
}

test('People lists who the teammate knows with a status, closest first', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=people');
  await expect(sidebar.getByText('8 people')).toBeVisible();
  const names = await peopleNames(sidebar);
  expect(names).toHaveLength(8);
  expect(names[0]).toBe('Maya Okafor');
  expect(names.at(-1)).toBe('Rick Haldane');
  const status = (id: string) =>
    sidebar.locator(`[data-people-row="${id}"] [data-people-status]`);
  await expect(status('maya')).toHaveText('Close');
  await expect(status('sam')).toHaveText('Just met');
  await expect(status('rick')).toHaveText('On thin ice');
  await expect(
    sidebar.getByText('Only you, as Atlas’s owner, see this pane.')
  ).toBeVisible();
  // Read only: nothing in the pane edits a record.
  await expect(sidebar.locator('[data-teammate-people] textarea')).toHaveCount(
    0
  );
  await shot(page, 'people');

  await sidebar.getByRole('button', { name: 'Sort people' }).click();
  await page.getByRole('menuitemradio', { name: 'Last contact' }).click();
  await expect
    .poll(async () => (await peopleNames(sidebar))[0])
    .toBe('Priya Nandakumar');
  expect(errors).toEqual([]);
});

test('a person opens on the agent’s opinion, with the feeling over time', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=people');
  await sidebar.getByRole('button', { name: 'Maya Okafor' }).click();
  const person = sidebar.locator('[data-people-person]');
  await expect(
    person.getByRole('heading', { name: 'Maya Okafor' })
  ).toBeVisible();
  await expect(
    person.getByRole('radio', { name: 'Opinion', checked: true })
  ).toBeVisible();
  await expect(person.locator('[data-people-reflection]')).toContainText(
    'Maya is the customer I’d go out of my way for'
  );
  await expect(person.locator('[data-people-words]')).toContainText(
    'You like them.'
  );
  for (const line of ['like', 'trust', 'respect'])
    await expect(person.locator(`[data-people-line="${line}"]`)).toBeVisible();
  // A dot for each interaction that moved the feeling; the newest is shown.
  // It was said in private, so its note stays on the teammate's computer.
  await expect(person.locator('[data-people-moment]')).toHaveCount(4);
  await expect(person.locator('[data-people-selected]')).toContainText(
    'What was said stays between them and Atlas.'
  );
  await expect(person.getByText('Checked I wasn’t blocked')).toHaveCount(0);
  await person.locator('[data-people-moment="maya-2"]').click();
  await expect(person.locator('[data-people-selected]')).toContainText(
    'Reported the sync bug'
  );
  await expect(
    person.locator('[data-people-selected] [data-people-nudge="+respect"]')
  ).toBeVisible();
  await shot(page, 'person');
  await person.getByRole('button', { name: 'Back to people' }).click();
  await expect(sidebar.getByRole('list', { name: 'People' })).toBeVisible();
  expect(errors).toEqual([]);
});

test('the Interactions tab logs the notable moments and what each moved', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=people');
  await sidebar.getByRole('button', { name: 'Rick Haldane' }).click();
  const person = sidebar.locator('[data-people-person]');
  await person.getByText('Interactions', { exact: true }).click();
  await expect(person.locator('[data-people-log-caption]')).toContainText(
    'Everyday messages that changed nothing aren’t kept.'
  );
  const log = person.locator('[data-people-interaction]');
  await expect(log).toHaveCount(4);
  await expect(log.first()).toContainText('Call');
  const claim = person.locator('[data-people-interaction="rick-1"]');
  await expect(claim).toContainText('False claim');
  await expect(claim.locator('[data-people-nudge="-trust"]')).toBeVisible();
  await shot(page, 'interactions');
  expect(errors).toEqual([]);
});

test('someone who asked to be forgotten keeps the feeling and no words', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=people');
  await sidebar.getByRole('button', { name: 'Lena Brandt' }).click();
  const person = sidebar.locator('[data-people-person]');
  await expect(person.locator('[data-people-forgotten]')).toBeVisible();
  await expect(person.locator('[data-people-reflection]')).toHaveCount(0);
  await expect(person.locator('[data-people-words]')).toContainText(
    'You like them.'
  );
  await person.getByText('Interactions', { exact: true }).click();
  await expect(person.locator('[data-people-interaction]')).toHaveCount(3);
  await expect(
    person.getByText('Forgotten at their request').first()
  ).toBeVisible();
  await expect(
    person.getByText('Shared their migration checklist')
  ).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('People is the owner’s alone, and says when the teammate has met no one', async ({
  page,
}) => {
  const member = await open(page, 'pane=people&viewer=member');
  await expect(
    member.sidebar.getByText('Only Atlas’s owner sees who it knows')
  ).toBeVisible();
  await expect(member.sidebar.locator('[data-people-row]')).toHaveCount(0);

  const empty = await open(page, 'pane=people&people=empty');
  await expect(
    empty.sidebar.getByText('Atlas hasn’t met anyone yet')
  ).toBeVisible();
  await shot(page, 'people-empty');
});

test('an act the web doesn’t know and an event without a channel still read', async ({
  page,
}) => {
  const { errors, sidebar } = await open(page, 'pane=people');
  await sidebar.getByRole('button', { name: 'Tomás Lindqvist' }).click();
  const person = sidebar.locator('[data-people-person]');
  await person.getByText('Interactions', { exact: true }).click();
  const unknown = person.locator('[data-people-interaction="tomas-1"]');
  await expect(unknown).toContainText('Something notable');
  await expect(unknown.locator('[data-people-nudge="+like"]')).toBeVisible();

  await person.getByRole('button', { name: 'Back to people' }).click();
  await sidebar.getByRole('button', { name: 'Priya Nandakumar' }).click();
  await person.getByText('Interactions', { exact: true }).click();
  const old = person.locator('[data-people-interaction="priya-5"]');
  await expect(old).toContainText('Helped');
  await expect(old).not.toContainText('Chat');
  expect(errors).toEqual([]);
});

test('People says when the computer is asleep or needs an update, and never wakes it', async ({
  page,
}) => {
  const asleep = await open(page, 'pane=people&people=asleep');
  await expect(
    asleep.sidebar.getByText('Atlas’s computer is asleep')
  ).toBeVisible();
  await expect(asleep.sidebar.locator('[data-people-row]')).toHaveCount(0);
  await shot(page, 'people-asleep');

  const outdated = await open(page, 'pane=people&people=outdated');
  await expect(
    outdated.sidebar.getByText('Atlas needs an update to show this')
  ).toBeVisible();
  await shot(page, 'people-outdated');
  expect([...asleep.errors, ...outdated.errors]).toEqual([]);
});

test('People offers Retry when the computer can’t be reached or the read fails', async ({
  page,
}) => {
  for (const mode of ['unavailable', 'failed']) {
    const { errors, sidebar } = await open(page, `pane=people&people=${mode}`);
    await expect(
      sidebar.getByText('Couldn’t reach Atlas’s computer.')
    ).toBeVisible();
    await expect(
      sidebar.getByRole('button', { name: 'Try again' })
    ).toBeVisible();
    expect(errors).toEqual([]);
  }
  await shot(page, 'people-failed');
});

test('People says it isn’t available yet, without Try again, when there is nothing to read', async ({
  page,
}) => {
  for (const mode of ['notyet', 'notfound']) {
    const { errors, sidebar } = await open(page, `pane=people&people=${mode}`);
    await expect(
      sidebar.getByText('Who Atlas knows isn’t available yet')
    ).toBeVisible();
    await expect(
      sidebar.getByRole('button', { name: 'Try again' })
    ).toHaveCount(0);
    expect(errors).toEqual([]);
  }
});
