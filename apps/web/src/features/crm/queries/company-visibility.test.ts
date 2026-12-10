import { propertiesKeys } from '@queries/properties/keys';
import { registerActiveGraphqlSoupQuery } from '@queries/soup/graphql/active-queries';
import { storageServiceClient } from '@service-storage/client';
import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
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
  expect(cache.commit).not.toHaveBeenCalled();
  answer(ok({ ...company, contacts: [] }));
  await archiving;
  expect(cache.commit).toHaveBeenCalledWith({
    companyId: company.id,
    contactIds: [],
    hidden: true,
  });
});
it('reads the company once more when the read beside the archive fails', async () => {
  vi.mocked(storageServiceClient.getCompany)
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'Offline' }]))
    .mockResolvedValueOnce(ok({ ...company, contacts: [person] }));
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  expect(cache.commit).toHaveBeenCalledWith({
    companyId: company.id,
    contactIds: [person.id],
    hidden: true,
  });
});
it('still shows a confirmed archive with the cached people when the company cannot be read', async () => {
  const cached = { ...company, contacts: [person] };
  client.setQueryData(crmKeys.company(company.id).queryKey, cached);
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(
    err([{ code: 'NETWORK_ERROR', message: 'Offline' }])
  );
  await mount().mutateAsync({ companyId: company.id, hidden: true });
  expect(storageServiceClient.getCompany).toHaveBeenCalledTimes(2);
  expect(cache.commit).toHaveBeenCalledWith({
    companyId: company.id,
    contactIds: [person.id],
    hidden: true,
  });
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
  expect(cache.commit).toHaveBeenCalledWith({
    companyId: company.id,
    contactIds: [contact.id],
    hidden: true,
  });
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
    expect(maintained).not.toHaveBeenCalled();
    // A hidden contact's email may pass to a contact of another company.
    expect(people).toHaveBeenCalledTimes(1);
    await mount().mutateAsync({ companyId: company.id, hidden: false });
    expect(cache.commit).toHaveBeenLastCalledWith({
      companyId: company.id,
      contactIds: ['contact-1'],
      hidden: false,
    });
    expect(maintained).toHaveBeenCalledTimes(1);
    expect(people).toHaveBeenCalledTimes(2);
  } finally {
    unregister();
  }
});

it('settles the committed write and remaining refreshes when restored Properties fail', async () => {
  vi.mocked(storageServiceClient.getCompany).mockResolvedValue(ok(company));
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
  cache.commit.mockImplementationOnce(async () => {
    await new Promise<void>((resolve) => {
      release = resolve;
    });
    committed = true;
  });
  let committedWhenRefreshed = false;
  cache.refreshCompanyDeals.mockImplementationOnce(async () => {
    committedWhenRefreshed = committed;
  });
  const restoring = mount().mutateAsync({
    companyId: company.id,
    hidden: false,
  });
  await propertyFailed;
  release();
  await expect(restoring).resolves.toBeUndefined();
  expect(cache.refreshCompanyDeals).toHaveBeenCalledOnce();
  expect(committedWhenRefreshed).toBe(true);
  expect(storageServiceClient.setCompanyHidden).toHaveBeenCalledOnce();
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
  expect(archived.read).toHaveBeenCalledOnce();
  expect(visible.read).not.toHaveBeenCalled();

  await mount().mutateAsync({ companyId: company.id, hidden: false });
  expect(visible.read).toHaveBeenCalledOnce();
  expect(archived.read).toHaveBeenCalledOnce();
  visible.unsubscribe();
  archived.unsubscribe();
});
