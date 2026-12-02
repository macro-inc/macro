import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { agentSessionPullRequestKeys } from '@queries/agent-session/keys';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import {
  fetchPrLinks,
  projectPrLinksPage,
  usePrLinksQuery,
} from './pr-links-query';

const soup = vi.hoisted(() => ({
  requests: [] as { variables: { input: unknown }; options: unknown }[],
  rows: [] as { id: string }[],
  taskIds: [] as string[][],
}));

const catalog = vi.hoisted(() => ({
  read: undefined as (() => TaskStatusCategories) | undefined,
}));
vi.mock('@property/hooks/useSystemTaskStatusCategories', () => ({
  useSystemTaskStatusCategories: () => () => catalog.read?.() ?? new Map(),
}));

// The transport answers with the rows a request names; mapping runs for real.
vi.mock('@service-storage/graphql-soup-fetch', async (importOriginal) => {
  const real =
    await importOriginal<
      typeof import('@service-storage/graphql-soup-fetch')
    >();
  return {
    ...real,
    fetchGraphqlSoupRecords: async (
      _document: unknown,
      variables: { input: unknown },
      options: unknown
    ) => {
      soup.requests.push({ variables, options });
      const named = JSON.stringify(variables.input);
      return {
        items: soup.rows.filter((row) => named.includes(`"${row.id}"`)),
        nextCursor: null,
      };
    },
  };
});

const id = (kind: number, n: number) =>
  `${kind}0000000-0000-4000-8000-${String(n).padStart(12, '0')}`;
const TASK = (n: number) => id(1, n);
const COMPANY = (n: number) => id(2, n);
const SESSION = (n: number) => id(3, n);

vi.mock('@service-agent-harness/client', () => ({
  agentHarnessServiceClient: {
    sessionsForPullRequests: async (urls: string[]) =>
      ok({
        pullRequests: urls.map((url, n) => ({
          url,
          sessions: [
            {
              sessionId: SESSION(n),
              source: 'agent',
              threadParent: null,
              originMessageId: null,
            },
          ],
        })),
      }),
  },
}));

vi.mock('@service-storage/client', async (importOriginal) => {
  const real = await importOriginal<typeof import('@service-storage/client')>();
  return {
    ...real,
    storageServiceClient: {
      ...real.storageServiceClient,
      getGithubPullRequestTasks: async (args: { githubKeys: string[] }) =>
        ok({
          pullRequests: args.githubKeys.map((githubKey, n) => ({
            githubKey,
            taskIds: soup.taskIds[n] ?? [TASK(n)],
          })),
        }),
    },
  };
});

const TS = '2026-11-20T10:00:00Z';

function property(definition: string, value: unknown, dataType: string) {
  return {
    id: `${definition}-value`,
    propertyDefinitionId: definition,
    displayName: 'Property',
    dataType,
    isMultiSelect: false,
    specificEntityType: null,
    isSystem: true,
    isMetadata: false,
    value,
  };
}

function task(n: number) {
  return {
    __typename: 'GraphqlSoupDocument',
    appearance: null,
    id: TASK(n),
    entityType: 'DOCUMENT',
    displayName: `Task ${n}`,
    documentName: `Task ${n}`,
    ownerId: 'macro|person@example.com',
    fileType: 'md',
    projectId: null,
    viewedAt: null,
    deletedAt: null,
    cacheProjection: null,
    frecencyScore: null,
    isFavorited: false,
    createdAt: TS,
    updatedAt: TS,
    subType: { __typename: 'GraphqlTaskSubType', isCompleted: false },
    properties: [
      property(
        SYSTEM_PROPERTY_IDS.PRIORITY,
        {
          __typename: 'GraphqlSelectOptionPropertyValue',
          optionIds: [PROPERTY_OPTION_IDS.PRIORITY.HIGH],
        },
        'SELECT_STRING'
      ),
      property(
        SYSTEM_PROPERTY_IDS.COMPANIES,
        {
          __typename: 'GraphqlEntityReferencePropertyValue',
          references: [
            {
              entityId: COMPANY(n),
              entityType: 'CRM_COMPANY',
              specificMessageId: null,
            },
          ],
        },
        'ENTITY'
      ),
    ],
  };
}

