import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import { ok } from 'neverthrow';
import { beforeEach, expect, it, vi } from 'vitest';
import { fetchPrLinks } from './pr-links-query';

const soup = vi.hoisted(() => ({
  requests: [] as { variables: { input: unknown }; options: unknown }[],
  rows: [] as { id: string }[],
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
            taskIds: [TASK(n)],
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
});

it('reads tasks, opening sessions and companies by id, once per kind', async () => {
  soup.rows = [task(0), task(1), session(0), session(1), company(0)];

  const page = await fetchPrLinks([pullRequest(0), pullRequest(1)]);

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

// Resetting modules re-evaluates the whole Soup client graph on import, about
// a second locally and near the 5 s default on loaded CI runners.
const MODULE_RESET_TIMEOUT_MS = 20_000;

it('sends no Soup request for a kind with no ids', {
  timeout: MODULE_RESET_TIMEOUT_MS,
}, async () => {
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
