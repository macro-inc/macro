import { Telemetry } from '@macro-inc/observability';
import { propertiesKeys } from '@queries/properties/keys';
import { registerActiveGraphqlSoupQuery } from '@queries/soup/graphql/active-queries';
import { storageServiceClient } from '@service-storage/client';
import { QueryClient, QueryObserver, useQuery } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createComputed, createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useSetCompanyHiddenMutation } from './companies';
import { crmKeys } from './keys';

const cache = vi.hoisted(() => ({
  commit: vi.fn(async () => {}),
  refreshCompanyDeals: vi.fn(async () => {}),
  isCurrent: () => true,
}));
vi.mock('@service-storage/crm-visibility', () => ({
  prepareCrmVisibilityWrite: () => cache,
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getCompany: vi.fn(), setCompanyHidden: vi.fn() },
}));
const company = {
  id: 'company-1',
  teamId: 'team-1',
  name: 'Example company',
  hidden: false,
  emailSync: true,
  domains: [],
  createdAt: '2026-10-15',
  updatedAt: '2026-10-15',
  contacts: [],
};
const person = {
  id: 'contact-2',
  companyId: company.id,
  name: 'Example person',
  email: 'person@example.com',
  hidden: false,
  createdAt: '2026-10-15',
  updatedAt: '2026-10-15',
  firstInteraction: '2026-10-15',
  lastInteraction: '2026-10-15',
};
let client: QueryClient;
const disposers: (() => void)[] = [];
beforeEach(() => {
  vi.clearAllMocks();
  client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  vi.mocked(storageServiceClient.setCompanyHidden).mockResolvedValue(
    ok(undefined)
  );
});
afterEach(() => {
  for (const dispose of disposers) dispose();
  disposers.length = 0;
  client.clear();
});
function mount() {
  return createRoot((disposeRoot) => {
    disposers.push(disposeRoot);
    return useSetCompanyHiddenMutation({
      client,
      storage: storageServiceClient,
    });
  });
}
it('sends the archive before the company read answers, so leaving the page cannot hold it back', async () => {
  let answer!: (
    value: Awaited<ReturnType<typeof storageServiceClient.getCompany>>
  ) => void;
  vi.mocked(storageServiceClient.getCompany).mockReturnValueOnce(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  const archiving = mount().mutateAsync({
    companyId: company.id,
    hidden: true,
  });
  await vi.waitFor(() =>
    expect(storageServiceClient.setCompanyHidden).toHaveBeenCalledOnce()
  );
  answer(ok({ ...company, contacts: [] }));
  await archiving;
  expect(cache.commit).toHaveBeenCalledExactlyOnceWith({
    companyId: company.id,
    contactIds: [],
    hidden: true,
  });
});
it('settles once the company shows the archive, while its people and lists still read again', async () => {
  client.setQueryData(crmKeys.company(company.id).queryKey, {
    ...company,
    contacts: [person],
  });
  let answer!: (
    value: Awaited<ReturnType<typeof storageServiceClient.getCompany>>
  ) => void;
  vi.mocked(storageServiceClient.getCompany).mockReturnValueOnce(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  let finishLists!: () => void;
  const lists = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        finishLists = resolve;
      })
  );
  const unregister = registerActiveGraphqlSoupQuery({
    isEnabled: () => true,
    input: () => ({
      initial: {
        filters: { crmContactFilter: { literal: { hidden: false } } },
      },
    }),
    refresh: lists,
  });
  try {
    const mutation = mount();
    const archiving = mutation.mutateAsync({
      companyId: company.id,
      hidden: true,
    });
    await vi.waitFor(() => expect(mutation.isSuccess).toBe(true));
    expect(cache.commit).toHaveBeenCalledExactlyOnceWith({
      companyId: company.id,
      contactIds: [],
      hidden: true,
    });
    expect(client.getQueryData(crmKeys.company(company.id).queryKey)).toEqual({
      ...company,
      contacts: [{ ...person, hidden: true }],
      hidden: true,
      emailSync: false,
    });
    expect(lists).not.toHaveBeenCalled();
    answer(ok({ ...company, contacts: [person] }));
    await vi.waitFor(() => expect(lists).toHaveBeenCalledOnce());
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: [person.id],
      hidden: true,
    });
    finishLists();
    await archiving;
  } finally {
    unregister();
  }
});
it('shows the archived company to its readers before the change settles', async () => {
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(ok(company));
  client.setQueryData(crmKeys.company(company.id).queryKey, company);
  const order: string[] = [];
  createRoot((dispose) => {
    disposers.push(dispose);
    const query = useQuery(
      () => ({
        queryKey: crmKeys.company(company.id).queryKey,
        queryFn: async () => company,
        staleTime: Infinity,
      }),
      () => client
    );
    createComputed(() => {
      if (query.data?.hidden) order.push('archived');
    });
  });
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  order.push('settled');
  expect(order).toEqual(['archived', 'settled']);
});
it("leaves a company's people to a newer restore when the archive's company read answers late", async () => {
  let answerRetry!: (
    value: Awaited<ReturnType<typeof storageServiceClient.getCompany>>
  ) => void;
  let answerRestore!: (
    value: Awaited<ReturnType<typeof storageServiceClient.getCompany>>
  ) => void;
  vi.mocked(storageServiceClient.getCompany)
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'Offline' }]))
    .mockReturnValueOnce(
      new Promise((resolve) => {
        answerRetry = resolve;
      })
    )
    .mockReturnValueOnce(
      new Promise((resolve) => {
        answerRestore = resolve;
      })
    );
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  await vi.waitFor(() => expect(answerRetry).toBeTypeOf('function'));
  await mount().mutateAsync({ companyId: company.id, hidden: false });
  answerRetry(ok({ ...company, contacts: [person] }));
  answerRestore(ok({ ...company, contacts: [person] }));
  await vi.waitFor(() =>
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: [person.id],
      hidden: false,
    })
  );
  expect(cache.commit.mock.calls).toEqual([
    [{ companyId: company.id, contactIds: [], hidden: true }],
    [{ companyId: company.id, contactIds: [], hidden: false }],
    [{ contactIds: [person.id], hidden: false }],
  ]);
});
it('reads the company once more when the read beside the archive fails', async () => {
  vi.mocked(storageServiceClient.getCompany)
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'Offline' }]))
    .mockResolvedValueOnce(ok({ ...company, contacts: [person] }));
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  await vi.waitFor(() =>
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: [person.id],
      hidden: true,
    })
  );
});
it('still shows a confirmed archive with the cached people when the company cannot be read', async () => {
  const cached = { ...company, contacts: [person] };
  client.setQueryData(crmKeys.company(company.id).queryKey, cached);
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(
    err([{ code: 'NETWORK_ERROR', message: 'Offline' }])
  );
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  await vi.waitFor(() =>
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: [person.id],
      hidden: true,
    })
  );
  expect(storageServiceClient.getCompany).toHaveBeenCalledTimes(2);
  expect(client.getQueryData(crmKeys.company(company.id).queryKey)).toEqual({
    ...cached,
    contacts: [{ ...person, hidden: true }],
    hidden: true,
    emailSync: false,
  });
});
it('includes contacts absent from the cached company when applying a confirmed cascade', async () => {
  client.setQueryData(crmKeys.company(company.id).queryKey, company);
  const contact = {
    id: 'contact-1',
    companyId: company.id,
    name: 'Example person',
    email: 'person@example.com',
    hidden: false,
    createdAt: '2026-10-15',
    updatedAt: '2026-10-15',
    firstInteraction: '2026-10-15',
    lastInteraction: '2026-10-15',
  };
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(
    ok({ ...company, contacts: [contact] })
  );
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  await vi.waitFor(() =>
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: [contact.id],
      hidden: true,
    })
  );
});

