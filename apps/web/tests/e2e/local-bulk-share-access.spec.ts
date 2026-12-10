import { execFileSync } from 'node:child_process';
import {
  type APIRequestContext,
  expect,
  type Locator,
  type Page,
  request,
  test,
} from '@playwright/test';

import { localE2ESeed, type SeedChannel } from './fixtures/local-e2e-seed';
import { gotoApp, LOCAL_E2E, uniqueE2EText } from './helpers/local-app';

test.skip(
  !LOCAL_E2E,
  'local bulk share tests require LOCAL_E2E=true and seeded local data'
);

const GENERAL = localE2ESeed.smoke.generalChannel;
const ALPHA = requiredChannel('project-alpha');
const GUEST = requiredGuest();

type SharedDocument = { readonly id: string; readonly name: string };

type Policy = {
  readonly channels?: readonly {
    readonly id: string;
    readonly level: 'VIEW' | 'EDIT';
  }[];
  readonly publicLink?: boolean;
  /** People granted the document directly, as an approved request does. */
  readonly people?: readonly string[];
};

test.describe('bulk share current access', () => {
  test.describe.configure({ timeout: 120_000 });

  let api: APIRequestContext;
  let linked: SharedDocument;
  let channels: SharedDocument;
  let linkOnly: SharedDocument;

  test.beforeAll(async () => {
    api = await request.newContext({
      baseURL: `${backendOrigin()}/dss/`,
      ignoreHTTPSErrors: true,
      extraHTTPHeaders: { Authorization: `Bearer ${localToken()}` },
    });
    const run = uniqueE2EText('bulk access');
    linked = await createSharedDocument(api, `${run} linked`, {
      channels: [{ id: GENERAL.channel_id, level: 'EDIT' }],
      publicLink: true,
      people: [GUEST.user_id],
    });
    channels = await createSharedDocument(api, `${run} channels`, {
      channels: [
        { id: GENERAL.channel_id, level: 'VIEW' },
        { id: ALPHA.channel_id, level: 'VIEW' },
      ],
    });
    linkOnly = await createSharedDocument(api, `${run} link only`, {
      publicLink: true,
    });
  });

  test.afterAll(async () => {
    await api.dispose();
  });

  test.beforeEach(async ({ page }) => {
    // The bearer token signs requests in; the app asks who is signed in only
    // once it sees the login hint a browser sign-in leaves.
    await page.addInitScript(() => localStorage.setItem('macro:login', 'true'));
  });

  test('removes a channel, turns off link sharing and restricts mixed items', async ({
    page,
  }) => {
    const documents = [linked, channels, linkOnly];
    await gotoApp(page, '/drive');
    for (const document of documents) {
      await expect(row(page, document)).toContainText(document.name, {
        timeout: 30_000,
      });
    }

    // Read one item's access first, so a stale copy would show afterwards.
    await expectItemAccess(page, linked, {
      channels: [GENERAL],
      absent: [],
      linkScope: 'Anyone with the link',
    });

    const dialog = await shareSelection(page, documents);

    const access = dialog.getByRole('region', { name: 'Current access' });
    const people = access.getByRole('list', { name: 'People with access' });
    await expect(recipient(people, GENERAL.channel_name)).toContainText(
      '2 of 3 items'
    );
    await expect(recipient(people, ALPHA.channel_name)).toContainText(
      '1 of 3 items'
    );
    await expect(people.getByRole('listitem')).toHaveCount(3);
    await expect(access).toContainText('Anyone with the link · 2 of 3 items');

    await access
      .getByRole('button', {
        name: `Remove ${GENERAL.channel_name} from 2 items`,
      })
      .click();
    await expect(access.getByRole('status')).toHaveText(
      `Removed ${GENERAL.channel_name} from 2 items.`
    );
    await expect(recipient(people, GENERAL.channel_name)).toHaveCount(0);
    await expect(recipient(people, ALPHA.channel_name)).toContainText(
      '1 of 3 items'
    );

    // The linked document's service removes its directly added person with
    // its link, so the card asks first and says so.
    await expect(people.getByRole('listitem')).toHaveCount(2);
    await access.getByRole('button', { name: 'Turn off link sharing' }).click();
    const confirmLinkOff = access.getByRole('group', {
      name: 'Confirm turning off link sharing',
    });
    await expect(confirmLinkOff).toContainText(
      'removes everyone added to it directly: 1 person on 1 item, and anyone added before it runs.'
    );
    await confirmLinkOff
      .getByRole('button', { name: 'Turn off link sharing' })
      .click();
    await expect(access.getByRole('status')).toHaveText(
      'Turned off link sharing on 2 items and removed 1 person added directly.'
    );
    await expect(access).toContainText('Off on all 3 items');
    await expect(people.getByRole('listitem')).toHaveCount(1);
    expect(await directAccess(api, linked)).toEqual([]);

    await expect(
      dialog.getByRole('button', { name: 'Close', exact: true })
    ).toBeVisible();
    await closeDialog(page, dialog);

    await expectItemAccess(page, linked, {
      channels: [],
      absent: [GENERAL],
      linkScope: 'Only people with access',
    });
    await expectItemAccess(page, channels, {
      channels: [ALPHA],
      absent: [GENERAL],
      linkScope: 'Only people with access',
    });
    await expectItemAccess(page, linkOnly, {
      channels: [],
      absent: [],
      linkScope: 'Only people with access',
    });

    const again = await shareSelection(page, documents);
    const current = again.getByRole('region', { name: 'Current access' });
    await expect(
      recipient(
        current.getByRole('list', { name: 'People with access' }),
        ALPHA.channel_name
      )
    ).toContainText('1 of 3 items');
    await current.getByRole('button', { name: 'Restrict access' }).click();
    await current
      .getByRole('group', { name: 'Confirm restricting access' })
      .getByRole('button', { name: 'Restrict 1 item' })
      .click();
    await expect(current.getByRole('status')).toHaveText(
      'Restricted access to 1 item.'
    );
    await expect(current).toContainText(
      'No one else has been added to these items.'
    );
    await closeDialog(page, again);

    await expectItemAccess(page, channels, {
      channels: [],
      absent: [ALPHA],
      linkScope: 'Only people with access',
    });
  });
});

