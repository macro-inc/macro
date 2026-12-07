import { expect, type Page, test } from '@playwright/test';

// People only: every option is a contact, so no channel row can take a
// contact's place in the list's rendered window.
const URL = '/?share-recipients&groups=0&dms=0&people=600';
const MATCHES_SAR = /s.*a.*r/i;

/** A contact read as the fixture reports it: a first page has no cursor. */
type ContactRead = { query: string; cursor: string | null };
/** A first-page read the test holds: it starts, then lands when answered. */
type HeldRead = {
  started: PromiseWithResolvers<void>;
  answer: PromiseWithResolvers<void>;
};

const people = (page: Page) =>
  page.getByRole('option').filter({ hasText: '@' });
/** Each listed person's name and address, read in one call. */
const listed = (page: Page) => people(page).locator('p').allTextContents();

/** Holds the first-page read of each query until the test answers it; every
 * other read is answered at once. Call before the page loads. */
const holdReads = async (page: Page, queries: string[]) => {
  const held = new Map<string, HeldRead>(
    queries.map((query) => [
      query,
      { started: Promise.withResolvers(), answer: Promise.withResolvers() },
    ])
  );
  await page.exposeFunction('holdContactRead', async (read: ContactRead) => {
    const hold = read.cursor === null ? held.get(read.query) : undefined;
    if (!hold) return;
    hold.started.resolve();
    await hold.answer.promise;
  });
  return (query: string) => {
    const hold = held.get(query);
    if (!hold) throw new Error(`No read held for ${query}`);
    return hold;
  };
};

test('keeps the people still matching typed text listed until its read lands', async ({
  page,
}) => {
  const read = await holdReads(page, ['sar', 'sarq']);
  await page.goto(URL);
  const input = page.getByRole('combobox');
  await input.click();
  await input.fill('sa');
  await expect(people(page).first()).toBeVisible({ timeout: 15_000 });
  await expect(page.getByTestId('pending-reads')).toHaveText('0');
  const forSa = await listed(page);
  const stillMatching = forSa.filter((text) => MATCHES_SAR.test(text));
  expect(stillMatching.length).toBeGreaterThan(1);
  expect(stillMatching.length).toBeLessThan(forSa.length);

  await input.press('r');
  // The read for "sar" has started and is held, so it cannot land during
  // these checks. Only people listed for "sa" who still match "sar" as the
  // contact cache matches (letters in order) are listed, and each listed row
  // above that still matches is listed again: the kept rows keep their order,
  // so dropping the others only moves them up the rendered window.
  await read('sar').started.promise;
  await expect(people(page).first()).toBeVisible();
  const forSar = await listed(page);
  expect(forSar.filter((text) => !MATCHES_SAR.test(text))).toEqual([]);
  expect(forSar).toEqual(expect.arrayContaining(stillMatching));

  // Nobody matches "sarq": none of them stays while its read is held, and
  // the list is still open.
  await input.press('q');
  await read('sarq').started.promise;
  await expect(people(page)).toHaveCount(0);
  await expect(input).toHaveAttribute('aria-expanded', 'true');

  read('sar').answer.resolve();
  read('sarq').answer.resolve();
  await input.press('Backspace');
  await expect(people(page).first()).toBeVisible({ timeout: 15_000 });
  const first = people(page).first();
  const email = (await first.textContent())?.match(/\S+@\S+/)?.[0];
  await first.click();
  await expect(page.getByTestId('recipients')).toContainText(`macro|${email}`);
});

const CALL_ID = '00000000-0000-4000-8000-000000000100';
const CALL_OWNER = 'macro|viewer@example.com';

/** Real call queries and GraphQL writes against a scripted HTTP boundary. */
async function callSharingNetwork(page: Page, failFirstRead = false) {
  let reads = 0;
  let failedRead = failFirstRead ? 1 : 0;
  let revoked = false;
  const writes: unknown[] = [];
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new globalThis.URL(request.url());
    // Only fixture modules/assets may leave this interception unchanged.
    if (url.hostname === '127.0.0.1') return route.continue();
    if (request.method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': '*',
          'access-control-allow-methods': '*',
        },
      });
    }
    if (url.pathname.endsWith(`/call/record/${CALL_ID}/permissions`)) {
      reads += 1;
      return route.fulfill({
        status: reads === failedRead ? 503 : 200,
        json:
          reads === failedRead
            ? { message: 'Unavailable' }
            : {
                id: 'call-policy',
                owner: CALL_OWNER,
                linkShare: 'TEAM',
                linkShareAccessLevel: 'view',
                teamShareAccessLevel: null,
                channelSharePermissions: revoked
                  ? []
                  : [{ channel_id: 'channel-1', access_level: 'view' }],
              },
      });
    }
    if (url.pathname.endsWith(`/call/record/${CALL_ID}`)) {
      return route.fulfill({
        json: {
          callId: CALL_ID,
          createdBy: CALL_OWNER,
          source: { provider: 'import' },
          shareWithTeam: false,
          isActive: false,
          participants: [],
          transcripts: [],
        },
      });
    }
    if (url.pathname.endsWith('/channels/preview')) {
      return route.fulfill({
        json: {
          previews: [
            {
              type: 'access',
              channel_id: 'channel-1',
              channel_name: 'Project updates',
              channel_type: 'private',
            },
          ],
        },
      });
    }
    if (
      url.pathname.endsWith('/participants') ||
      url.pathname.endsWith('/direct-access')
    ) {
      return route.fulfill({ json: [] });
    }
    if (url.pathname.includes('/access-requests')) {
      return route.fulfill({
        json: {
          canReview: true,
          accessLevel: 'owner',
          owner: CALL_OWNER,
          pendingCount: 0,
          requests: [],
          supportedLevels: ['view', 'comment', 'edit'],
        },
      });
    }
    if (url.pathname.endsWith('/graphql')) {
      const body = request.postDataJSON();
      if (body.query?.includes('updateEntitySharePolicies')) {
        writes.push(body.variables);
        revoked = true;
        return route.fulfill({
          json: {
            data: {
              updateEntitySharePolicies: {
                __typename: 'GraphqlEntityMutationPayload',
                results: [
                  { __typename: 'GraphqlMutationSuccess', effects: [] },
                ],
              },
            },
          },
        });
      }
      return route.fulfill({ json: { data: {} } });
    }
    return route.fulfill({ json: url.pathname.includes('team') ? null : {} });
  });
  return {
    writes,
    reads: () => reads,
    failNextRead: () => {
      failedRead = reads + 1;
    },
  };
}