it('re-reads cache-maintained company lists on restore, People lists both ways, and restores every contact, as the server does', async () => {
  const maintained = vi.fn(async () => {});
  const people = vi.fn(async () => {});
  const unregisterCompanies = registerActiveGraphqlSoupQuery({
    isEnabled: () => true,
    cacheMaintained: () => true,
    input: () => ({ initial: {} }),
    refresh: maintained,
  });
  const unregisterPeople = registerActiveGraphqlSoupQuery({
    isEnabled: () => true,
    cacheMaintained: () => true,
    input: () => ({
      initial: {
        filters: {
          crmCompanyFilter: {
            literal: { id: '00000000-0000-0000-0000-000000000000' },
          },
          crmContactFilter: { literal: { hidden: false } },
        },
      },
    }),
    refresh: people,
  });
  const unregister = () => {
    unregisterCompanies();
    unregisterPeople();
  };
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(
    ok({
      ...company,
      contacts: [
        {
          id: 'contact-1',
          companyId: company.id,
          name: 'Example person',
          email: 'person@example.com',
          hidden: true,
          createdAt: '2026-10-15',
          updatedAt: '2026-10-15',
          firstInteraction: '2026-10-15',
          lastInteraction: '2026-10-15',
        },
      ],
    })
  );
  try {
    await mount().mutateAsync({ companyId: company.id, hidden: true });
    // A hidden contact's email may pass to a contact of another company.
    await vi.waitFor(() => expect(people).toHaveBeenCalledTimes(1));
    expect(maintained).not.toHaveBeenCalled();
    await mount().mutateAsync({ companyId: company.id, hidden: false });
    expect(cache.commit).toHaveBeenCalledWith({
      companyId: company.id,
      contactIds: [],
      hidden: false,
    });
    await vi.waitFor(() => expect(people).toHaveBeenCalledTimes(2));
    expect(cache.commit).toHaveBeenLastCalledWith({
      contactIds: ['contact-1'],
      hidden: false,
    });
    expect(maintained).toHaveBeenCalledTimes(1);
  } finally {
    unregister();
  }
});

