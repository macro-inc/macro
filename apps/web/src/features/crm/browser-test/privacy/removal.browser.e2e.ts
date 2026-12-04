import { copyFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import {
  expect,
  type Locator,
  type Page,
  type TestInfo,
  test,
} from '@playwright/test';

// Made-up mailboxes and records from removal-adapter.ts; nothing leaves the page.
// The Trash names a removal by its time, so the clock and language are fixed.
test.use({ locale: 'en-US', timezoneId: 'UTC' });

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
  await page.goto(`/?selective-settings&removals&${query}`);
  await expect(page.getByTestId('removal-calls')).toBeAttached({
    timeout: 30_000,
  });
}

async function shot(
  page: Page,
  testInfo: TestInfo,
  name: string,
  section?: Locator
) {
  await section?.evaluate((element) =>
    element.scrollIntoView({ block: 'start' })
  );
  const path = testInfo.outputPath(`${name}.png`);
  await page.screenshot({ path });
  const directory = process.env.CRM_REMOVAL_SCREENSHOT_DIR;
  if (!directory) return;
  mkdirSync(directory, { recursive: true });
  copyFileSync(path, join(directory, `${testInfo.project.name}-${name}.png`));
}

const calls = async (page: Page): Promise<string[]> =>
  JSON.parse((await page.getByTestId('removal-calls').textContent()) ?? '[]');

const OWN_TITLE =
  'Also remove the 2 companies and 5 people only your mailbox added?';
const ARCHIVED_ONE =
  'This includes 1 archived company. Mail from its domains can add it again.';

async function stopSharing(page: Page) {
  await page
    .getByRole('button', { name: 'Stop sharing my emails', exact: true })
    .click();
  await expect(page.getByTestId('last-change')).toContainText(
    '"enabled":false'
  );
}

test('stopping asks about what only that mailbox added, and Keep removes nothing', async ({
  page,
}, testInfo) => {
  await openSettings(page, 'contributing');
  await stopSharing(page);
  const dialog = page.getByRole('dialog', { name: OWN_TITLE });
  await expect(dialog).toBeVisible();
  await expect(
    dialog.getByText(
      'They stay in Trash in Settings → CRM for 30 days. Records someone worked on or another mailbox also found stay in CRM.',
      { exact: true }
    )
  ).toBeVisible();
  // A member's removal leaves archived companies to an admin.
  await expect(dialog.getByText(/archived compan/)).toHaveCount(0);
  await shot(page, testInfo, 'member-prompt');
  await dialog.getByRole('button', { name: 'Keep', exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(await calls(page)).toEqual([
    'preview 00000000-0000-4000-8000-000000000045',
  ]);
  await expect(page.getByRole('heading', { name: 'Trash' })).toHaveCount(0);
});

test('the stopped page says it is checking until the question opens', async ({
  page,
}) => {
  await openSettings(page, 'contributing&count-held');
  await stopSharing(page);
  const checking = page.getByRole('status').filter({
    hasText: 'Checking what only your mailbox added…',
  });
  await expect(checking).toBeVisible();
  await page.getByRole('button', { name: 'Finish count' }).click();
  await expect(page.getByRole('dialog', { name: OWN_TITLE })).toBeVisible();
  await expect(checking).toHaveCount(0);
});

test('leaving the stopped page while it checks drops the question', async ({
  page,
}) => {
  await openSettings(page, 'contributing&count-held');
  await stopSharing(page);
  await page.getByRole('button', { name: 'Back to CRM', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Email sharing stopped' })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Finish count' }).click();
  await expect
    .poll(() => calls(page))
    .toEqual([
      'preview 00000000-0000-4000-8000-000000000045',
      'count answered',
    ]);
  await expect(page.getByRole('dialog', { name: OWN_TITLE })).toHaveCount(0);
  await expect(page.getByTestId('toast')).toBeEmpty();
});

test('two removals of one mailbox have buttons that say which each acts on', async ({
  page,
}) => {
  await openSettings(page, 'trash-twice');
  // Each name starts with the button's visible text.
  for (const [records, day] of [
    ['1 person', 'Nov 29'],
    ['1 company and 3 people', 'Nov 28'],
  ])
    for (const action of ['View the', 'Restore all:'])
      await expect(
        page.getByRole('button', {
          name: new RegExp(
            `^${action} ${records} removed from member@example\\.com on ${day}, 2026, 9:30\\sAM$`
          ),
        })
      ).toHaveCount(1);
});

test('Remove moves the counted records to the Trash, where each comes back', async ({
  page,
}, testInfo) => {
  await openSettings(page, 'contributing');
  await stopSharing(page);
  const dialog = page.getByRole('dialog', { name: OWN_TITLE });
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('toast')).toHaveText(
    'Moved 2 companies and 5 people to Trash.'
  );
  await page.getByRole('button', { name: 'Back to CRM', exact: true }).click();
  await expect(
    page.getByText('From member@example.com', { exact: true })
  ).toBeVisible();
  await shot(
    page,
    testInfo,
    'member-trash',
    page.getByRole('heading', { name: 'Trash', exact: true })
  );

  await viewRemoval(page, 'member@example.com');
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
  await expect(page.getByText('Avery Chen', { exact: true })).toBeVisible();
  // Members see no archived records: the archived person is counted, not listed.
  await expect(page.getByText('Morgan Diaz', { exact: true })).toHaveCount(0);
  await expect(
    page.getByText('1 more record isn’t listed. Restore all restores it too.', {
      exact: true,
    })
  ).toBeVisible();
  await expect(page.getByText('fabrikam.example', { exact: true })).toHaveCount(
    0
  );
  await shot(page, testInfo, 'trash-detail');

  await page
    .getByRole('button', { name: 'Restore Contoso', exact: true })
    .click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Restored 1 company and 1 person.'
  );
  await expect(page.getByText('Contoso', { exact: true })).toHaveCount(0);
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Restore all', exact: true }).click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Restored 1 company and 4 people.'
  );
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByText('From member@example.com', { exact: true })
  ).toHaveCount(0);
  // Restore all goes back to CRM settings.
  await expect(
    page.getByRole('heading', { name: 'CRM', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Back to CRM', exact: true })
  ).toHaveCount(0);
  const made = await calls(page);
  expect(made.filter((call) => call.startsWith('remove'))).toHaveLength(1);
  expect(made.filter((call) => call.startsWith('restore'))).toEqual([
    expect.stringMatching(/ company-contoso$/),
    expect.stringMatching(/ all$/),
  ]);
});

