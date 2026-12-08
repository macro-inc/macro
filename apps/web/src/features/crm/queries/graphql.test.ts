import type { CacheHost, SearchDocumentWire } from '@graphql-cache/index';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import type { GraphqlCrmCompanyQuickAccessFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { responseToEntity } from './company-entity';
import { materializeCachedGraphqlCrmCompanies as materializePage } from './graphql';

const access = vi.hoisted(() => ({ allowed: true }));
const hydration = { run: vi.fn() };
async function materializeCachedGraphqlCrmCompanies(
  cache: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[],
  signal?: AbortSignal
) {
  const page = await materializePage(
    cache,
    documents,
    { hydrateCompanies: hydration.run },
    signal
  );
  return page.complete ? await page.complete : page.items;
}
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => access.allowed,
}));
beforeEach(() => {
  access.allowed = true;
  hydration.run.mockReset().mockResolvedValue({ nextCursor: null });
});

const company: GraphqlCrmCompanyQuickAccessFieldsFragment = {
  __typename: 'GraphqlSoupCrmCompany',
  name: 'Acme',
  iconUrl: 'https://static.example/file/logo-1',
  customLogoFileId: 'logo-1',
  teamId: 'team-1',
  hidden: false,
  domains: ['acme.example'],
  createdAt: '2025-01-01T00:00:00.000Z',
  updatedAt: '2025-01-02T00:00:00.000Z',
  viewedAt: null,
};
function hit(recordKey: string): SearchDocumentWire {
  return {
    profile: 'quick-access-v1',
    recordKey,
    bucket: 'crm_company',
    searchText: 'acme',
    timestampMs: 1,
    sourceHash: 'hash',
  };
}
function host(record: GraphqlCrmCompanyQuickAccessFieldsFragment = company) {
  return {
    readRecordsByKeys: vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockImplementation(async ({ keys }) => ({
        revision: INITIAL_CACHE_REVISION,
        records: keys.includes('GraphqlSoupCrmCompany:company-1')
          ? [{ recordKey: 'GraphqlSoupCrmCompany:company-1', record }]
          : [],
      })),
  };
}

describe('cached CRM company mentions', () => {
  it('materializes only company hits with their display and mention identity', async () => {
    const cache = host();
    const result = await materializeCachedGraphqlCrmCompanies(cache, [
      hit('GraphqlSoupCrmCompany:company-1'),
      hit('GraphqlSoupDocument:document-1'),
    ]);
    expect(cache.readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({
        fragmentName: 'GraphqlCrmCompanyQuickAccessFields',
        keys: ['GraphqlSoupCrmCompany:company-1'],
      })
    );
    expect(result).toEqual([
      {
        type: 'crm_company',
        id: 'company-1',
        teamId: 'team-1',
        ownerId: 'team-1',
        name: 'Acme',
        iconUrl: 'https://static.example/file/logo-1',
        customLogoFileId: 'logo-1',
        hidden: false,
        createdAt: company.createdAt,
        updatedAt: company.updatedAt,
        viewedAt: null,
        domains: [
          {
            id: 'company-1:acme.example',
            companyId: 'company-1',
            domain: 'acme.example',
            createdAt: company.createdAt,
          },
        ],
      },
    ]);
  });

  it.each([
    { domains: ['acme.example'], expected: 'acme.example' },
    { domains: [], expected: 'Unknown Company' },
  ])(
    'falls back to $expected when the company has no name',
    async ({ domains, expected }) => {
      const result = await materializeCachedGraphqlCrmCompanies(
        host({ ...company, name: null, domains }),
        [hit('GraphqlSoupCrmCompany:company-1')]
      );
      expect(result[0].name).toBe(expected);
    }
  );

  it('skips hidden companies and cache hits whose records are unavailable', async () => {
    const cache = host({ ...company, hidden: true });
    expect(
      await materializeCachedGraphqlCrmCompanies(cache, [
        hit('GraphqlSoupCrmCompany:company-1'),
        hit('GraphqlSoupCrmCompany:incomplete'),
      ])
    ).toEqual([]);
  });

  it('does not read records for other entity types', async () => {
    const cache = host();
    expect(
      await materializeCachedGraphqlCrmCompanies(cache, [
        hit('GraphqlSoupDocument:document-1'),
      ])
    ).toEqual([]);
    expect(cache.readRecordsByKeys).not.toHaveBeenCalled();
  });
});

