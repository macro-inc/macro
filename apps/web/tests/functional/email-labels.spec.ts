import { expect, type Locator, type Page, test } from '@playwright/test';
import { routeFlagPig } from '../flagpig-fake';

const VIEWER = 'macro|viewer@example.com';
const LINK_ID = '01a2f000-0000-7000-8000-000000000001';
const THREAD_ID = '01a2f000-0000-7000-8000-000000000002';
const EPOCH = new Date(0).toISOString();
const BACKEND_PATH =
  /^\/(auth|cognition|contacts|dss|email|notification|connection-gateway|static-file)\//;

type StubLabel = { id: string; name: string };
type Write =
  | { kind: 'create'; name: string }
  | { kind: 'rename'; labelId: string; name: string }
  | { kind: 'delete'; labelId: string }
  | { kind: 'assign'; labelId: string; value: boolean };

const labelId = (n: number) =>
  `01a2f000-0000-7000-8000-0000000001${String(n).padStart(2, '0')}`;
const CLIENTS = { id: labelId(1), name: 'Clients' };
const TRAVEL = { id: labelId(2), name: 'Travel' };
const RECEIPTS = { id: labelId(3), name: 'Receipts' };

const LINK = {
  id: LINK_ID,
  macro_id: VIEWER,
  fusionauth_user_id: 'viewer',
  email_address: 'viewer@example.com',
  provider: 'GMAIL',
  is_own: true,
  is_primary: true,
  is_sync_active: true,
  removing: false,
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: false,
  sync_status: 'UP_TO_DATE',
  settings: {},
  created_at: EPOCH,
  updated_at: EPOCH,
};

const graphqlLabel = (label: StubLabel) => ({
  __typename: 'GraphqlSoupEmailLabel',
  id: label.id,
  linkId: LINK_ID,
  providerLabelId: `Label_${label.id.slice(-2)}`,
  name: label.name,
  createdAt: EPOCH,
  type: 'USER',
  messageListVisibility: 'SHOW',
  labelListVisibility: 'label_show',
});

/**
 * Answers the dialog's email-service and GraphQL calls from in-memory labels.
 * Each label write waits until the test calls the release it records.
 */
async function stubMail(page: Page) {
  const labels: StubLabel[] = [CLIENTS, TRAVEL, RECEIPTS].map((label) => ({
    ...label,
  }));
  let applied: string[] = [];
  const writes: Write[] = [];
  const held: Array<() => void> = [];
  let answered = 0;
  let created = 10;
  const unexpected: string[] = [];
  page.on('pageerror', (error) => unexpected.push(error.message));
  const hold = async (write: Write) => {
    writes.push(write);
    await new Promise<void>((resolve) => held.push(resolve));
  };

  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.origin !== new URL(test.info().project.use.baseURL!).origin) {
      await route.abort();
      return;
    }
    if (!BACKEND_PATH.test(url.pathname)) {
      // Serve Vite assets through the runner as well. Host interface changes
      // must not abort Chromium module loads before the test starts.
      await route.fulfill({ response: await route.fetch() });
      return;
    }
    if (url.pathname === '/email/email/links') {
      await route.fulfill({ json: { links: [LINK] } });
      return;
    }
    if (url.pathname === '/email/email/labels' && request.method() === 'POST') {
      const name = (request.postDataJSON() as { label_name: string })
        .label_name;
      await hold({ kind: 'create', name });
      const label = { id: labelId(created++), name };
      labels.push(label);
      answered++;
      await route.fulfill({
        json: {
          label: {
            id: label.id,
            link_id: LINK_ID,
            name,
            provider_label_id: `Label_${label.id.slice(-2)}`,
            created_at: EPOCH,
          },
        },
      });
      return;
    }
    const labelPath = /^\/email\/email\/labels\/([^/]+)$/.exec(url.pathname);
    if (labelPath && request.method() === 'PATCH') {
      const id = decodeURIComponent(labelPath[1]);
      const name = (request.postDataJSON() as { label_name: string })
        .label_name;
      await hold({ kind: 'rename', labelId: id, name });
      const label = labels.find((other) => other.id === id);
      if (label) label.name = name;
      answered++;
      await route.fulfill({ json: { synchronized: true } });
      return;
    }
    if (labelPath && request.method() === 'DELETE') {
      const id = decodeURIComponent(labelPath[1]);
      await hold({ kind: 'delete', labelId: id });
      labels.splice(
        labels.findIndex((other) => other.id === id),
        1
      );
      answered++;
      await route.fulfill({ json: {} });
      return;
    }
    if (url.pathname === '/dss/items/soup/graphql') {
      const body = request.postDataJSON() as {
        operationName: string;
        variables: { input?: { labelId: string; value: boolean } };
      };
      if (body.operationName === 'EmailUserLabels') {
        await route.fulfill({
          json: {
            data: {
              user: { id: VIEWER, emailLabels: labels.map(graphqlLabel) },
            },
          },
        });
        return;
      }
      if (body.operationName === 'EmailThreadLabels') {
        await route.fulfill({
          json: {
            data: {
              user: {
                id: VIEWER,
                emailThread: {
                  __typename: 'GraphqlSoupEmailThread',
                  id: THREAD_ID,
                  labels: labels
                    .filter((label) => applied.includes(label.id))
                    .map(graphqlLabel),
                },
              },
            },
          },
        });
        return;
      }
      if (body.operationName === 'UpdateEmailThreadLabel') {
        const { labelId: id, value } = body.variables.input!;
        await hold({ kind: 'assign', labelId: id, value });
        applied = value
          ? [...applied.filter((other) => other !== id), id]
          : applied.filter((other) => other !== id);
        answered++;
        await route.fulfill({
          json: {
            data: {
              updateEmailThreadLabel: {
                __typename: 'GraphqlSoupEmailThread',
                id: THREAD_ID,
              },
            },
          },
        });
        return;
      }
    }
    await route.fulfill({ json: request.method() === 'GET' ? [] : {} });
  });

  return {
    writes,
    unexpected,
    /** Lets the oldest held write answer. */
    release: () => held.shift()?.(),
    held: () => held.length,
    /** Waits until every write was answered and the page took the answers. */
    async settled() {
      await expect.poll(() => answered).toBe(writes.length);
      await page.evaluate(
        () => new Promise((resolve) => setTimeout(resolve, 100))
      );
    },
  };
}

