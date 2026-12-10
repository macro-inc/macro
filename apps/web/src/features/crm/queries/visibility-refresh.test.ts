import { propertiesKeys } from '@queries/properties/keys';
import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { expect, it } from 'vitest';
import { crmKeys } from './keys';
import {
  type CrmVisibilityChange,
  patchVisibilityDetails,
  patchVisibilitySnapshot,
  refreshVisibilityDetails,
  visibilityDetailsFilter,
} from './visibility-refresh';

async function applyVisibilityChange(
  client: QueryClient,
  change: CrmVisibilityChange
) {
  const patched = await patchVisibilityDetails(client, change);
  await refreshVisibilityDetails(client, change, patched);
}

it('updates cached suggestion pages and parent contacts without touching documents, dates, cursors or other companies', () => {
  const date = new Date('2026-10-15');
  const data = {
    pages: [
      {
        contacts: [
          {
            __typename: 'GraphqlSoupCrmContact',
            id: 'contact-1',
            contactCompanyId: 'company-1',
            hidden: false,
          },
          {
            __typename: 'GraphqlSoupCrmContact',
            id: 'contact-2',
            contactCompanyId: 'company-2',
            hidden: false,
          },
        ],
        items: [
          { tag: 'crmCompany', data: { id: 'company-1', hidden: false } },
          { tag: 'document', data: { id: 'company-1', hidden: false, date } },
        ],
        nextCursor: 'next',
      },
    ],
    pageParams: [null],
  };
  const result = patchVisibilitySnapshot(data, {
    kind: 'company',
    id: 'company-1',
    hidden: true,
  }) as typeof data;
  expect(result.pages[0].contacts.map((contact) => contact.hidden)).toEqual([
    true,
    false,
  ]);
  expect(result.pages[0].items[0].data.hidden).toBe(true);
  expect(result.pages[0].items[1]).toEqual(data.pages[0].items[1]);
  expect(result.pages[0].items[1].data.date).toBe(date);
  expect(result.pages[0].nextCursor).toBe('next');
  expect(result.pageParams).toEqual([null]);
});

it('cancels pre-save REST reads before applying confirmed state', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact('contact-1').queryKey;
  const contact = { id: 'contact-1', companyId: 'company-1', hidden: false };
  client.setQueryData(key, contact);
  let release!: (value: typeof contact) => void;
  const read = client
    .fetchQuery({
      queryKey: key,
      queryFn: () =>
        new Promise<typeof contact>((resolve) => {
          release = resolve;
        }),
    })
    .catch(() => undefined);
  await applyVisibilityChange(client, {
    kind: 'contact',
    id: 'contact-1',
    hidden: true,
  });
  release(contact);
  await read;
  expect(client.getQueryData(key)).toEqual({ ...contact, hidden: true });
  client.clear();
});

it('patches company-capable search pages and cancels old responses without touching unrelated search', async () => {
  const client = new QueryClient();
  const companyKey = [
    'soup',
    'search',
    { page_size: 20 },
    { query: 'example', include_crm: true },
  ];
  const documentKey = ['soup', 'search', {}, { query: 'example' }];
  const otherCompanyKey = [
    'soup',
    'search',
    {},
    {
      query: 'example',
      include_crm: true,
      filters: { crm_company_filters: { company_ids: ['company-2'] } },
    },
  ];
  const page = {
    pages: [
      {
        results: [
          { type: 'company', id: 'company-1', hidden: false },
          { type: 'document', id: 'company-1', hidden: false },
        ],
        next_cursor: 'more',
      },
    ],
    pageParams: [null],
  };
  for (const key of [companyKey, documentKey, otherCompanyKey])
    client.setQueryData(key, page);
  let release!: (value: typeof page) => void;
  const read = client
    .fetchQuery({
      queryKey: companyKey,
      queryFn: () =>
        new Promise<typeof page>((resolve) => {
          release = resolve;
        }),
    })
    .catch(() => undefined);
  await applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    hidden: true,
  });
  release(page);
  await read;
  expect(client.getQueryData(companyKey)).toEqual({
    ...page,
    pages: [
      {
        ...page.pages[0],
        results: [
          { type: 'company', id: 'company-1', hidden: true },
          page.pages[0].results[1],
        ],
      },
    ],
  });
  expect(client.getQueryData(documentKey)).toEqual(page);
  expect(client.getQueryData(otherCompanyKey)).toEqual(page);
  await applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    hidden: false,
  });
  expect(client.getQueryData(companyKey)).toEqual(page);
  client.clear();
});