it('does not resolve cached CRM mentions after permission loss', async () => {
  const cache = host();
  access.allowed = false;
  expect(
    await materializeCachedGraphqlCrmCompanies(cache, [
      hit('GraphqlSoupCrmCompany:company-1'),
    ])
  ).toEqual([]);
  expect(cache.readRecordsByKeys).not.toHaveBeenCalled();
  access.allowed = true;
  let resolve!: (
    value: Awaited<ReturnType<CacheHost['readRecordsByKeys']>>
  ) => void;
  cache.readRecordsByKeys.mockImplementationOnce(
    () =>
      new Promise((done) => {
        resolve = done;
      }) as ReturnType<CacheHost['readRecordsByKeys']>
  );
  const pending = materializeCachedGraphqlCrmCompanies(cache, [
    hit('GraphqlSoupCrmCompany:company-1'),
  ]);
  access.allowed = false;
  resolve({
    revision: INITIAL_CACHE_REVISION,
    records: [
      { recordKey: 'GraphqlSoupCrmCompany:company-1', record: company },
    ],
  });
  expect(await pending).toEqual([]);
});

it.each([1000, 2000])(
  'hydrates only the 50 displayed company hits among %i cached records',
  async (count) => {
    const records = new Map(
      Array.from({ length: count }, (_, index) => [
        `GraphqlSoupCrmCompany:company-${index}`,
        { ...company, name: `Company ${index}` },
      ])
    );
    const requests: string[][] = [];
    const cache: Pick<CacheHost, 'readRecordsByKeys'> = {
      readRecordsByKeys: async ({ keys }) => {
        requests.push(keys);
        return {
          revision: INITIAL_CACHE_REVISION,
          records: keys.flatMap((recordKey) => {
            const record = records.get(recordKey);
            return record ? [{ recordKey, record }] : [];
          }),
        };
      },
    };
    const hits = Array.from({ length: 50 }, (_, index) =>
      hit(`GraphqlSoupCrmCompany:company-${index}`)
    );
    const first = await materializeCachedGraphqlCrmCompanies(cache, hits);
    expect(first).toHaveLength(50);
    expect(first.every((record) => record.customLogoFileId === 'logo-1')).toBe(
      true
    );
    expect(first.every((record) => record.iconUrl === company.iconUrl)).toBe(
      true
    );
    expect(requests.map((keys) => keys.length)).toEqual([50]);
    records.set('GraphqlSoupCrmCompany:company-0', {
      ...company,
      name: 'Company 0',
      iconUrl: null,
      customLogoFileId: null,
    });
    const updated = await materializeCachedGraphqlCrmCompanies(cache, hits);
    expect(updated[0].iconUrl).toBeNull();
    expect(updated[0].customLogoFileId).toBeNull();
    expect(requests.map((keys) => keys.length)).toEqual([50, 50]);
  }
);

it('refreshes pre-upgrade company hits without scanning other companies', async () => {
  const records = new Map<string, GraphqlCrmCompanyQuickAccessFieldsFragment>();
  const requested: string[][] = [];
  const cache: Pick<CacheHost, 'readRecordsByKeys'> = {
    readRecordsByKeys: async ({ keys }) => {
      requested.push(keys);
      return {
        revision: INITIAL_CACHE_REVISION,
        records: keys.flatMap((recordKey) => {
          const record = records.get(recordKey);
          return record ? [{ recordKey, record }] : [];
        }),
      };
    },
  };
  // Missing iconUrl makes the old record incomplete for the new selection.
  hydration.run.mockImplementation(async (ids: readonly string[]) => {
    expect(ids).toEqual(['company-1']);
    records.set('GraphqlSoupCrmCompany:company-1', company);
    return { nextCursor: null };
  });
  const hits = [hit('GraphqlSoupCrmCompany:company-1')];
  expect(await materializeCachedGraphqlCrmCompanies(cache, hits)).toMatchObject(
    [{ id: 'company-1', iconUrl: company.iconUrl }]
  );
  expect(await materializeCachedGraphqlCrmCompanies(cache, hits)).toHaveLength(
    1
  );
  expect(hydration.run).toHaveBeenCalledTimes(1);
  expect(requested).toEqual(Array(4).fill(['GraphqlSoupCrmCompany:company-1']));
});