function session(n: number) {
  return {
    __typename: 'GraphqlSoupAgentSession',
    id: SESSION(n),
    entityType: 'AGENT_SESSION',
    displayName: `Session ${n}`,
    sessionName: `Session ${n}`,
    archivedBy: null,
    archivedAt: null,
    ownerId: 'macro|person@example.com',
    botId: 'bot',
    harness: 'claude',
    repoUrl: null,
    repoBranch: null,
    pullRequestUrl: null,
    workingBranch: null,
    pullRequestState: null,
    pullRequestId: null,
    turnState: null,
    bot: null,
    threadId: null,
    source: 'USER',
    visibility: 'PRIVATE',
    status: 'acp_ready',
    createdAt: TS,
    updatedAt: TS,
    viewedAt: null,
    cacheProjection: null,
    frecencyScore: null,
    isFavorited: false,
    properties: [],
  };
}

function company(n: number) {
  return {
    __typename: 'GraphqlSoupCrmCompany',
    id: COMPANY(n),
    entityType: 'CRM_COMPANY',
    displayName: `Company ${n}`,
    crmCompanyName: `Company ${n}`,
    description: null,
    emailSync: false,
    hidden: false,
    createdAt: TS,
    updatedAt: TS,
    viewedAt: null,
    domains: [],
    cacheProjection: null,
    frecencyScore: null,
    isFavorited: false,
    crmTeamId: 'team',
    properties: [],
  };
}

const pullRequest = (n: number) => ({
  url: `https://example.com/repo/pull/${n}`,
  githubKey: `repo#${n}`,
  labels: [],
});

beforeEach(() => {
  soup.requests.length = 0;
  soup.rows = [];
  soup.taskIds = [];
  catalog.read = undefined;
});

it('reads tasks, opening sessions and companies by id, once per kind', async () => {
  soup.rows = [task(0), task(1), session(0), session(1), company(0)];

  const page = projectPrLinksPage(
    await fetchPrLinks([pullRequest(0), pullRequest(1)])
  );

  expect(soup.requests.map((request) => request.variables.input)).toEqual([
    buildGraphqlEntitiesSoupInput([
      { entityType: 'DOCUMENT', entityId: TASK(0) },
      { entityType: 'DOCUMENT', entityId: TASK(1) },
    ]),
    buildGraphqlEntitiesSoupInput([
      { entityType: 'AGENT_SESSION', entityId: SESSION(0) },
      { entityType: 'AGENT_SESSION', entityId: SESSION(1) },
    ]),
    buildGraphqlEntitiesSoupInput([
      { entityType: 'COMPANY', entityId: COMPANY(0) },
      { entityType: 'COMPANY', entityId: COMPANY(1) },
    ]),
  ]);
  for (const request of soup.requests)
    expect(request.options).toMatchObject({ requestPolicy: 'network-only' });

  const first = page.links.get(pullRequest(0).url);
  expect(first?.tasks).toEqual([
    {
      id: TASK(0),
      name: 'Task 0',
      priority: 'high',
      closed: false,
      companyIds: [COMPANY(0)],
    },
  ]);
  expect(first?.sessions).toMatchObject([
    { id: SESSION(0), harness: 'claude' },
  ]);
  // A company the viewer cannot read is left out of the links.
  expect([...page.companies.keys()]).toEqual([COMPANY(0)]);
  expect(first?.companyIds).toEqual([COMPANY(0)]);
  expect(page.links.get(pullRequest(1).url)?.companyIds).toEqual([]);
});

