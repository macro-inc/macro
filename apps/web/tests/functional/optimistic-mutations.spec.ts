import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { expect, type Page, test } from '@playwright/test';
import { buildSchema, graphql } from 'graphql';
import type {
  RenameEntitiesMutationVariables,
  SoupEntityInput,
  SoupInput,
  SoupQueryVariables,
  UpdateEntityPropertyOptionsMutationVariables,
} from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { routeFlagPig } from '../flagpig-fake';
import {
  CACHED_IDS,
  id,
  response,
  SERVER_IDS,
  STALE_IDS,
} from './mail-cache/fixtures';
import type {} from './mail-cache/harness';
import {
  ASSIGNMENT_ID,
  BLUE_TAG,
  DOCS_TAG,
  DOCUMENT_ID,
  OTHER_DOCUMENT_ID,
  soupDocument,
  tagAssignment,
  tagSets,
} from './optimistic-mutations/data';
import type {} from './optimistic-mutations/fixture';

const schema = buildSchema(
  readFileSync(
    new URL('../../../../static_assets/schema.graphql', import.meta.url),
    'utf8'
  )
);

const TEAM_ID = '00000000-0000-4000-8000-000000000099';
const CRM_ACCESS_POLICY = `${TEAM_ID}:allowed`;
const AUTHORITY_HEADERS = { 'x-macro-crm-access': CRM_ACCESS_POLICY };

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((complete) => {
    resolve = complete;
  });
  return { promise, resolve };
}

type Outcome =
  | 'commit'
  | 'reject'
  | 'disconnect'
  | { canonical: string[]; assignmentId?: string };
type CacheMode = 'cached' | 'disabled' | 'retired';

const EPOCH = new Date(0).toISOString();

// The fixture's tag sets as the schema's records, for the catalog read.
const catalogTagSets = tagSets.map((set) => ({
  scope: set.scope === 'team' ? 'TEAM' : 'USER',
  definition: set.definition && {
    id: set.definition.id,
    owner: { scope: 'USER', principalId: 'functional-viewer' },
    displayName: set.definition.displayName,
    dataType: set.definition.dataType,
    isMultiSelect: set.definition.isMultiSelect,
    specificEntityType: null,
    isSystem: set.definition.isSystem,
    isMetadata: set.definition.isMetadata,
    createdAt: EPOCH,
    updatedAt: EPOCH,
    options: [],
  },
  options: set.options.map((option) => ({
    id: option.id,
    propertyDefinitionId: option.propertyDefinitionId,
    displayOrder: option.displayOrder,
    value: {
      __typename: 'GraphqlStringPropertyOptionValue',
      value: String(option.value.value),
    },
    color: option.color ?? null,
    createdAt: EPOCH,
    updatedAt: EPOCH,
  })),
}));