it('keeps complete hits when an incomplete record cannot be refreshed', async () => {
  hydration.run.mockRejectedValue(new Error('offline'));
  expect(
    await materializeCachedGraphqlCrmCompanies(host(), [
      hit('GraphqlSoupCrmCompany:company-1'),
      hit('GraphqlSoupCrmCompany:incomplete'),
    ])
  ).toMatchObject([{ id: 'company-1', iconUrl: company.iconUrl }]);
});

it('discards logo projections if access is lost while hydrating an old cache', async () => {
  const cache = host();
  cache.readRecordsByKeys.mockResolvedValueOnce({
    revision: INITIAL_CACHE_REVISION,
    records: [],
  });
  hydration.run.mockImplementation(async () => {
    access.allowed = false;
    return { nextCursor: null };
  });
  expect(
    await materializeCachedGraphqlCrmCompanies(cache, [
      hit('GraphqlSoupCrmCompany:company-1'),
    ])
  ).toEqual([]);
  expect(cache.readRecordsByKeys).toHaveBeenCalledTimes(2);
});

it('does not fetch or return a cancelled search', async () => {
  const controller = new AbortController();
  controller.abort();
  expect(
    await materializeCachedGraphqlCrmCompanies(
      host(),
      [hit('GraphqlSoupCrmCompany:company-1')],
      controller.signal
    )
  ).toEqual([]);
  expect(hydration.run).not.toHaveBeenCalled();
});

it.each([51, 500])(
  'refreshes all %i incomplete hits in bounded batches, skipping complete hits',
  async (count) => {
    const returned = new Map<
      string,
      GraphqlCrmCompanyQuickAccessFieldsFragment
    >([['GraphqlSoupCrmCompany:complete', company]]);
    const batches: string[][] = [];
    const cache: Pick<CacheHost, 'readRecordsByKeys'> = {
      readRecordsByKeys: async ({ keys }) => ({
        revision: INITIAL_CACHE_REVISION,
        records: keys.flatMap((recordKey) => {
          const record = returned.get(recordKey);
          return record ? [{ recordKey, record }] : [];
        }),
      }),
    };
    hydration.run.mockImplementation(async (batch: string[]) => {
      batches.push(batch);
      for (const id of batch)
        returned.set(`GraphqlSoupCrmCompany:${id}`, company);
      return { nextCursor: null };
    });
    const missing = Array.from(
      { length: count },
      (_, index) => `company-${index}`
    );
    const result = await materializeCachedGraphqlCrmCompanies(cache, [
      hit('GraphqlSoupCrmCompany:complete'),
      ...missing.map((id) => hit(`GraphqlSoupCrmCompany:${id}`)),
    ]);
    expect(result).toHaveLength(count + 1);
    expect(batches.length).toBe(Math.ceil(count / 50));
    expect(batches.every((batch) => batch.length <= 50)).toBe(true);
    expect(batches.flat().sort()).toEqual(missing.sort());
  }
);

