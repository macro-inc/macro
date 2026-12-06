import { beforeEach, expect, it, vi } from 'vitest';
import { fetchCrmExportCompanies } from './export';

type Page = { items: unknown[]; nextCursor: string | null };

const NIL = '00000000-0000-0000-0000-000000000000';
const MAX_REQUESTS = 10;

const soup = vi.hoisted(() => ({
  pages: new Map<string | null, Page>(),
  requests: [] as { variables: unknown; options: unknown }[],
}));

// The transport answers each cursor with its records; mapping runs for real.
vi.mock('@service-storage/graphql-soup-fetch', async (importOriginal) => {
  const real =
    await importOriginal<
      typeof import('@service-storage/graphql-soup-fetch')
    >();
  return {
    ...real,
    fetchGraphqlSoupRecords: async (
      _document: unknown,
      variables: { input: { initial?: unknown; continuation?: unknown } },
      options: unknown
    ) => {
      soup.requests.push({ variables, options });
      // Fail rather than spin if the export stops noticing a repeated cursor.
      if (soup.requests.length > MAX_REQUESTS)
        throw new Error('The export kept paging');
      const cursor =
        (variables.input.continuation as { cursor?: string } | undefined)
          ?.cursor ?? null;
      const page = soup.pages.get(cursor);
      if (!page) throw new Error(`No page for cursor ${cursor}`);
      return page;
    },
  };
});

const companyId = (n: number) =>
  `20000000-0000-4000-8000-${String(n).padStart(12, '0')}`;

function company(n: number) {
  return {
    __typename: 'GraphqlSoupCrmCompany',
    id: companyId(n),
    entityType: 'CRM_COMPANY',
    displayName: `Company ${n}`,
    crmCompanyName: `Company ${n}`,
    description: null,
    emailSync: false,
    hidden: false,
    createdAt: '2026-11-01T00:00:00Z',
    updatedAt: '2026-11-02T00:00:00Z',
    viewedAt: null,
    domains: [`company-${n}.example.com`],
    cacheProjection: null,
    frecencyScore: null,
    isFavorited: false,
    crmTeamId: '90000000-0000-4000-8000-000000000001',
    properties: [],
  };
}

function document(n: number) {
  return {
    __typename: 'GraphqlSoupDocument',
    appearance: null,
    id: `10000000-0000-4000-8000-${String(n).padStart(12, '0')}`,
    entityType: 'DOCUMENT',
    displayName: `Notes ${n}`,
    documentName: `Notes ${n}`,
    ownerId: 'macro|person@example.com',
    fileType: 'md',
    projectId: null,
    viewedAt: null,
    deletedAt: null,
    cacheProjection: null,
    frecencyScore: null,
    isFavorited: false,
    createdAt: '2026-11-01T00:00:00Z',
    updatedAt: '2026-11-02T00:00:00Z',
    subType: null,
    properties: [],
  };
}

const range = (from: number, to: number) =>
  Array.from({ length: to - from }, (_, index) => from + index);

beforeEach(() => {
  soup.pages.clear();
  soup.requests.length = 0;
});

it('reads every page of visible companies from the server, once each', async () => {
  soup.pages.set(null, {
    items: range(0, 500).map(company),
    nextCursor: 'page-2',
  });
  soup.pages.set('page-2', {
    items: [...range(500, 1000).map(company), document(1)],
    nextCursor: 'page-3',
  });
  // A company repeated across pages is exported once.
  soup.pages.set('page-3', {
    items: [company(999), company(1000)],
    nextCursor: null,
  });
  const progress: number[] = [];

  const companies = await fetchCrmExportCompanies(
    new AbortController().signal,
    (count) => progress.push(count)
  );

  expect(companies.map((entity) => entity.id)).toEqual(
    range(0, 1001).map(companyId)
  );
  expect(companies.every((entity) => entity.type === 'crm_company')).toBe(true);
  expect(progress).toEqual([500, 1000, 1001]);
  expect(soup.requests).toHaveLength(3);
  for (const request of soup.requests) {
    expect(request.options).toMatchObject({
      requestPolicy: 'network-only',
      allowOfflineFallback: false,
    });
  }
  // Hidden companies stay on the server: the request asks for visible ones.
  expect(soup.requests[0]?.variables).toMatchObject({
    input: {
      initial: {
        limit: 500,
        sortMethod: 'UPDATED_AT',
        filters: {
          crmCompanyFilter: { literal: { hidden: false } },
        },
      },
    },
  });
  expect(soup.requests[1]?.variables).toMatchObject({
    input: { continuation: { cursor: 'page-2' } },
  });
});

it('stops when the server hands back a cursor it already gave', async () => {
  soup.pages.set(null, { items: [company(1)], nextCursor: 'page-2' });
  soup.pages.set('page-2', { items: [company(2)], nextCursor: 'page-2' });

  await expect(
    fetchCrmExportCompanies(new AbortController().signal, () => {})
  ).rejects.toThrow('Export pagination did not advance');
  expect(soup.requests).toHaveLength(2);
});

it('sends nothing once aborted', async () => {
  const controller = new AbortController();
  controller.abort();

  await expect(
    fetchCrmExportCompanies(controller.signal, () => {})
  ).rejects.toThrow();
  expect(soup.requests).toHaveLength(0);
});

it('sends its recorded inputs, byte for byte', async () => {
  soup.pages.set(null, { items: [company(1)], nextCursor: 'page-2' });
  soup.pages.set('page-2', { items: [company(2)], nextCursor: null });

  await fetchCrmExportCompanies(new AbortController().signal, () => {});

  expect(
    soup.requests.map((request) => JSON.stringify(request.variables))
  ).toEqual([
    JSON.stringify({
      input: {
        initial: {
          limit: 500,
          expand: true,
          sortMethod: 'UPDATED_AT',
          filters: {
            calendarEventFilter: { literal: { id: NIL } },
            documentFilter: { literal: { id: NIL } },
            projectFilter: { literal: { projectId: NIL } },
            chatFilter: { literal: { chatId: NIL } },
            emailFilter: { tree: { literal: { threadId: NIL } } },
            channelFilter: { literal: { channelId: NIL } },
            channelThreadFilter: { literal: { threadId: NIL } },
            callFilter: { literal: { callId: NIL } },
            crmCompanyFilter: { literal: { hidden: false } },
            foreignEntityFilter: { literal: { id: NIL } },
          },
        },
      },
    }),
    JSON.stringify({
      input: { continuation: { cursor: 'page-2', expand: true } },
    }),
  ]);
});