it('reprojects retained task statuses without refetching links or exposing hidden companies', async () => {
  const finished = task(0);
  const active = task(1);
  const unknown = task(2);
  finished.properties.push(
    property(
      SYSTEM_PROPERTY_IDS.STATUS,
      {
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds: ['custom-finished'],
      },
      'SELECT_STRING'
    )
  );
  active.properties.push(
    property(
      SYSTEM_PROPERTY_IDS.STATUS,
      {
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds: ['custom-active'],
      },
      'SELECT_STRING'
    )
  );
  active.properties[0] = property(
    SYSTEM_PROPERTY_IDS.PRIORITY,
    {
      __typename: 'GraphqlSelectOptionPropertyValue',
      optionIds: [PROPERTY_OPTION_IDS.PRIORITY.LOW],
    },
    'SELECT_STRING'
  );
  unknown.properties.push(
    property(
      SYSTEM_PROPERTY_IDS.STATUS,
      {
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds: ['unavailable'],
      },
      'SELECT_STRING'
    )
  );
  unknown.subType.isCompleted = true;
  soup.rows = [finished, active, unknown, company(0)];
  soup.taskIds = [[TASK(0), TASK(1)], [TASK(2)]];
  const snapshot = await fetchPrLinks([pullRequest(0), pullRequest(1)]);
  const reads = soup.requests.length;
  const unresolved = projectPrLinksPage(snapshot, new Map());
  expect(unresolved.links.get(pullRequest(0).url)?.priority.id).toBe('high');

  const categorized = projectPrLinksPage(
    snapshot,
    new Map([
      ['custom-finished', 'completed'],
      ['custom-active', 'started'],
    ])
  );
  const link = categorized.links.get(pullRequest(0).url);
  expect(link?.tasks.map(({ id, closed }) => ({ id, closed }))).toEqual([
    { id: TASK(1), closed: false },
    { id: TASK(0), closed: true },
  ]);
  expect(link?.priority.id).toBe('low');
  expect(link?.companyIds).toEqual([COMPANY(0)]);
  expect(categorized.links.get(pullRequest(1).url)?.tasks[0].closed).toBe(
    false
  );

  const changed = projectPrLinksPage(
    snapshot,
    new Map([
      ['custom-finished', 'started'],
      ['custom-active', 'canceled'],
    ])
  );
  expect(changed.links.get(pullRequest(0).url)?.priority.id).toBe('high');
  expect(changed.links.get(pullRequest(0).url)?.tasks[0].id).toBe(TASK(0));
  expect(link?.tasks[1].closed).toBe(true);
  expect(
    projectPrLinksPage(snapshot, new Map())
      .links.get(pullRequest(0).url)
      ?.tasks.every((task) => !task.closed)
  ).toBe(true);
  expect(soup.requests).toHaveLength(reads);

  createRoot((dispose) => {
    const client = new QueryClient();
    const targets = [pullRequest(0), pullRequest(1)];
    client.setQueryData(
      agentSessionPullRequestKeys.linksForPullRequests(
        targets.map((target) => target.url)
      ).queryKey,
      snapshot
    );
    const [categories, setCategories] = createSignal<TaskStatusCategories>(
      new Map()
    );
    catalog.read = categories;
    let query: ReturnType<typeof usePrLinksQuery> | undefined;
    createComponent(QueryClientProvider, {
      client,
      get children() {
        query = usePrLinksQuery(() => targets);
        return null;
      },
    });
    expect(query?.linksFor(targets[0].url)?.priority.id).toBe('high');
    setCategories(
      new Map([
        ['custom-finished', 'completed'],
        ['custom-active', 'started'],
      ])
    );
    expect(query?.linksFor(targets[0].url)?.priority.id).toBe('low');
    setCategories(new Map());
    expect(query?.linksFor(targets[0].url)?.priority.id).toBe('high');
    expect(soup.requests).toHaveLength(reads);
    dispose();
    client.clear();
  });
});
it('sends no Soup request for a kind with no ids', async () => {
  vi.doMock('@service-agent-harness/client', () => ({
    agentHarnessServiceClient: {
      sessionsForPullRequests: async () => ok({ pullRequests: [] }),
    },
  }));
  vi.resetModules();
  const { fetchPrLinks: fetchWithoutSessions } = await import(
    './pr-links-query'
  );
  soup.rows = [task(0)];

  await fetchWithoutSessions([pullRequest(0)]);

  expect(
    soup.requests.map((request) => JSON.stringify(request.variables.input))
  ).toEqual([
    JSON.stringify(
      buildGraphqlEntitiesSoupInput([
        { entityType: 'DOCUMENT', entityId: TASK(0) },
      ])
    ),
    JSON.stringify(
      buildGraphqlEntitiesSoupInput([
        { entityType: 'COMPANY', entityId: COMPANY(0) },
      ])
    ),
  ]);
});