/** Real GraphQL documents and schema; only server state and response timing are controlled. */
async function mount(page: Page, mode: CacheMode, initial?: string[]) {
  const origin = test.info().project.use.baseURL;
  let properties = initial ? [tagAssignment(initial)] : [];
  let name = 'Task under test';
  const mutations: Array<{
    reply: (outcome: Outcome) => void;
  }> = [];
  const delayedQueries: Array<() => void> = [];
  const reads: string[] = [];
  let delayNextQuery = false;
  const unexpected: string[] = [];
  page.on('pageerror', (error) => unexpected.push(error.message));
  // GraphQL Soup builds its cache only for a signed-in tab.
  await page.addInitScript(() => localStorage.setItem('macro:login', 'true'));
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) {
      await route.abort();
      return;
    }
    if (url.pathname === '/auth/user/legacy_user_permissions') {
      await route.fulfill({
        json: {
          userId: 'functional-viewer',
          email: 'viewer@example.com',
          permissions: [],
          licenseStatus: 'active',
          tutorialComplete: true,
          isAgent: false,
          hasChromeExt: false,
          hasTrialed: false,
          aiDataConsent: false,
          referralCode: '',
        },
      });
      return;
    }
    if (url.pathname === '/dss/crm/member-access') {
      await route.fulfill({
        headers: AUTHORITY_HEADERS,
        json: { team_id: TEAM_ID, allowed: true },
      });
      return;
    }
    if (
      /^\/(auth|cognition|contacts|dss|email|notification|connection-gateway)\//.test(
        url.pathname
      )
    ) {
      await route.fulfill({
        headers: url.pathname.startsWith('/dss/') ? AUTHORITY_HEADERS : {},
        json: {},
      });
      return;
    }
    // Serve Vite assets through the runner as well. Host interface changes
    // must not abort Chromium module loads before the test starts.
    await route.fulfill({ response: await route.fetch() });
  });
  await page.route('**/dss/items/soup/graphql', async (route) => {
    const request = route.request().postDataJSON() as {
      query: string;
      operationName: string;
      variables: Record<string, unknown>;
    };
    if (!request.query.includes('mutation ')) reads.push(request.operationName);
    let outcome: Outcome = 'commit';
    if (
      ['UpdateEntityPropertyOptions', 'RenameEntities', 'RenameTitle'].includes(
        request.operationName
      )
    ) {
      const response = deferred<Outcome>();
      mutations.push({ reply: response.resolve });
      outcome = await response.promise;
      if (outcome === 'disconnect') {
        await route.abort('connectionreset');
        return;
      }
      if (outcome === 'reject') {
        await route.fulfill({
          headers: AUTHORITY_HEADERS,
          json: {
            errors: [
              { message: 'Edit forbidden', extensions: { code: 'FORBIDDEN' } },
            ],
          },
        });
        return;
      }
    }
    const snapshot = structuredClone(properties);
    const items = [
      { ...soupDocument(DOCUMENT_ID, snapshot), name, displayName: name },
      soupDocument(OTHER_DOCUMENT_ID, []),
    ];
    const rootValue = {
      user: {
        id: 'functional-viewer',
        emailLinks: [],
        tagSets: catalogTagSets,
        pendingEmailSends: { attempts: [], nextCursor: null },
        soup: ({ input }: { input: SoupInput }) => ({
          items:
            request.operationName === 'ItemPreview'
              ? [
                  {
                    __typename: 'GraphqlSoupCrmCompany',
                    id: '00000000-0000-4000-8000-000000000071',
                    displayName: 'Logo company',
                    name: 'Logo company',
                    domains: ['logo.example'],
                    iconUrl: 'https://example.com/logo.png',
                    customLogoFileId: null,
                  },
                  {
                    __typename: 'GraphqlSoupCrmCompany',
                    id: '00000000-0000-4000-8000-000000000072',
                    displayName: 'Outline company',
                    name: 'Outline company',
                    domains: [],
                    iconUrl: null,
                    customLogoFileId: null,
                  },
                  {
                    __typename: 'GraphqlSoupCrmCompany',
                    id: '00000000-0000-4000-8000-000000000073',
                    displayName: 'Failed company',
                    name: 'Failed company',
                    domains: ['failed.example'],
                    iconUrl: 'https://example.com/failed.png',
                    customLogoFileId: null,
                  },
                ]
              : items.filter(
                  ({ id }) =>
                    !input.initial?.filters?.documentFilter?.literal?.id ||
                    input.initial.filters.documentFilter.literal.id === id
                ),
          nextCursor: null,
          stamps: [],
        }),
        soupEntity: ({ input }: { input: SoupEntityInput }) =>
          items.find(({ id }) => id === input.entityId) ?? null,
        groupSoup: {
          bins: [
            { key: '', totalCount: items.length, items, nextCursor: null },
          ],
        },
      },
      updateEntityPropertyOptions: ({
        input,
      }: UpdateEntityPropertyOptionsMutationVariables) => {
        const ids = new Set(
          properties[0]?.value?.__typename ===
            'GraphqlSelectOptionPropertyValue'
            ? properties[0].value.optionIds
            : []
        );
        for (const change of input.properties) {
          for (const id of change.addOptionIds) ids.add(String(id));
          for (const id of change.removeOptionIds) ids.delete(String(id));
        }
        properties = [
          {
            ...tagAssignment(
              typeof outcome === 'object' ? outcome.canonical : [...ids]
            ),
            id:
              (typeof outcome === 'object'
                ? outcome.assignmentId
                : undefined) ??
              properties[0]?.id ??
              ASSIGNMENT_ID,
          },
        ];
        return properties;
      },
      renameEntities: ({ inputs }: RenameEntitiesMutationVariables) => {
        const input = Array.isArray(inputs) ? inputs[0] : inputs;
        name = input.displayName;
        return {
          results: [
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [
                {
                  __typename: 'SoupUpdated',
                  item: {
                    ...soupDocument(DOCUMENT_ID, properties),
                    name,
                    displayName: name,
                  },
                },
              ],
            },
          ],
        };
      },
    };
    const result = await graphql({
      schema,
      source: request.query,
      rootValue,
      variableValues: request.variables,
      operationName: request.operationName,
    });
    if (result.errors)
      unexpected.push(...result.errors.map(({ message }) => message));
    if (delayNextQuery && request.operationName === 'EntityProperties') {
      delayNextQuery = false;
      const gate = deferred<void>();
      delayedQueries.push(() => gate.resolve());
      await gate.promise;
    }
    await route.fulfill({ headers: AUTHORITY_HEADERS, json: result });
  });
  // `?cache=disabled` runs without the local cache: its kill switch on.
  if (mode === 'disabled')
    await routeFlagPig(page, { 'disable-browser-turso-cache': true });
  await page.goto(
    `/tests/functional/optimistic-mutations/index.html?cache=${mode}`
  );
  try {
    await expect(page.getByTestId('ready')).toHaveText('ready');
  } catch (error) {
    await test.info().attach('cache-authority', {
      body: JSON.stringify(
        await page.evaluate(() => window.optimisticMutations.authorityState())
      ),
      contentType: 'application/json',
    });
    throw error;
  }
  expect(unexpected).toEqual([]);
  expect(await page.evaluate(() => window.optimisticMutations.hasCache())).toBe(
    mode !== 'disabled'
  );
  if (mode !== 'disabled') {
    // The lists render from the network before the access proof settles.
    await expect
      .poll(() => page.evaluate(() => window.optimisticMutations.authority()))
      .toMatchObject({
        account: 'functional-viewer',
        policy: CRM_ACCESS_POLICY,
        ready: true,
      });
  }
  if (mode === 'retired') {
    await page.evaluate(() => window.optimisticMutations.retireCache());
    expect(
      await page.evaluate(() => window.optimisticMutations.hasCache())
    ).toBe(false);
    await expect
      .poll(() =>
        page.evaluate(() => window.optimisticMutations.authorityState())
      )
      .toMatchObject({
        account: 'functional-viewer',
        allowed: true,
        authorization: { paused: false },
      });
    await expect(page.getByTestId('ready')).toHaveText('ready');
  }
  return {
    mutations,
    reads,
    unexpected,
    delayRead: () => {
      delayNextQuery = true;
    },
    delayedQueries,
    persisted: () => properties,
  };
}