async function openLabels(page: Page, opener: string) {
  const mail = await stubMail(page);
  // The dialog reads and writes through the network, as with no local cache.
  await routeFlagPig(page, { 'disable-browser-turso-cache': true });
  await page.goto('/tests/functional/email-labels/index.html');
  await page.getByRole('button', { name: opener }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('Clients')).toBeVisible();
  return { mail, dialog };
}

const row = (dialog: Locator, label: StubLabel) =>
  dialog
    .getByRole('listitem')
    .filter({ has: dialog.page().getByText(label.name, { exact: true }) });

/** Clicks a label's name, as a person does; the hidden input sits under it. */
const toggle = (dialog: Locator, label: StubLabel) =>
  row(dialog, label).getByText(label.name, { exact: true }).click();

const focusInDialog = (page: Page) =>
  page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'));

test('a saving label shows progress on its own row and leaves the rest of the dialog usable', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Conversation labels');
  const clients = row(dialog, CLIENTS);

  await toggle(dialog, CLIENTS);
  await expect.poll(() => mail.held()).toBe(1);
  await expect(clients).toHaveAttribute('aria-busy', 'true');
  await expect(clients.getByRole('status')).toHaveText('Saving…');

  // Another label saves beside it, and the dialog's own controls still work.
  const travel = dialog.getByRole('checkbox', { name: 'Travel' });
  await expect(travel).toBeEnabled();
  await toggle(dialog, TRAVEL);
  await expect.poll(() => mail.held()).toBe(2);
  await expect(row(dialog, RECEIPTS)).not.toHaveAttribute('aria-busy', 'true');
  await expect(dialog.getByRole('button', { name: 'Close' })).toBeEnabled();
  await expect(
    dialog.getByRole('button', { name: 'Delete label Receipts' })
  ).not.toHaveAttribute('aria-disabled', 'true');

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  mail.release();
  mail.release();
  await mail.settled();
  expect(mail.writes).toEqual([
    { kind: 'assign', labelId: CLIENTS.id, value: true },
    { kind: 'assign', labelId: TRAVEL.id, value: true },
  ]);
  expect(mail.unexpected).toEqual([]);
});

test('keyboard focus stays on a label while it saves and stays in the dialog after', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Conversation labels');
  const clients = dialog.getByRole('checkbox', { name: 'Clients' });

  await clients.focus();
  await page.keyboard.press('Space');
  await expect.poll(() => mail.held()).toBe(1);
  await expect(clients).toBeFocused();
  // A second press while it saves is ignored rather than queued.
  await page.keyboard.press('Space');
  mail.release();
  await expect(clients).toBeChecked();
  await expect(clients).toBeFocused();
  expect(mail.writes).toHaveLength(1);

  await page.keyboard.press('Tab');
  expect(await focusInDialog(page)).toBe(true);
  await page.keyboard.press('Shift+Tab');
  await expect(clients).toBeFocused();
});