it('archives a contact in place in Team lists and refreshes only the lists it can move between', async () => {
  const client = new QueryClient();
  const row = { id: 'contact-1', companyId: 'company-1', hidden: false };
  const team = (companyId: string, archived: boolean) => [
    ...crmKeys.companyContacts(companyId).queryKey,
    archived,
    '',
  ];
  const page = {
    pages: [{ contacts: [row], nextCursor: null, search: '' }],
    pageParams: [null],
  };
  client.setQueryData(team('company-1', false), page);
  client.setQueryData(team('company-1', true), {
    pages: [{ contacts: [], nextCursor: null, search: '' }],
    pageParams: [null],
  });
  client.setQueryData(team('company-2', false), page);
  const affected = (change: Parameters<typeof visibilityDetailsFilter>[0]) =>
    client
      .getQueryCache()
      .findAll({ predicate: visibilityDetailsFilter(change) })
      .map((query) => query.queryKey);

  expect(affected({ kind: 'company', id: 'company-1', hidden: true })).toEqual([
    team('company-1', false),
    team('company-1', true),
  ]);
  expect(affected({ kind: 'contact', id: 'contact-1', hidden: true })).toEqual([
    team('company-1', false),
    team('company-1', true),
    team('company-2', false),
  ]);

  await applyVisibilityChange(client, {
    kind: 'contact',
    id: 'contact-1',
    hidden: true,
  });
  expect(client.getQueryData(team('company-1', false))).toEqual({
    ...page,
    pages: [{ ...page.pages[0], contacts: [{ ...row, hidden: true }] }],
  });
  client.clear();
});

it("archives a contact detail's company summary with its company", async () => {
  const client = new QueryClient();
  const current = crmKeys.contact('contact-1').queryKey;
  const former = crmKeys.contact('contact-2').queryKey;
  const company = { id: 'company-1', name: 'Acme', hidden: false };
  client.setQueryData(current, {
    id: 'contact-1',
    companyId: 'company-1',
    hidden: false,
    company,
  });
  client.setQueryData(former, {
    id: 'contact-2',
    companyId: 'company-2',
    hidden: false,
    company: { ...company, id: 'company-2' },
  });
  await applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    hidden: true,
  });
  expect(client.getQueryData(current)).toEqual({
    id: 'contact-1',
    companyId: 'company-1',
    hidden: true,
    company: { ...company, hidden: true },
  });
  expect(client.getQueryData(former)).toMatchObject({
    hidden: false,
    company: { hidden: false },
  });
  client.clear();
});

it('restore refreshes copied deal values and the team pipeline catalog while leaving other records warm', async () => {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity } },
  });
  const properties = propertiesKeys.entity({
    entityType: 'COMPANY',
    entityId: 'company-1',
  }).queryKey;
  const pipelines = crmKeys.pipelines('team-1').queryKey;
  const unrelated = crmKeys.pipelines('team-2').queryKey;
  client.setQueryData(properties, ['legacy owner']);
  client.setQueryData(pipelines, []);
  client.setQueryData(unrelated, ['existing pipeline']);
  await applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    hidden: false,
    teamId: 'team-1',
  });
  expect(
    await client.fetchQuery({ queryKey: properties, queryFn: async () => [] })
  ).toEqual([]);
  expect(
    await client.fetchQuery({
      queryKey: pipelines,
      queryFn: async () => ['copied deal pipeline'],
    })
  ).toEqual(['copied deal pipeline']);
  expect(
    await client.fetchQuery({ queryKey: unrelated, queryFn: async () => [] })
  ).toEqual(['existing pipeline']);
  client.clear();
});