for (const [button, outcome] of [
  ['Rename task', 'commit'],
  ['Rename task', 'reject'],
  // The resolver is keyed by mutation field, not by the document's text.
  ['Rename task by field', 'commit'],
  ['Rename task by field', 'reject'],
] as const) {
  test(`a local rename resolver changes only the subscribed field and ${outcome}s correctly via ${button}`, async ({
    page,
  }) => {
    const server = await mount(page, 'cached', [DOCS_TAG]);
    await expect(page.getByTestId('name')).toHaveText('Task under test');
    const before = await page.evaluate(() => window.optimisticMutations.read());
    await page.getByRole('button', { name: button, exact: true }).click();
    await expect(page.getByTestId('name')).toHaveText('Renamed task');
    await expectTags(page, ['docs']);
    await expect.poll(() => server.mutations.length).toBe(1);
    expect(
      await page.evaluate(
        () => window.optimisticMutations.read().unrelatedReads
      )
    ).toBe(before.unrelatedReads);
    server.mutations[0].reply(outcome);
    await expectSettled(
      page,
      outcome === 'commit' ? 1 : 0,
      outcome === 'reject' ? 1 : 0
    );
    await expect(page.getByTestId('name')).toHaveText(
      outcome === 'commit' ? 'Renamed task' : 'Task under test'
    );
    await expectTags(page, ['docs']);
    expect(
      await page.evaluate(
        () => window.optimisticMutations.read().unrelatedReads
      )
    ).toBe(before.unrelatedReads);
    expect(server.unexpected).toEqual([]);
  });
}

async function expectTags(page: Page, tags: string[]) {
  const text = [...tags].sort().join(',');
  await expect(page.getByTestId('detail')).toHaveText(text);
  await expect(page.getByTestId('list')).toHaveText(text);
  await expect(page.getByTestId('grouped')).toHaveText(text);
  if (await page.getByTestId('mirror').count())
    await expect(page.getByTestId('mirror')).toHaveText(text);
}

