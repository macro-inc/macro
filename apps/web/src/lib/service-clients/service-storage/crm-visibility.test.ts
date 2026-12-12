import { externalWriteVersion } from '@graphql-cache/exchange/external-writes';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { buildGraphqlEntitySoupInput } from '@queries/soup/graphql/entity-input';
import {
  cacheExchange,
  createClient,
  type Exchange,
  getOperationName,
  type OperationResult,
} from '@urql/core';
import { beforeEach, expect, it, vi } from 'vitest';
import { filter, fromPromise, map, mergeMap, pipe } from 'wonka';
import { prepareCrmVisibilityWrite } from './crm-visibility';
import {
  CrmRecordPipelineEntriesDocument,
  EntityPropertiesDocument,
} from './graphql/generated/graphql';

const mocks = vi.hoisted(() => ({
  client: {},
  host: {
    writeQuery: vi.fn(),
    deleteRecords: vi.fn(),
    sync: { fence: vi.fn() } as { fence: ReturnType<typeof vi.fn> } | undefined,
  },
  error: vi.fn(),
}));
vi.mock('./graphql-soup', () => ({
  getGraphqlSoupClient: () => mocks.client,
  getGraphqlSoupCacheHost: () => mocks.host,
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error: mocks.error },
}));
beforeEach(() => {
  mocks.client = {};
  mocks.host = {
    writeQuery: vi.fn(async () => undefined),
    deleteRecords: vi.fn(async () => undefined),
    sync: { fence: vi.fn(async () => undefined) },
  };
  mocks.error.mockClear();
});

it('writes confirmed company and contact flags with the generated normalized subscription document', async () => {
  const generation = cacheSessionGeneration.capture();
  const writer = prepareCrmVisibilityWrite();
  const host = mocks.host as unknown as CacheHost;
  const before = externalWriteVersion(host);
  await writer.commit({
    companyId: 'company-1',
    contactIds: ['contact-1', 'contact-2'],
    hidden: true,
  });
  expect(externalWriteVersion(host)).toBeGreaterThan(before);
  expect(mocks.host.writeQuery).toHaveBeenCalledWith(
    expect.objectContaining({
      generation,
      operationName: 'CrmVisibilityCacheWrite',
      query: expect.stringContaining('... on GraphqlSoupCrmContact'),
      data: {
        soupUpdates: [
          {
            __typename: 'SoupUpdated',
            item: {
              __typename: 'GraphqlSoupCrmContact',
              id: 'contact-1',
              hidden: true,
            },
          },
          {
            __typename: 'SoupUpdated',
            item: {
              __typename: 'GraphqlSoupCrmContact',
              id: 'contact-2',
              hidden: true,
            },
          },
          {
            __typename: 'SoupUpdated',
            item: {
              __typename: 'GraphqlSoupCrmCompany',
              id: 'company-1',
              hidden: true,
            },
          },
        ],
      },
    })
  );
  await writer.commit({ contactIds: ['contact-1'], hidden: false });
  expect(mocks.host.writeQuery.mock.calls[1][0].data.soupUpdates).toEqual([
    {
      __typename: 'SoupUpdated',
      item: {
        __typename: 'GraphqlSoupCrmContact',
        id: 'contact-1',
        hidden: false,
      },
    },
  ]);
});

it('fences the confirmed records from a sync run in progress', async () => {
  await prepareCrmVisibilityWrite().commit({
    companyId: 'company-1',
    contactIds: ['contact-1'],
    hidden: false,
  });
  expect(mocks.host.sync?.fence).toHaveBeenCalledWith([
    'GraphqlSoupCrmContact:contact-1',
    'GraphqlSoupCrmCompany:company-1',
  ]);
  mocks.host.sync = undefined;
  await prepareCrmVisibilityWrite().commit({
    contactIds: ['contact-1'],
    hidden: true,
  });
  expect(mocks.host.writeQuery).toHaveBeenCalledTimes(2);
});

it('does not write a previous session response into the next session', async () => {
  const writer = prepareCrmVisibilityWrite();
  mocks.client = {};
  expect(writer.isCurrent()).toBe(false);
  await writer.commit({ contactIds: ['contact-1'], hidden: true });
  expect(mocks.host.writeQuery).not.toHaveBeenCalled();
});

it('removes only affected stale records if a confirmed cache write fails, without rejecting the saved action', async () => {
  mocks.host.writeQuery.mockRejectedValueOnce(new Error('worker unavailable'));
  await expect(
    prepareCrmVisibilityWrite().commit({
      companyId: 'company-1',
      contactIds: ['contact-1'],
      hidden: true,
    })
  ).resolves.toBeUndefined();
  expect(mocks.host.deleteRecords).toHaveBeenCalledWith(
    ['GraphqlSoupCrmContact:contact-1', 'GraphqlSoupCrmCompany:company-1'],
    cacheSessionGeneration.capture()
  );
  expect(mocks.error).toHaveBeenCalledOnce();
});