it('publishes complete cached rows while company hydration remains pending', async () => {
  let release!: () => void;
  hydration.run.mockImplementation(
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      })
  );
  const cache = host();
  const page = await materializePage(
    cache,
    [
      hit('GraphqlSoupCrmCompany:company-1'),
      hit('GraphqlSoupCrmCompany:old-company'),
    ],
    { hydrateCompanies: hydration.run }
  );
  expect(page.items).toMatchObject([
    { id: 'company-1', iconUrl: company.iconUrl },
  ]);
  expect(page.pendingIds).toEqual(['old-company']);
  expect(page.complete).toBeDefined();
  cache.readRecordsByKeys.mockResolvedValue({
    revision: INITIAL_CACHE_REVISION,
    records: [
      { recordKey: 'GraphqlSoupCrmCompany:company-1', record: company },
      {
        recordKey: 'GraphqlSoupCrmCompany:old-company',
        record: { ...company, iconUrl: null },
      },
    ],
  });
  release();
  expect(await page.complete).toMatchObject([
    { id: 'company-1' },
    { id: 'old-company', iconUrl: null },
  ]);
});

it('preserves cached rows when the deferred cache reread fails', async () => {
  const cache = host();
  // The first read succeeds; only the refresh read sees the disconnected host.
  cache.readRecordsByKeys
    .mockReset()
    .mockResolvedValueOnce({
      revision: INITIAL_CACHE_REVISION,
      records: [
        { recordKey: 'GraphqlSoupCrmCompany:company-1', record: company },
      ],
    })
    .mockRejectedValue(new Error('disconnected'));
  const page = await materializePage(
    cache,
    [
      hit('GraphqlSoupCrmCompany:company-1'),
      hit('GraphqlSoupCrmCompany:old-company'),
    ],
    { hydrateCompanies: hydration.run }
  );
  expect(page.items).toHaveLength(1);
  expect(await page.complete).toEqual(page.items);
});

it('preserves the effective logo when company details are projected for the header', () => {
  const record = responseToEntity({
    id: 'company-1',
    teamId: 'team-1',
    name: 'Acme',
    createdAt: company.createdAt,
    updatedAt: company.updatedAt,
    domains: [],
    contacts: [],
    hidden: false,
    emailSync: false,
    emailBlocked: false,
    iconUrl: company.iconUrl,
    customLogoFileId: company.customLogoFileId,
  });
  expect({
    iconUrl: record.iconUrl,
    customLogoFileId: record.customLogoFileId,
  }).toEqual({
    iconUrl: company.iconUrl,
    customLogoFileId: company.customLogoFileId,
  });
});

it.each([1000, 2000])(
  'keeps 50 pre-logo identities available offline among %i cached records',
  async (population) => {
    const { iconUrl: _icon, customLogoFileId: _custom, ...identity } = company;
    const stored = new Map(
      Array.from({ length: population }, (_, index) => [
        `GraphqlSoupCrmCompany:company-${index}`,
        { ...identity, name: `Company ${index}` },
      ])
    );
    const reads: number[] = [];
    const cache: Pick<CacheHost, 'readRecordsByKeys'> = {
      readRecordsByKeys: async ({ fragmentName, keys }) => {
        reads.push(keys.length);
        return {
          revision: INITIAL_CACHE_REVISION,
          records:
            fragmentName === 'GraphqlCrmCompanyCachedIdentity'
              ? keys.flatMap((recordKey) => {
                  const record = stored.get(recordKey);
                  return record ? [{ recordKey, record }] : [];
                })
              : [],
        };
      },
    };
    const hits = Array.from({ length: 50 }, (_, index) =>
      hit(`GraphqlSoupCrmCompany:company-${index}`)
    );
    let release!: () => void;
    const page = await materializePage(cache, hits, {
      hydrateCompanies: () =>
        new Promise<void>((_resolve, reject) => {
          release = () => reject(new Error('offline'));
        }),
    });
    expect(page.items).toHaveLength(50);
    expect(page.items[0]).toMatchObject({
      id: 'company-0',
      name: 'Company 0',
      iconUrl: undefined,
    });
    expect(reads).toEqual([50, 50]);
    stored.set('GraphqlSoupCrmCompany:company-999', {
      ...identity,
      name: 'Unrelated change',
    });
    release();
    expect(await page.complete).toEqual(page.items);
    expect(reads).toEqual([50, 50, 50, 50]);
  }
);