/** A seeded user other than the one signed in. */
function requiredGuest() {
  const guest = localE2ESeed.users.find(
    ({ user_id }) => user_id !== localE2ESeed.user.user_id
  );
  if (!guest) throw new Error('a second seeded user is missing');
  return guest;
}

function requiredChannel(name: string) {
  const channel = localE2ESeed.channelsByName.get(name);
  if (!channel) throw new Error(`seeded channel ${name} is missing`);
  return channel;
}

/** An item's own Share dialog names a group channel by its other members. */
function rosterLabel(channel: SeedChannel): string {
  return channel.participants
    .filter((id) => id !== localE2ESeed.user.user_id)
    .map((id) => localE2ESeed.usersById.get(id)?.first_name ?? id)
    .join(', ');
}

function backendOrigin(): string {
  const origin = process.env.LOCAL_E2E_BACKEND_ORIGIN;
  if (!origin) throw new Error('LOCAL_E2E_BACKEND_ORIGIN is required');
  return origin;
}

function localToken(): string {
  return (
    process.env.LOCAL_JWT ??
    execFileSync('bun', ['scripts/generate-local-e2e-token.ts'], {
      encoding: 'utf8',
    }).trim()
  );
}

const UPDATE_SHARE_POLICY = `mutation ($inputs: [UpdateEntitySharePolicyInput!]!) {
  updateEntitySharePolicies(inputs: $inputs) { __typename }
}`;

async function createSharedDocument(
  api: APIRequestContext,
  name: string,
  policy: Policy
): Promise<SharedDocument> {
  const created = await api.post('documents/create_markdown', {
    data: { documentName: name },
  });
  expect(created.ok()).toBe(true);
  const { documentId } = (await created.json()) as { documentId: string };

  const updated = await api.post('items/soup/graphql', {
    data: {
      query: UPDATE_SHARE_POLICY,
      variables: {
        inputs: [
          {
            entity: { type: 'DOCUMENT', id: documentId },
            policy: {
              channelSharePermissions: (policy.channels ?? []).map(
                ({ id, level }) => ({
                  channelId: id,
                  operation: 'ADD',
                  accessLevel: level,
                })
              ),
              ...(policy.publicLink && {
                linkShare: 'PUBLIC',
                linkShareAccessLevel: 'VIEW',
              }),
            },
          },
        ],
      },
    },
  });
  expect(updated.ok()).toBe(true);
  expect(await updated.json()).not.toHaveProperty('errors');
  for (const userId of policy.people ?? []) {
    const granted = await api.put(
      `entities/document/${documentId}/direct-access/${encodeURIComponent(userId)}`,
      { data: { accessLevel: 'view' } }
    );
    expect(granted.ok()).toBe(true);
  }
  return { id: documentId, name };
}

/** The people granted a document directly, as the server has them. */
async function directAccess(
  api: APIRequestContext,
  document: SharedDocument
): Promise<unknown[]> {
  const read = await api.get(`entities/document/${document.id}/direct-access`);
  expect(read.ok()).toBe(true);
  return (await read.json()) as unknown[];
}

function row(page: Page, document: SharedDocument): Locator {
  return page.locator(`[data-drive-row-id="${document.id}"]`);
}

function recipient(people: Locator, name: string): Locator {
  return people.getByRole('listitem').filter({ hasText: name });
}

/** Selects the documents in Drive and opens Share from the selection toolbar. */
async function shareSelection(
  page: Page,
  documents: readonly SharedDocument[]
): Promise<Locator> {
  for (const document of documents) {
    await row(page, document).click({ modifiers: ['ControlOrMeta'] });
  }
  const toolbar = page.getByRole('toolbar', {
    name: `${documents.length} selected`,
  });
  await toolbar.getByRole('button', { name: 'Share', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible({ timeout: 10_000 });
  return dialog;
}

async function closeDialog(page: Page, dialog: Locator) {
  await dialog.getByRole('button', { name: /^(Cancel|Close)$/ }).click();
  await expect(dialog).toBeHidden();
  const toolbar = page.getByRole('toolbar', { name: /selected$/ });
  await toolbar.getByRole('button', { name: 'Clear selection' }).click();
  await expect(toolbar).toBeHidden();
}

/** Opens one item's own Share dialog, in this session, and checks who has it. */
async function expectItemAccess(
  page: Page,
  document: SharedDocument,
  expected: {
    readonly channels: readonly SeedChannel[];
    readonly absent: readonly SeedChannel[];
    readonly linkScope: string;
  }
) {
  const dialog = await shareSelection(page, [document]);

  await expect(
    dialog
      .getByRole('radiogroup', { name: 'Link sharing scope' })
      .getByRole('radio', { name: expected.linkScope })
  ).toBeChecked({ timeout: 15_000 });
  for (const channel of expected.channels) {
    await expect(
      dialog.getByText(rosterLabel(channel), { exact: true })
    ).toBeVisible();
  }
  for (const channel of expected.absent) {
    await expect(
      dialog.getByText(rosterLabel(channel), { exact: true })
    ).toHaveCount(0);
  }

  await closeDialog(page, dialog);
}