it('reports a failed restored Properties read and still refreshes deals after the people commit', async () => {
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(
    ok({ ...company, contacts: [person] })
  );
  const properties = propertiesKeys.entity({
    entityType: 'COMPANY',
    entityId: company.id,
  }).queryKey;
  client.setQueryData(properties, ['legacy owner']);
  let failed!: () => void;
  const propertyFailed = new Promise<void>((resolve) => {
    failed = resolve;
  });
  const observer = new QueryObserver(client, {
    queryKey: properties,
    staleTime: Infinity,
    queryFn: async () => {
      failed();
      throw new Error('Properties unavailable');
    },
  });
  const unsubscribe = observer.subscribe(() => {});
  let release!: () => void;
  let committed = false;
  cache.commit
    .mockImplementationOnce(async () => {})
    .mockImplementationOnce(async () => {
      await new Promise<void>((resolve) => {
        release = resolve;
      });
      committed = true;
    });
  let committedWhenRefreshed = false;
  cache.refreshCompanyDeals.mockImplementationOnce(async () => {
    committedWhenRefreshed = committed;
  });
  const reported = vi.spyOn(Telemetry, 'error').mockImplementation(() => {});
  await expect(
    mount().mutateAsync({ companyId: company.id, hidden: false })
  ).resolves.toBeUndefined();
  await propertyFailed;
  await vi.waitFor(() => expect(release).toBeTypeOf('function'));
  release();
  await vi.waitFor(() =>
    expect(cache.refreshCompanyDeals).toHaveBeenCalledOnce()
  );
  expect(committedWhenRefreshed).toBe(true);
  await vi.waitFor(() =>
    expect(reported).toHaveBeenCalledWith(
      expect.objectContaining({
        errors: expect.arrayContaining([
          expect.objectContaining({
            errors: [
              expect.objectContaining({ message: 'Properties unavailable' }),
            ],
          }),
        ]),
      })
    )
  );
  expect(storageServiceClient.setCompanyHidden).toHaveBeenCalledOnce();
  reported.mockRestore();
  unsubscribe();
});

it('re-reads the Team tab an archive or restore fills, and only that one', async () => {
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(ok(company));
  const row = {
    id: 'contact-1',
    companyId: company.id,
    name: 'Example person',
    email: 'person@example.com',
    hidden: false,
    createdAt: '2026-10-15',
    updatedAt: '2026-10-15',
    firstInteraction: '2026-10-15',
    lastInteraction: '2026-10-15',
  };
  const tab = (archived: boolean) => {
    const queryKey = [
      ...crmKeys.companyContacts(company.id).queryKey,
      archived,
      '',
    ];
    const data = {
      pages: [
        {
          contacts: [{ ...row, hidden: archived }],
          nextCursor: null,
          search: '',
        },
      ],
      pageParams: [null],
    };
    client.setQueryData(queryKey, data);
    const read = vi.fn(async () => data);
    const unsubscribe = new QueryObserver(client, {
      queryKey,
      staleTime: Infinity,
      queryFn: read,
    }).subscribe(() => {});
    return { read, unsubscribe };
  };
  const visible = tab(false);
  const archived = tab(true);

  await mount().mutateAsync({ companyId: company.id, hidden: true });
  await vi.waitFor(() => expect(archived.read).toHaveBeenCalledOnce());
  expect(visible.read).not.toHaveBeenCalled();

  await mount().mutateAsync({ companyId: company.id, hidden: false });
  await vi.waitFor(() => expect(visible.read).toHaveBeenCalledOnce());
  expect(archived.read).toHaveBeenCalledOnce();
  visible.unsubscribe();
  archived.unsubscribe();
});