it('reports a failed active Properties read after the pipeline refresh settles', async () => {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const properties = propertiesKeys.entity({
    entityType: 'COMPANY',
    entityId: 'company-1',
  }).queryKey;
  const pipelines = crmKeys.pipelines('team-1').queryKey;
  client.setQueryData(properties, ['legacy owner']);
  client.setQueryData(pipelines, []);
  const failure = new Error('Properties unavailable');
  let release!: (value: string[]) => void;
  let started!: () => void;
  const pipelineStarted = new Promise<void>((resolve) => {
    started = resolve;
  });
  const propertyObserver = new QueryObserver(client, {
    queryKey: properties,
    staleTime: Infinity,
    queryFn: async () => {
      throw failure;
    },
  });
  const pipelineObserver = new QueryObserver(client, {
    queryKey: pipelines,
    staleTime: Infinity,
    queryFn: () =>
      new Promise<string[]>((resolve) => {
        release = resolve;
        started();
      }),
  });
  const stopProperties = propertyObserver.subscribe(() => {});
  const stopPipelines = pipelineObserver.subscribe(() => {});
  const updating = applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    teamId: 'team-1',
    hidden: false,
  });
  const reported = expect(updating).rejects.toMatchObject({
    errors: [failure],
  });
  await pipelineStarted;
  release(['copied deal pipeline']);
  await reported;
  expect(client.getQueryData(pipelines)).toEqual(['copied deal pipeline']);
  stopProperties();
  stopPipelines();
  client.clear();
});

it('archiving a company or contact invalidates pipeline rows and affected record previews without touching pipeline schemas or catalogs', async () => {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity } },
  });
  const pipelineRows = [
    'crm',
    'pipeline',
    'pipe-1',
    'database-editor',
    'table-1',
    'rows',
    { filter: null, sort: [{ column: 'col-1', direction: 'ascending' }] },
  ] as const;
  const pipelineSchema = [
    'crm',
    'pipeline',
    'pipe-1',
    'database-editor',
    'table-1',
    'schema',
  ] as const;
  const companyPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'company-1'
  ).queryKey;
  const cascadedContactPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'contact-1'
  ).queryKey;
  const otherPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'company-2'
  ).queryKey;
  const pipelineCatalog = crmKeys.pipelines('team-1').queryKey;

  client.setQueryData(crmKeys.company('company-1').queryKey, {
    id: 'company-1',
    name: 'Acme',
    hidden: false,
    emailSync: true,
    contacts: [{ id: 'contact-1', companyId: 'company-1', hidden: false }],
  });
  client.setQueryData(pipelineRows, { rows: [], version: 1 });
  client.setQueryData(pipelineSchema, { id: 'table-1' });
  client.setQueryData(companyPreview, { id: 'company-1', name: 'Acme' });
  client.setQueryData(cascadedContactPreview, { id: 'contact-1', name: 'Ada' });
  client.setQueryData(otherPreview, { id: 'company-2', name: 'Globex' });
  client.setQueryData(pipelineCatalog, ['pipe-1']);

  await applyVisibilityChange(client, {
    kind: 'company',
    id: 'company-1',
    hidden: true,
    teamId: 'team-1',
  });

  expect(client.getQueryState(pipelineRows)?.isInvalidated).toBe(true);
  expect(client.getQueryState(companyPreview)?.isInvalidated).toBe(true);
  expect(client.getQueryState(cascadedContactPreview)?.isInvalidated).toBe(
    true
  );
  expect(client.getQueryState(pipelineSchema)?.isInvalidated).toBe(false);
  expect(client.getQueryState(otherPreview)?.isInvalidated).toBe(false);
  expect(client.getQueryState(pipelineCatalog)?.isInvalidated).toBe(false);
  client.clear();
});