async function expectSettled(page: Page, completed: number, failures = 0) {
  await expect
    .poll(() => page.evaluate(() => window.optimisticMutations.read()))
    .toMatchObject({
      pending: false,
      overlay: false,
      completed,
      failures,
    });
}

async function expectNoDisappearance(page: Page, tag: string) {
  const trace = await page.evaluate(() => window.optimisticMutations.trace());
  for (const view of ['detail', 'list', 'grouped'] as const) {
    const start = trace.findIndex((value) => value[view].includes(tag));
    expect(start).toBeGreaterThanOrEqual(0);
    expect(
      trace.slice(start).every((value) => value[view].includes(tag)),
      `${view}: ${JSON.stringify(trace)}`
    ).toBe(true);
  }
}

for (const mode of ['cached', 'disabled', 'retired'] as const) {
  test.describe(mode, () => {
    test('a first tag is immediate in every subscriber and remains after success', async ({
      page,
    }) => {
      const server = await mount(page, mode);
      await expectTags(page, []);
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(1);
      expect(
        await page.evaluate(() => window.optimisticMutations.read())
      ).toMatchObject({ pending: true, overlay: true });
      if (mode === 'cached') {
        await expect
          .poll(() =>
            page.evaluate(() => window.optimisticMutations.read().raw)
          )
          .toEqual([DOCS_TAG]);
      }
      server.mutations[0].reply('commit');
      await expectSettled(page, 1);
      await expectTags(page, ['docs']);
      expect(
        await page.evaluate(() => window.optimisticMutations.read().assignments)
      ).toEqual([ASSIGNMENT_ID]);
      await expectNoDisappearance(page, 'docs');
      expect(server.unexpected).toEqual([]);
    });

    test('removing and re-adding a saved tag preserves assignment identity', async ({
      page,
    }) => {
      const server = await mount(page, mode, [DOCS_TAG]);
      await expectTags(page, ['docs']);
      await page
        .getByRole('button', { name: 'Remove docs', exact: true })
        .click();
      await expectTags(page, []);
      await expect.poll(() => server.mutations.length).toBe(1);
      server.mutations[0].reply('commit');
      await expectSettled(page, 1);
      await expectTags(page, []);
      await page.evaluate(() => window.optimisticMutations.clearTrace());
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(2);
      server.mutations[1].reply('commit');
      await expectSettled(page, 2);
      await expectTags(page, ['docs']);
      expect(
        await page.evaluate(() => window.optimisticMutations.read().assignments)
      ).toEqual([ASSIGNMENT_ID]);
      await expectNoDisappearance(page, 'docs');
      expect(server.unexpected).toEqual([]);
    });

    test('a rejected edit rolls every subscriber back to the previous saved selection', async ({
      page,
    }) => {
      const server = await mount(page, mode, [DOCS_TAG]);
      await page.getByRole('button', { name: 'Add blue', exact: true }).click();
      await expectTags(page, ['docs', 'blue']);
      await expect.poll(() => server.mutations.length).toBe(1);
      server.mutations[0].reply('reject');
      await expectSettled(page, 0, 1);
      await expectTags(page, ['docs']);
      expect(server.persisted()).toEqual([tagAssignment([DOCS_TAG])]);
      expect(server.unexpected).toEqual([]);
    });

    test('a recreated assignment replaces the cached relation when its save commits', async ({
      page,
    }) => {
      const server = await mount(page, mode, []);
      if (mode === 'cached')
        await page.evaluate(() =>
          window.optimisticMutations.delayCacheReads(250)
        );
      const recreatedId = '00000000-0000-4000-8000-000000000007';
      const readsBefore = [...server.reads];
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(1);
      server.mutations[0].reply({
        canonical: [DOCS_TAG],
        assignmentId: recreatedId,
      });
      await expectSettled(page, 1);
      await expectTags(page, ['docs']);
      expect(
        await page.evaluate(() => window.optimisticMutations.read().assignments)
      ).toEqual([recreatedId]);
      await expectNoDisappearance(page, 'docs');
      if (mode === 'cached') expect(server.reads).toEqual(readsBefore);
      expect(server.unexpected).toEqual([]);
    });

    test('the server can reconcile an optimistic selection to a different canonical value', async ({
      page,
    }) => {
      const server = await mount(page, mode);
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(1);
      server.mutations[0].reply({ canonical: [DOCS_TAG, BLUE_TAG] });
      await expectSettled(page, 1);
      await expectTags(page, ['docs', 'blue']);
      await expectNoDisappearance(page, 'docs');
      expect(server.unexpected).toEqual([]);
    });

    test('an older save cannot erase a newer pending edit', async ({
      page,
    }) => {
      const server = await mount(page, mode);
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(1);
      await page.getByRole('button', { name: 'Add blue', exact: true }).click();
      await expectTags(page, ['docs', 'blue']);
      expect(server.mutations).toHaveLength(1);
      server.mutations[0].reply('commit');
      await expect.poll(() => server.mutations.length).toBe(2);
      await expectTags(page, ['docs', 'blue']);
      server.mutations[1].reply('commit');
      await expectSettled(page, 2);
      await expectTags(page, ['docs', 'blue']);
      await expectNoDisappearance(page, 'blue');
      expect(server.unexpected).toEqual([]);
    });

    test('a subscriber can unmount during a save and remount with its committed value', async ({
      page,
    }) => {
      const server = await mount(page, mode);
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await page.getByRole('button', { name: 'Toggle subscriber' }).click();
      await expect(page.getByTestId('mirror')).toHaveCount(0);
      await expect.poll(() => server.mutations.length).toBe(1);
      server.mutations[0].reply('commit');
      await expectSettled(page, 1);
      await page.getByRole('button', { name: 'Toggle subscriber' }).click();
      await expect(page.getByTestId('mirror')).toHaveText('docs');
      await expectTags(page, ['docs']);
      expect(server.unexpected).toEqual([]);
    });
  });
}