test('counts that changed before Remove are shown again before anything goes', async ({
  page,
}) => {
  await openSettings(page, 'contributing&removal-stale');
  await stopSharing(page);
  await page
    .getByRole('dialog', { name: OWN_TITLE })
    .getByRole('button', { name: 'Remove', exact: true })
    .click();
  const asked = page.getByRole('dialog', {
    name: 'Also remove the 1 company and 4 people only your mailbox added?',
  });
  await expect(
    asked.getByText(
      'What this mailbox added changed since you were asked. These are the new counts.',
      { exact: true }
    )
  ).toBeVisible();
  await expect(page.getByTestId('toast')).toHaveText('');
  await asked.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Moved 1 company and 4 people to Trash.'
  );
});

test('an admin removes what a teammate’s mailbox added, which stops it sharing', async ({
  page,
}, testInfo) => {
  await openSettings(page, 'admin');
  await expect(
    page.getByRole('heading', { name: 'Shared mailboxes', exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Shares with CRM', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('Stopped sharing', { exact: true })
  ).toBeVisible();
  await shot(
    page,
    testInfo,
    'admin-shared-mailboxes',
    page.getByRole('heading', { name: 'Shared mailboxes', exact: true })
  );

  await page
    .getByRole('button', { name: 'Options for riley@example.com', exact: true })
    .click();
  await page
    .getByText('Remove what this mailbox added…', { exact: true })
    .click();
  const dialog = page.getByRole('dialog', {
    name: 'Remove the 3 companies and 6 people only riley@example.com added?',
  });
  await expect(
    dialog.getByText('This also stops sharing from this mailbox.', {
      exact: false,
    })
  ).toBeVisible();
  await expect(dialog.getByText(ARCHIVED_ONE, { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Keep' })).toHaveCount(0);
  await shot(page, testInfo, 'admin-prompt');
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Moved 3 companies and 6 people to Trash.'
  );
  await expect(page.getByText('Shares with CRM', { exact: true })).toHaveCount(
    0
  );
  await expect(
    page.getByRole('button', {
      name: 'Options for riley@example.com',
      exact: true,
    })
  ).toBeFocused();
  await expect(
    page.getByText('From riley@example.com', { exact: true })
  ).toBeVisible();
  await shot(
    page,
    testInfo,
    'admin-trash',
    page.getByRole('heading', { name: 'Trash', exact: true })
  );
  await viewRemoval(page, 'riley@example.com');
  await expect(
    page.getByText('Adventure Works', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByText('adventure-works.example · 1 person · Archived', {
      exact: true,
    })
  ).toBeVisible();
  await shot(page, testInfo, 'admin-trash-detail');
  await leaveRemoval(page);

  await page
    .getByRole('button', {
      name: 'Options for member@example.com',
      exact: true,
    })
    .click();
  await page
    .getByText('Remove what this mailbox added…', { exact: true })
    .click();
  const own = page.getByRole('dialog', {
    name: 'Remove the 3 companies and 5 people only member@example.com added?',
  });
  await expect(own).toBeVisible();
  await expect(own.getByText(ARCHIVED_ONE, { exact: true })).toBeVisible();
  await expect(
    own.getByText('This also stops sharing from this mailbox.', {
      exact: false,
    })
  ).toHaveCount(0);
});

test('members see no shared mailboxes', async ({ page }) => {
  await openSettings(page, 'contributing');
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Shared mailboxes', exact: true })
  ).toHaveCount(0);
});

test('a mailbox that added nothing only it holds asks nothing', async ({
  page,
}) => {
  await openSettings(page, 'contributing&removal-nothing');
  await stopSharing(page);
  await expect
    .poll(() => calls(page))
    .toEqual(['preview 00000000-0000-4000-8000-000000000045']);
  await expect(
    page.getByRole('dialog', { name: /only your mailbox added/ })
  ).toHaveCount(0);
});

test('an admin is told when a mailbox added nothing only it holds', async ({
  page,
}) => {
  await openSettings(page, 'admin&removal-nothing');
  await page
    .getByRole('button', { name: 'Options for riley@example.com', exact: true })
    .click();
  await page
    .getByText('Remove what this mailbox added…', { exact: true })
    .click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Nothing only this mailbox added is left to remove.'
  );
  await expect(
    page.getByRole('dialog', { name: /only riley@example\.com added/ })
  ).toHaveCount(0);
  expect(await calls(page)).toEqual([
    'preview 00000000-0000-4000-8000-000000000049',
  ]);
});

async function removeOwn(page: Page) {
  await stopSharing(page);
  await page
    .getByRole('dialog', { name: OWN_TITLE })
    .getByRole('button', { name: 'Remove', exact: true })
    .click();
  await page.getByRole('button', { name: 'Back to CRM', exact: true }).click();
}

const leaveRemoval = (page: Page) =>
  page.getByRole('button', { name: 'CRM', exact: true }).last().click();

// The removals made here are all at 15:00 UTC on December 2.
const viewRemoval = (page: Page, mailbox: string) =>
  page
    .getByRole('button', {
      name: new RegExp(
        `^View the .+ removed from ${mailbox.replaceAll('.', '\\.')} on Dec 2, 2026, 3:00\\sPM$`
      ),
    })
    .click();

const loadFailed = (page: Page) =>
  page.getByText('Couldn’t load the Trash.', { exact: true });

test('the Trash list stays on screen when reading it again fails', async ({
  page,
}) => {
  await openSettings(page, 'contributing&trash-read-fails');
  await removeOwn(page);
  await expect(
    page.getByText('From member@example.com', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Fail CRM reads' }).click();
  await expect(loadFailed(page)).toBeVisible();
  await expect(
    page.getByText('From member@example.com', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(loadFailed(page)).toHaveCount(0);
});

test('a removal stays on screen when reading it again fails', async ({
  page,
}) => {
  await openSettings(page, 'contributing&trash-read-fails');
  await removeOwn(page);
  await viewRemoval(page, 'member@example.com');
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Fail CRM reads' }).click();
  await expect(loadFailed(page)).toBeVisible();
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(loadFailed(page)).toHaveCount(0);
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
});

test('a removal whose first read fails offers to try again', async ({
  page,
}) => {
  await openSettings(page, 'contributing&trash-read-fails');
  await removeOwn(page);
  await page.getByRole('button', { name: 'Fail CRM reads' }).click();
  await viewRemoval(page, 'member@example.com');
  await expect(loadFailed(page)).toBeVisible();
  await expect(
    page.getByText('This removal is no longer in the Trash.', { exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(loadFailed(page)).toHaveCount(0);
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
});

test('Restore all says which records stayed out', async ({ page }) => {
  await openSettings(page, 'contributing&restore-skips');
  await removeOwn(page);
  await viewRemoval(page, 'member@example.com');
  await page.getByRole('button', { name: 'Restore all', exact: true }).click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Restored 1 company and 3 people. 1 company and 2 people stayed out because CRM has their domain or address again.'
  );
  await expect(
    page.getByText('From member@example.com', { exact: true })
  ).toHaveCount(0);
});

test('a restore that ends after its page closed leaves the next removal open', async ({
  page,
}) => {
  await openSettings(page, 'admin&restore-held');
  for (const [mailbox, title] of [
    [
      'riley@example.com',
      'Remove the 3 companies and 6 people only riley@example.com added?',
    ],
    [
      'member@example.com',
      'Remove the 3 companies and 5 people only member@example.com added?',
    ],
  ]) {
    await page
      .getByRole('button', { name: `Options for ${mailbox}`, exact: true })
      .click();
    await page
      .getByText('Remove what this mailbox added…', { exact: true })
      .click();
    await page
      .getByRole('dialog', { name: title })
      .getByRole('button', { name: 'Remove', exact: true })
      .click();
    await expect(
      page.getByText(`From ${mailbox}`, { exact: true })
    ).toBeVisible();
  }

  await viewRemoval(page, 'riley@example.com');
  await page.getByRole('button', { name: 'Restore all', exact: true }).click();
  await leaveRemoval(page);
  await viewRemoval(page, 'member@example.com');
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Finish restore' }).click();
  await expect(page.getByTestId('toast')).toHaveText(
    'Restored 3 companies and 6 people.'
  );
  await expect(
    page.getByText('Northwind Traders', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Restore all', exact: true })
  ).toBeVisible();
});