async function openCallSharing(page: Page) {
  await page.goto('/?call-sharing');
  await page.getByRole('button', { name: 'Open call sharing' }).click();
}

test('call owner revokes a channel while saved TEAM link access remains', async ({
  page,
}, info) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const network = await callSharingNetwork(page);
  await openCallSharing(page);
  if (info.project.name === 'phone')
    await page.getByText('People', { exact: true }).click();
  const channel = page.getByText('Project updates', { exact: true });
  await expect(channel).toBeVisible();
  await page.screenshot({
    path: info.outputPath('call-sharing-before.png'),
    fullPage: true,
  });
  const row = channel.locator(
    'xpath=ancestor::div[contains(@class,"justify-between")][1]'
  );
  await row.getByRole('button', { name: 'Can view', exact: true }).click();
  await page.getByRole('menuitemradio', { name: 'Remove Access' }).click();
  await expect(channel).toHaveCount(0);
  expect(network.writes).toEqual([
    {
      inputs: [
        {
          entity: { type: 'CALL', id: CALL_ID },
          policy: {
            channelSharePermissions: [
              { channelId: 'channel-1', operation: 'REMOVE' },
            ],
          },
        },
      ],
    },
  ]);
  if (info.project.name === 'phone')
    await page.getByText('Link', { exact: true }).click();
  await expect(
    page.getByRole('radio', { name: 'Team members with the link', exact: true })
  ).toBeChecked();
  await expect(page.getByText('Just me', { exact: true })).toHaveCount(0);
  await expect(
    page
      .getByRole('radio', { name: 'Team members with the link', exact: true })
      .locator('..')
      .locator('label')
  ).toBeInViewport({ ratio: 1 });
  await page.screenshot({
    path: info.outputPath('call-sharing-after.png'),
    fullPage: true,
  });
  expect(network.reads()).toBeGreaterThanOrEqual(2);
  expect(errors).toEqual([]);
});

test('call sharing read failure is visible and Retry restores saved policy', async ({
  page,
}, info) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await callSharingNetwork(page, true);
  await openCallSharing(page);
  if (info.project.name === 'phone')
    await page.getByText('Link', { exact: true }).click();
  await expect(
    page.getByText('Could not load sharing permissions.').first()
  ).toBeVisible();
  await expect(page.getByText('Just me', { exact: true })).toHaveCount(0);
  await expect(
    page.getByRole('radio', { name: 'Only people with access', exact: true })
  ).toHaveCount(0);
  await page
    .getByRole('button', { name: 'Retry', exact: true })
    .first()
    .click();
  await expect(
    page.getByRole('radio', { name: 'Team members with the link', exact: true })
  ).toBeChecked();
  expect(errors).toEqual([]);
});

test('call sharing keeps loaded settings visible after a failed background refresh', async ({
  page,
}, info) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const network = await callSharingNetwork(page);
  await openCallSharing(page);
  if (info.project.name === 'phone')
    await page.getByText('Link', { exact: true }).click();
  const scope = page.getByRole('radio', {
    name: 'Team members with the link',
    exact: true,
  });
  await expect(scope).toBeChecked();
  network.failNextRead();
  await page.evaluate(() =>
    window.dispatchEvent(new Event('call-sharing-refetch'))
  );
  const warning = page.getByText(
    'Could not refresh sharing permissions. Showing the last loaded settings.'
  );
  await expect(warning.first()).toBeVisible();
  await expect(scope).toBeChecked();
  await expect(page.getByText('Just me', { exact: true })).toHaveCount(0);
  if (info.project.name === 'phone')
    await page.getByText('People', { exact: true }).click();
  await expect(
    page.getByText('Project updates', { exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Retry', exact: true })
    .first()
    .click();
  await expect(warning).toHaveCount(0);
  if (info.project.name === 'phone')
    await page.getByText('Link', { exact: true }).click();
  await expect(scope).toBeChecked();
  expect(errors).toEqual([]);
});