for (const firstAssignment of [false, true]) {
  for (const stage of ['enqueue', 'commit'] as const) {
    test(`an incomplete property relation at ${stage} recovers before caller optimism clears (first=${firstAssignment})`, async ({
      page,
    }) => {
      const server = await mount(
        page,
        'cached',
        firstAssignment ? undefined : []
      );
      await page.evaluate(() =>
        window.optimisticMutations.delayCacheReads(250)
      );
      const readsBefore = server.reads.length;
      if (stage === 'enqueue')
        await page.evaluate(() =>
          window.optimisticMutations.addIncompletePropertyLink()
        );
      await page.getByRole('button', { name: 'Add docs', exact: true }).click();
      await expectTags(page, ['docs']);
      await expect.poll(() => server.mutations.length).toBe(1);
      if (stage === 'commit')
        await page.evaluate(() =>
          window.optimisticMutations.addIncompletePropertyLink()
        );
      server.mutations[0].reply({
        canonical: [DOCS_TAG],
        assignmentId: '00000000-0000-4000-8000-000000000007',
      });
      await expectSettled(page, 1);
      await expectTags(page, ['docs']);
      await expectNoDisappearance(page, 'docs');
      // Incomplete mounted queries may also refetch while the targeted repair
      // restores the parent; healthy commits above require no extra reads.
      expect(server.reads.slice(readsBefore)).toContain('EntityProperties');
      expect(server.unexpected).toEqual([]);
    });
  }
}

test('an offline queued mutation stays visible after the caller settles and commits on retry', async ({
  page,
}) => {
  const server = await mount(page, 'cached');
  await page.getByRole('button', { name: 'Add docs', exact: true }).click();
  await expectTags(page, ['docs']);
  await expect.poll(() => server.mutations.length).toBe(1);
  server.mutations[0].reply('disconnect');
  await expectSettled(page, 1);
  await expectTags(page, ['docs']);
  await expect.poll(() => server.mutations.length).toBe(2);
  server.mutations[1].reply('commit');
  await expect
    .poll(() =>
      page.evaluate(() => window.optimisticMutations.read().assignments)
    )
    .toEqual([ASSIGNMENT_ID]);
  await expectTags(page, ['docs']);
  await expectNoDisappearance(page, 'docs');
  expect(server.unexpected).toEqual([]);
});