test('rename, delete and create keep keyboard focus in the dialog', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Manage labels');

  await dialog.getByRole('button', { name: 'Rename label Clients' }).click();
  const field = dialog.getByRole('textbox', {
    name: 'Label name',
    exact: true,
  });
  await expect(field).toBeFocused();
  await field.fill('Customers');
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  await expect(field).toBeFocused();
  mail.release();
  await expect(field).toBeHidden();
  await expect(
    dialog.getByRole('button', { name: 'Rename label Customers' })
  ).toBeFocused();

  await dialog.getByRole('button', { name: 'Delete label Travel' }).click();
  const cancel = dialog.getByRole('button', { name: 'Cancel' });
  await expect(cancel).toBeFocused();
  await page.keyboard.press('Tab');
  const confirm = dialog.getByRole('button', { name: 'Delete', exact: true });
  await expect(confirm).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  await expect(confirm).toBeFocused();
  mail.release();
  await expect(confirm).toBeHidden();
  // Focus moves to the row that took the deleted label's place.
  await expect(
    dialog.getByRole('button', { name: 'Rename label Receipts' })
  ).toBeFocused();

  const name = dialog.getByRole('textbox', { name: 'New label name' });
  await name.fill('Invoices');
  await page.keyboard.press('Tab');
  const create = dialog.getByRole('button', { name: 'Create' });
  await expect(create).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  await expect(create).toBeFocused();
  mail.release();
  await expect(name).toHaveValue('');
  await expect(name).toBeFocused();
  await expect(dialog.getByText('Invoices')).toBeVisible();
  expect(mail.writes).toEqual([
    { kind: 'rename', labelId: CLIENTS.id, name: 'Customers' },
    { kind: 'delete', labelId: TRAVEL.id },
    { kind: 'create', name: 'Invoices' },
  ]);
  expect(mail.unexpected).toEqual([]);
});

test('a label created from a conversation is applied to it', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Conversation labels');

  await dialog
    .getByRole('textbox', { name: 'New label name' })
    .fill('Invoices');
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  mail.release();
  await expect.poll(() => mail.held()).toBe(1);
  mail.release();
  await expect(
    dialog.getByRole('checkbox', { name: 'Invoices' })
  ).toBeChecked();
  expect(mail.writes).toEqual([
    { kind: 'create', name: 'Invoices' },
    { kind: 'assign', labelId: labelId(10), value: true },
  ]);
  expect(mail.unexpected).toEqual([]);
});

test('a label created from a conversation is applied even if the dialog closes first', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Conversation labels');

  await dialog
    .getByRole('textbox', { name: 'New label name' })
    .fill('Invoices');
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  mail.release();
  await expect.poll(() => mail.held()).toBe(1);
  mail.release();
  await mail.settled();
  expect(mail.writes).toEqual([
    { kind: 'create', name: 'Invoices' },
    { kind: 'assign', labelId: labelId(10), value: true },
  ]);
  expect(mail.unexpected).toEqual([]);
});

test("a finished rename leaves another label's open form alone", async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Manage labels');
  const field = dialog.getByRole('textbox', {
    name: 'Label name',
    exact: true,
  });

  await dialog.getByRole('button', { name: 'Rename label Clients' }).click();
  await field.fill('Customers');
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  await dialog.getByRole('button', { name: 'Rename label Travel' }).click();
  await expect(field).toHaveValue('Travel');
  await field.fill('Trips');
  mail.release();
  await mail.settled();
  await expect(
    dialog.getByRole('button', { name: 'Rename label Customers' })
  ).toBeVisible();
  await expect(field).toHaveValue('Trips');
  await expect(field).toBeFocused();
});

test('focus stays in the dialog when a renamed label no longer matches the search', async ({
  page,
}) => {
  const { mail, dialog } = await openLabels(page, 'Manage labels');

  const search = dialog.getByRole('textbox', { name: 'Find labels' });
  await search.fill('cli');
  await dialog.getByRole('button', { name: 'Rename label Clients' }).click();
  await dialog
    .getByRole('textbox', { name: 'Label name', exact: true })
    .fill('Customers');
  await page.keyboard.press('Enter');
  await expect.poll(() => mail.held()).toBe(1);
  mail.release();
  await expect(dialog.getByText('No labels found.')).toBeVisible();
  await expect(search).toBeFocused();
});