it.each([100, 200])(
  'refreshes only the restored record with %i other cached companies and no mounted Soup list',
  async (otherCompanies) => {
    let copied = false;
    const reads: string[] = [];
    const network: Exchange = () => (operations) =>
      pipe(
        operations,
        filter((operation) => operation.kind === 'query'),
        map((operation) => {
          const name = getOperationName(operation.query)!;
          reads.push(name);
          const company = {
            __typename: 'GraphqlSoupCrmCompany',
            id:
              operation.variables!.input.entityId ??
              operation.variables!.input.initial.filters.crmCompanyFilter
                .literal.id,
            properties: copied ? [] : [{ id: 'legacy-owner' }],
            pipelineEntries: copied ? [{ id: 'copied-deal' }] : [],
          };
          return {
            operation,
            stale: false,
            hasNext: false,
            data: {
              user: {
                id: 'viewer',
                soupEntity: company,
                soup: { items: [company] },
              },
            },
          };
        })
      );
    const client = createClient({
      url: 'https://example.invalid/graphql',
      exchanges: [cacheExchange, network],
    });
    mocks.client = client;
    const propertyVariables = {
      input: { entityType: 'CRM_COMPANY' as const, entityId: 'company-1' },
    };
    const entryVariables = {
      input: buildGraphqlEntitySoupInput('COMPANY', 'company-1')!,
    };
    for (let index = 0; index < otherCompanies; index++) {
      await client
        .query(EntityPropertiesDocument, {
          input: { entityType: 'CRM_COMPANY', entityId: `other-${index}` },
        })
        .toPromise();
    }
    reads.length = 0;
    const before = await client
      .query(EntityPropertiesDocument, propertyVariables)
      .toPromise();
    expect(before.data?.user.soupEntity?.properties).toHaveLength(1);
    await client
      .query(CrmRecordPipelineEntriesDocument, entryVariables)
      .toPromise();
    const writer = prepareCrmVisibilityWrite();
    copied = true;
    await writer.refreshCompanyDeals('company-1');
    const properties = await client
      .query(EntityPropertiesDocument, propertyVariables, {
        requestPolicy: 'cache-first',
      })
      .toPromise();
    const entries = await client
      .query(CrmRecordPipelineEntriesDocument, entryVariables, {
        requestPolicy: 'cache-first',
      })
      .toPromise();
    expect(properties.data?.user.soupEntity?.properties).toEqual([]);
    expect(entries.data?.user.soup.items[0]).toMatchObject({
      pipelineEntries: [{ id: 'copied-deal' }],
    });
    expect(reads).toEqual([
      'EntityProperties',
      'CrmRecordPipelineEntries',
      'EntityProperties',
      'CrmRecordPipelineEntries',
      'EntityProperties',
      'CrmRecordPipelineEntries',
    ]);
    mocks.client = {};
    await writer.refreshCompanyDeals('company-1');
    expect(reads).toHaveLength(6);
  }
);

it.each([false, true])(
  'drains pre-restore requests before refreshing, and guards a session switch (%s)',
  async (switchSession) => {
    const finishOld: (() => void)[] = [];
    let started!: () => void;
    const bothStarted = new Promise<void>((resolve) => {
      started = resolve;
    });
    let requests = 0;
    const observed: number[] = [];
    const network: Exchange = () => (operations) =>
      pipe(
        operations,
        filter((operation) => operation.kind === 'query'),
        mergeMap((operation) => {
          requests++;
          const old = requests <= 2;
          return fromPromise(
            new Promise<OperationResult>((resolve) => {
              const answer = () =>
                resolve({
                  operation,
                  stale: false,
                  hasNext: false,
                  data: {
                    user: {
                      id: 'viewer',
                      soupEntity: {
                        __typename: 'GraphqlSoupCrmCompany',
                        id: 'company-1',
                        properties: old ? [{ id: 'legacy-owner' }] : [],
                      },
                      soup: {
                        items: [
                          {
                            __typename: 'GraphqlSoupCrmCompany',
                            id: 'company-1',
                            pipelineEntries: old ? [] : [{ id: 'copied-deal' }],
                          },
                        ],
                      },
                    },
                  },
                });
              if (old) {
                finishOld.push(answer);
                if (finishOld.length === 2) started();
              } else answer();
            })
          );
        })
      );
    const client = createClient({
      url: 'https://example.invalid/graphql',
      exchanges: [cacheExchange, network],
    });
    mocks.client = client;
    const variables = {
      input: { entityType: 'CRM_COMPANY' as const, entityId: 'company-1' },
    };
    const subscription = client
      .query(EntityPropertiesDocument, variables)
      .subscribe((result) => {
        if (result.data)
          observed.push(result.data.user.soupEntity?.properties.length ?? 0);
      });
    const oldEntries = client
      .query(CrmRecordPipelineEntriesDocument, {
        input: buildGraphqlEntitySoupInput('COMPANY', 'company-1')!,
      })
      .toPromise();
    await bothStarted;
    const writer = prepareCrmVisibilityWrite();
    const refresh = writer.refreshCompanyDeals('company-1');
    if (switchSession) mocks.client = {};
    for (const finish of finishOld) finish();
    await refresh;
    await oldEntries;
    expect(requests).toBe(switchSession ? 2 : 4);
    expect(observed.at(-1)).toBe(switchSession ? 1 : 0);
    subscription.unsubscribe();
  }
);