for (const mode of ['cached', 'disabled'] as const) {
  test(`${mode}: a read started before the save cannot undo its committed selection`, async ({
    page,
  }) => {
    const server = await mount(page, mode, []);
    server.delayRead();
    await page.evaluate(() => {
      void window.optimisticMutations.refetch();
    });
    await expect.poll(() => server.delayedQueries.length).toBe(1);
    await page.getByRole('button', { name: 'Add docs', exact: true }).click();
    await expectTags(page, ['docs']);
    await expect.poll(() => server.mutations.length).toBe(1);
    server.mutations[0].reply('commit');
    await expectSettled(page, 1);
    server.delayedQueries[0]();
    await page.evaluate(() => window.optimisticMutations.waitForRead());
    await expect
      .poll(() => page.evaluate(() => window.optimisticMutations.read().raw))
      .toEqual([DOCS_TAG]);
    await expectTags(page, ['docs']);
    await expectNoDisappearance(page, 'docs');
    expect(server.unexpected).toEqual([]);
  });
}

for (const width of [1440, 390]) {
  test(`company picker uses resolved logos with stable fallbacks at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await mount(page, 'cached');
    const image = deferred<void>();
    await page.route('**/proxy?**', async (route) => {
      if (route.request().url().includes('failed.png')) return route.abort();
      await image.promise;
      await route.fulfill({
        contentType: 'image/png',
        headers: { 'access-control-allow-origin': '*' },
        body: Buffer.from(
          'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jh9sAAAAASUVORK5CYII=',
          'base64'
        ),
      });
    });
    await page.evaluate(() => window.optimisticMutations.showLogoPicker());
    await page.getByRole('combobox').fill('company');
    const logo = page.getByRole('option', { name: /Logo company/ });
    await expect(logo).toBeVisible();
    const before = await logo.boundingBox();
    await expect(logo.locator('svg')).toHaveCount(1);
    image.resolve();
    await expect(logo.locator('img')).toBeVisible();
    await expect
      .poll(() =>
        logo
          .locator('img')
          .evaluate(
            (img: HTMLImageElement) => img.complete && img.naturalWidth > 0
          )
      )
      .toBe(true);
    expect((await logo.boundingBox())?.height).toBe(before?.height);
    for (const name of [/Outline company/, /Failed company/]) {
      const row = page.getByRole('option', { name });
      await expect(row.locator('svg')).toHaveCount(1);
      await expect(row.locator('img')).toHaveCount(0);
    }
  });
}

// Real worker restore and membership transitions share the functional CI suite.
test.describe('Mail cache handoffs', () => {
  test.beforeEach(async ({ page, baseURL }) => {
    await page.routeWebSocket('**', (socket) => socket.close());
    await page.route('**/*', async (route) => {
      if (new URL(route.request().url()).origin !== baseURL) {
        await route.abort();
        return;
      }
      await route.continue();
    });
  });
  test.afterEach(async ({ page }, testInfo) => {
    if (testInfo.status === testInfo.expectedStatus || page.isClosed()) return;
    const state = await page.evaluate(() =>
      window.mailFlicker?.stopRecording()
    );
    await testInfo.attach('cache-and-rows', {
      body: JSON.stringify(state, null, 2),
      contentType: 'application/json',
    });
  });

  function heldResponse() {
    return {
      requested: Promise.withResolvers<void>(),
      release: Promise.withResolvers<void>(),
    };
  }

  for (const direction of ['first-mount', 'server-to-local'] as const) {
    test(`a restored email stays visible through the ${direction} handoff`, async ({
      page,
    }, testInfo) => {
      const network = heldResponse();
      const returned = [20, 18, 16, 8];
      await page.route('**/__mail-flicker/graphql', async (route) => {
        network.requested.resolve();
        await network.release.promise;
        await route.fulfill({
          json: {
            data: response(direction === 'first-mount' ? SERVER_IDS : returned),
          },
        });
      });
      const parameters =
        direction === 'first-mount' ? 'restore=18' : 'seed=server';
      await page.goto(
        `/tests/functional/mail-cache/index.html?scope=restore-${crypto.randomUUID()}&${parameters}`
      );
      await network.requested.promise;
      const rows = page.locator('[data-thread-id]');
      const restored = page.locator(`[data-thread-id="${id(18)}"]`);
      const list = page.locator('#mail-list');
      if (direction === 'first-mount') {
        await expect(rows).toHaveCount(CACHED_IDS.length);
        await expect(restored).toBeVisible();
      } else {
        await page.evaluate(() => window.mailFlicker.releaseLocalReads());
        await expect(list).toHaveAttribute('data-source', 'local');
        await expect(rows).toHaveCount(SERVER_IDS.length);
        await page.evaluate(() => {
          window.mailFlicker.holdLocalReads();
          window.mailFlicker.startRestore(18);
        });
      }
      await page.evaluate(() => window.mailFlicker.startRecording());
      network.release.resolve();
      await expect(restored).toBeVisible();
      await expect(rows).toHaveCount(returned.length);
      // The HTTP page is durably written while the local through-read is held.
      // The row must survive that handoff, not only appear in the HTTP render.
      await expect(list).toHaveAttribute('data-pending-writes', '0');
      await expect(list).toHaveAttribute('data-source', 'network');
      const handoff = await page.evaluate(() =>
        window.mailFlicker.captureRecording()
      );
      const firstReturned = handoff.timeline.findIndex((state) =>
        state.ids.includes(id(18))
      );
      expect(firstReturned).toBeGreaterThanOrEqual(0);
      expect(
        handoff.timeline
          .slice(firstReturned)
          .every((state) => state.ids.includes(id(18)))
      ).toBe(true);
      await page.screenshot({ path: testInfo.outputPath(`${direction}.png`) });
      await page.evaluate(() => window.mailFlicker.releaseLocalReads());
      await expect(list).toHaveAttribute('data-cache-maintained', 'true');
      // A completed current-baseline evaluation still decides membership.
      const expected = (
        direction === 'first-mount' ? SERVER_IDS : returned
      ).map(id);
      await expect(rows).toHaveCount(expected.length);
      expect(
        await rows.evaluateAll((elements) =>
          elements.map((element) => element.getAttribute('data-thread-id'))
        )
      ).toEqual(expected);
      const settled = await page.evaluate(() =>
        window.mailFlicker.stopRecording()
      );
      if (direction === 'server-to-local') {
        const firstReturned = settled.timeline.findIndex((state) =>
          state.ids.includes(id(18))
        );
        expect(firstReturned).toBeGreaterThanOrEqual(0);
        expect(
          settled.timeline
            .slice(firstReturned)
            .every((state) => state.ids.includes(id(18)))
        ).toBe(true);
      }
      const evidence = testInfo.outputPath('restore-handoff.json');
      await writeFile(evidence, JSON.stringify({ handoff, settled }, null, 2));
      await testInfo.attach('restore-handoff', {
        path: evidence,
        contentType: 'application/json',
      });
      expect(settled.cacheErrors).toEqual([]);
    });
  }

  for (const result of ['emails', 'empty'] as const) {
    test(`a cold Noise tab stays loading until its first server result: ${result}`, async ({
      page,
    }) => {
      const network = heldResponse();
      await page.route('**/__mail-flicker/graphql', async (route) => {
        const request: { variables: SoupQueryVariables } = route
          .request()
          .postDataJSON();
        const initial = request.variables.input.initial;
        const noise =
          initial?.filters?.emailFilter?.tree?.literal?.importance === false;
        if (!noise) {
          await route.fulfill({ json: { data: response([]) } });
          return;
        }
        network.requested.resolve();
        await network.release.promise;
        await route.fulfill({
          json: { data: response(result === 'emails' ? SERVER_IDS : []) },
        });
      });
      await page.goto(
        `/tests/functional/mail-cache/index.html?scope=cold-noise-${crypto.randomUUID()}&seed=false&tab=signal`
      );
      await page.evaluate(() => window.mailFlicker.releaseLocalReads());
      const list = page.locator('#mail-list');
      const rows = page.locator('[data-thread-id]');
      await expect(list).toHaveAttribute('data-source', 'network');
      await expect(list).toHaveAttribute('aria-busy', 'false');
      await page.getByRole('button', { name: 'Noise', exact: true }).click();
      await network.requested.promise;
      await page.evaluate(() => window.mailFlicker.releaseLocalReads());
      // The real worker has finished its empty local query, while HTTP is still
      // held. That is incomplete mailbox coverage, not a confirmed empty tab.
      await expect(list).toHaveAttribute('data-source', 'local');
      await expect(rows).toHaveCount(0);
      await expect(list).toHaveAttribute('aria-busy', 'true');
      network.release.resolve();
      await expect(list).toHaveAttribute('data-source', 'network');
      await expect(list).toHaveAttribute('aria-busy', 'false');
      await expect(rows).toHaveCount(
        result === 'emails' ? SERVER_IDS.length : 0
      );
      expect(
        await page.evaluate(
          () => window.mailFlicker.stopRecording().cacheErrors
        )
      ).toEqual([]);
    });
  }

  test('Noise never reintroduces repaired stale threads between cached and network renders', async ({
    page,
  }, testInfo) => {
    const scope = `mail-flicker-${crypto.randomUUID()}`;
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    let network = heldResponse();
    let noiseRequests = 0;
    await page.route('**/__mail-flicker/graphql', async (route) => {
      const request: { variables: SoupQueryVariables } = route
        .request()
        .postDataJSON();
      const initial = request.variables.input.initial;
      const noise =
        initial?.emailView === 'INBOX' &&
        initial.filters?.emailFilter?.tree?.literal?.importance === false;
      if (noise) {
        noiseRequests += 1;
        const current = network;
        current.requested.resolve();
        await current.release.promise;
      }
      await route.fulfill({
        json: { data: response(noise ? SERVER_IDS : []) },
      });
    });
    await page.goto(`/tests/functional/mail-cache/index.html?scope=${scope}`);
    const rows = page.locator('[data-thread-id]');
    const list = page.locator('#mail-list');
    const expected = SERVER_IDS.map(id);

    // Positive control: on an unrepaired first visit, the observer must see the
    // stale local rows and their removal. This proves it can detect the flash.
    await network.requested.promise;
    await expect(rows).toHaveCount(CACHED_IDS.length);
    await page.evaluate(() => window.mailFlicker.startRecording());
    await page.evaluate(() => window.mailFlicker.releaseLocalReads());
    await expect(list).toHaveAttribute('data-source', 'local');
    await expect(list).toHaveAttribute('aria-busy', 'false');
    network.release.resolve();
    await expect(list).toHaveAttribute('data-source', 'network');
    await expect(rows).toHaveCount(SERVER_IDS.length);
    const initial = await page.evaluate(() =>
      window.mailFlicker.stopRecording()
    );
    expect(
      initial.timeline.some((snapshot) =>
        STALE_IDS.every((n) => snapshot.ids.includes(id(n)))
      )
    ).toBe(true);
    expect(initial.timeline.at(-1)?.ids).toEqual(expected);

    const visits = [];
    for (const visit of ['first-return', 'second-return', 'opfs-reload']) {
      network = heldResponse();
      if (visit === 'opfs-reload') {
        await page.goto('about:blank');
        await page.goto(
          `/tests/functional/mail-cache/index.html?scope=${scope}&seed=false`
        );
      } else {
        await page.getByRole('button', { name: 'Drafts', exact: true }).click();
        await expect(list).toHaveAttribute('data-tab', 'drafts');
        await expect(list).toHaveAttribute('data-source', 'network');
        await page.getByRole('button', { name: 'Inbox', exact: true }).click();
        await expect(list).toHaveAttribute('data-tab', 'signal');
        await expect(list).toHaveAttribute('data-source', 'network');
        await page.getByRole('button', { name: 'Noise', exact: true }).click();
      }
      await network.requested.promise;
      // First show the persisted server baseline. Then allow the real local
      // evaluation, while HTTP is still held. No fixed delay or frame sampling.
      await expect(rows).toHaveText(['Thread 20', 'Thread 16', 'Thread 8']);
      await page.evaluate(() => window.mailFlicker.startRecording());
      await page.evaluate(() => window.mailFlicker.releaseLocalReads());
      await expect(list).toHaveAttribute('data-source', 'local');
      const localIds = await rows.evaluateAll((elements) =>
        elements.map((element) => element.getAttribute('data-thread-id'))
      );
      network.release.resolve();
      await expect(list).toHaveAttribute('data-source', 'network');
      const observation = await page.evaluate(() =>
        window.mailFlicker.stopRecording()
      );
      visits.push({ visit, localIds, ...observation });
    }
    const evidence = testInfo.outputPath('rendered-row-transitions.json');
    await writeFile(evidence, JSON.stringify({ initial, visits }, null, 2));
    await testInfo.attach('rendered-row-transitions', {
      path: evidence,
      contentType: 'application/json',
    });
    expect(errors).toEqual([]);
    expect(noiseRequests).toBe(4);
    for (const observation of visits) {
      expect(observation.cacheErrors).toEqual([]);
      // Assert every recorded DOM state, not just an eventually correct list.
      // Without the Rust repair this is [server, server+stale, server].
      expect(
        observation.timeline.map((snapshot) => snapshot.ids),
        JSON.stringify(observation, null, 2)
      ).toEqual([expected]);
      expect(observation.localIds).toEqual(expected);
    }
  });
});
