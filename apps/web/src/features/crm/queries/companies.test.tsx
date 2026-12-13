import { ThrownResultError } from '@core/util/result';
import { cleanup, render } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  QueryObserver,
} from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { CompanyDomainTakenError } from '../core/company';
import type { CrmCreateDependencies } from './dependencies';

const track = vi.hoisted(() => vi.fn());
vi.mock('@app/lib/analytics', () => ({ analytics: { track } }));
vi.mock('@service-storage/crm-contacts', () => ({
  invalidateCachedCrmContacts: vi.fn(async () => undefined),
}));
const refreshGraphqlLists = vi.hoisted(() => vi.fn(async () => undefined));
const creates = vi.hoisted(() => ({ company: vi.fn(), contact: vi.fn() }));
const edits = vi.hoisted(() => ({ rename: vi.fn(), domain: vi.fn() }));
vi.mock('@service-storage/graphql-crm-edits', () => ({
  renameGraphqlCrmCompany: edits.rename,
  editGraphqlCrmCompanyDomain: edits.domain,
}));
const cacheHost = vi.hoisted(() => vi.fn());
vi.mock('@service-storage/graphql-crm-create', () => ({
  createGraphqlCrmCompany: creates.company,
  createGraphqlCrmContact: creates.contact,
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: refreshGraphqlLists,
}));

import {
  createCompanyImporter,
  useCreateCompanyMutation,
  useCreateContactMutation,
  useEditCompanyDomainMutation,
  useSetCompanyNameMutation,
} from './companies';
import { crmKeys } from './keys';

const storage = { getCompanyByDomain: vi.fn() };
let client: QueryClient;

beforeEach(() => {
  track.mockReset();
  storage.getCompanyByDomain.mockReset();
  refreshGraphqlLists.mockClear();
  creates.company.mockReset();
  creates.contact.mockReset();
  cacheHost.mockReset();
  edits.rename.mockReset();
  edits.domain.mockReset();
  client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
});
afterEach(() => {
  cleanup();
  client.clear();
});

function mount() {
  const deps = {
    storage,
    client,
    hasLiveCache: () => Boolean(cacheHost()),
  } as unknown as CrmCreateDependencies;
  let mutations!: {
    company: ReturnType<typeof useCreateCompanyMutation>;
    contact: ReturnType<typeof useCreateContactMutation>;
    rename: ReturnType<typeof useSetCompanyNameMutation>;
    domain: ReturnType<typeof useEditCompanyDomainMutation>;
  };
  function Probe() {
    mutations = {
      company: useCreateCompanyMutation(deps),
      contact: useCreateContactMutation(deps),
      rename: useSetCompanyNameMutation(deps),
      domain: useEditCompanyDomainMutation(deps),
    };
    return null;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Probe />
    </QueryClientProvider>
  ));
  return mutations;
}

const confirmed = (id: string) => ({
  id,
  queued: false,
  effectsResolved: true,
  listsReadAgain: false,
  cacheRevalidates: false,
});

it('reports a created company and contact with their ids', async () => {
  creates.company.mockResolvedValue(confirmed('company-1'));
  creates.contact.mockResolvedValue(confirmed('contact-1'));
  const mutations = mount();

  await mutations.company.mutateAsync({ name: 'Acme', domain: 'acme.com' });
  await mutations.contact.mutateAsync({
    companyId: 'company-1',
    name: 'Ada',
    email: 'ada@acme.com',
  });

  expect(track.mock.calls).toEqual([
    ['crm_company_created', { companyId: 'company-1' }],
    ['crm_contact_created', { companyId: 'company-1', contactId: 'contact-1' }],
  ]);
});

it('names who sees a new record only when it is kept to its creator', async () => {
  creates.company.mockResolvedValue(confirmed('company-1'));
  creates.contact.mockResolvedValue(confirmed('contact-1'));
  const mutations = mount();

  await mutations.company.mutateAsync({ name: 'Acme', visibility: 'team' });
  await mutations.company.mutateAsync({ name: 'Acme', visibility: 'private' });
  await mutations.contact.mutateAsync({ name: 'Ada', phones: [] });
  await mutations.contact.mutateAsync({
    name: 'Ada',
    visibility: 'private',
    role: 'Owner',
    phones: ['+12025550143'],
  });

  // An older server refuses fields it doesn't know, so a Team record names none.
  expect(creates.company.mock.calls.map(([input]) => input)).toEqual([
    { name: 'Acme' },
    { name: 'Acme', visibility: 'PRIVATE' },
  ]);
  expect(creates.contact.mock.calls.map(([input]) => input)).toEqual([
    { name: 'Ada' },
    {
      name: 'Ada',
      visibility: 'PRIVATE',
      role: 'Owner',
      phones: ['+12025550143'],
    },
  ]);
});

/** A registered list's input. */
const list = (filters: object) => ({ initial: { filters } });
const EXCLUDED = { literal: { id: '00000000-0000-0000-0000-000000000000' } };
const OTHER = { literal: { id: 'other' } };
const NO_CRM_FILTERS = { crmCompanyFilter: EXCLUDED };
const NO_CRM = list(NO_CRM_FILTERS);
const COMPANIES = list({ crmCompanyFilter: OTHER });
const CONTACTS = list({ crmCompanyFilter: EXCLUDED, crmContactFilter: OTHER });

it('reads GraphQL lists that can show companies again after a create', async () => {
  creates.company.mockResolvedValue(confirmed('company-1'));
  cacheHost.mockReturnValue({});
  const mutations = mount();

  await mutations.company.mutateAsync({ name: 'Acme' });

  const where = refreshedLists(true);
  expect(where(COMPANIES)).toBe(true);
  expect(where(NO_CRM)).toBe(false);
});

it.each([
  { listsReadAgain: true },
  { cacheRevalidates: true },
  { queued: true, id: undefined },
])(
  'does not duplicate list reads when the create returns %o',
  async (state) => {
    creates.company.mockResolvedValue({ ...confirmed('company-1'), ...state });
    const mutations = mount();
    await mutations.company.mutateAsync({ name: 'Acme' });
    expect(refreshGraphqlLists).not.toHaveBeenCalled();
  }
);

/** The predicate of the one GraphQL list refresh the write started. */
function refreshedLists(unmaintainedOnly?: boolean) {
  expect(refreshGraphqlLists).toHaveBeenCalledOnce();
  const [options] = refreshGraphqlLists.mock.calls[0] as unknown as [
    { where: (input: unknown) => boolean; unmaintainedOnly?: boolean },
  ];
  expect(options.unmaintainedOnly).toBe(unmaintainedOnly);
  return options.where;
}

/** A company edit reads company lists the cache cannot keep current, and
 * every contact list: contact rows carry the company name and ID. */
function companyEditRefreshes(unmaintainedOnly: boolean) {
  expect(refreshGraphqlLists).toHaveBeenCalledTimes(2);
  const [[companies], [contacts]] = refreshGraphqlLists.mock
    .calls as unknown as [
    { where: (body: unknown) => boolean; unmaintainedOnly?: boolean },
  ][];
  expect(companies?.unmaintainedOnly).toBe(unmaintainedOnly);
  expect(contacts?.unmaintainedOnly).toBeUndefined();
  for (const [body, expected] of [
    [COMPANIES, [true, false]],
    [CONTACTS, [false, true]],
    [NO_CRM, [false, false]],
  ] as const)
    expect([companies?.where(body), contacts?.where(body)]).toEqual(expected);
}

it('reads GraphQL lists that can show contacts again after a contact create', async () => {
  creates.contact.mockResolvedValue(confirmed('contact-1'));
  const mutations = mount();

  await mutations.contact.mutateAsync({ companyId: 'company-1', name: 'Ada' });

  const where = refreshedLists(false);
  expect(where(CONTACTS)).toBe(true);
  expect(where(COMPANIES)).toBe(false);
  expect(where(NO_CRM)).toBe(false);
});

it.each([
  {
    record: 'company',
    stale: ['company search'],
  },
  {
    record: 'contact',
    stale: ['contact search'],
  },
  {
    // An address at a company's domain can file it under a new company.
    record: 'any',
    stale: ['contact search', 'company search'],
  },
])(
  'reads only the lists outside the cache a create of $record can add to',
  async ({ record, stale }) => {
    creates.company.mockResolvedValue(confirmed('company-1'));
    creates.contact.mockResolvedValue(confirmed('contact-1'));
    const lists = {
      'contact search': ['soup', 'crmPeople', 'all', 'ada', 100],
      'company search': ['soup', 'search', {}, { include_crm: true }],
      'other search': ['soup', 'search', {}, { include_crm: false }],
      'recently viewed': ['soup', 'recentlyViewed', {}],
    };
    for (const key of Object.values(lists)) client.setQueryData(key, []);
    const roster = crmKeys.companyContacts('other').queryKey;
    client.setQueryData(roster, []);
    const mutations = mount();

    if (record === 'company')
      await mutations.company.mutateAsync({ name: 'Acme' });
    else
      await mutations.contact.mutateAsync({
        companyId: record === 'contact' ? 'c' : undefined,
        name: 'Ada',
      });

    const invalidated = Object.entries(lists).flatMap(([name, key]) =>
      client.getQueryState(key)?.isInvalidated ? [name] : []
    );
    expect(invalidated).toEqual(stale);
    // A team contact at a company's domain joins that company's Team.
    expect(client.getQueryState(roster)?.isInvalidated).toBe(record === 'any');
  }
);

it('limits the live-cache fallback even when the create returned no usable effects', async () => {
  creates.company.mockResolvedValue({
    ...confirmed('company-1'),
    effectsResolved: false,
  });
  cacheHost.mockReturnValue({});
  const mutations = mount();

  await mutations.company.mutateAsync({ name: 'Acme' });

  expect(refreshedLists(true)(COMPANIES)).toBe(true);
});

it('refreshes company lists once after a batch of GraphQL creates', async () => {
  creates.company.mockResolvedValue(confirmed('company-1'));
  const importer = createCompanyImporter({
    client,
    storage,
    hasLiveCache: () => false,
  } as unknown as CrmCreateDependencies);
  const inputs = [
    { name: 'First company', domain: 'first.example' },
    { name: 'Second company', domain: 'second.example' },
  ];

  await Promise.all(inputs.map((input) => importer.create(input)));
  expect(creates.company.mock.calls).toEqual(
    inputs.map((input) => [input, 'batch'])
  );
  expect(refreshGraphqlLists).not.toHaveBeenCalled();
  await importer.refresh();
  expect(refreshedLists(false)(COMPANIES)).toBe(true);
});

it('reads GraphQL lists that can show the company again after a rename', async () => {
  edits.rename.mockResolvedValue(confirmed('company-1'));
  const mutations = mount();

  await mutations.rename.mutateAsync({ companyId: 'company-1', name: 'Acme' });

  companyEditRefreshes(false);
});

it('skips a duplicate company list read after the network exchange revalidates', async () => {
  edits.rename.mockResolvedValue({
    ...confirmed('company-1'),
    listsReadAgain: true,
  });
  await mount().rename.mutateAsync({ companyId: 'company-1', name: 'Acme' });
  expect(refreshGraphqlLists).not.toHaveBeenCalled();
});

it.each(['add', 'remove'] as const)(
  'reads GraphQL lists that can show the company again after a domain %s',
  async (change) => {
    const key = crmKeys.company('company-1').queryKey;
    client.setQueryData(key, { id: 'company-1', name: 'Acme', domains: [] });
    edits.domain.mockResolvedValue({
      ...confirmed('company-1'),
      payload: { companyId: 'company-1', domains: [{ domain: 'acme.com' }] },
    });
    cacheHost.mockReturnValue({});
    const mutations = mount();

    await mutations.domain.mutateAsync({
      companyId: 'company-1',
      domain: 'acme.io',
      change,
    });

    companyEditRefreshes(true);
    expect(client.getQueryData(key)).toEqual({
      id: 'company-1',
      name: 'Acme',
      domains: [{ companyId: 'company-1', domain: 'acme.com' }],
    });
  }
);

it.each([
  ['add', false],
  ['remove', false],
  ['add', true],
  ['remove', true],
] as const)(
  'refreshes blocked status after domain %s (replayed: %s)',
  async (change, replayed) => {
    const key = crmKeys.company('company-1').queryKey;
    const before = {
      id: 'company-1',
      name: 'Acme',
      domains: [],
      emailBlocked: change === 'remove',
    };
    const after = { ...before, emailBlocked: change === 'add' };
    client.setQueryData(key, before);
    const observer = new QueryObserver(client, {
      queryKey: key,
      queryFn: async () => after,
      staleTime: Infinity,
    });
    const stop = observer.subscribe(() => undefined);
    edits.domain.mockResolvedValue({
      ...confirmed('company-1'),
      payload: replayed ? undefined : { companyId: 'company-1', domains: [] },
      cacheRevalidates: replayed,
    });

    try {
      await mount().domain.mutateAsync({
        companyId: 'company-1',
        domain: 'mail.example.com',
        change,
      });
      expect(client.getQueryData(key)).toEqual(after);
    } finally {
      stop();
    }
  }
);

it('reports nothing when creation fails', async () => {
  creates.company.mockRejectedValue(new Error('Taken'));
  creates.contact.mockRejectedValue(new Error('Taken'));
  const mutations = mount();

  await expect(
    mutations.company.mutateAsync({ name: 'Acme', domain: 'acme.com' })
  ).rejects.toBeDefined();
  await expect(
    mutations.contact.mutateAsync({
      companyId: 'company-1',
      name: 'Ada',
      email: 'ada@acme.com',
    })
  ).rejects.toBeDefined();

  expect(track).not.toHaveBeenCalled();
});

const domainTaken = () =>
  new ThrownResultError([
    { code: 'CONFLICT', message: 'a crm company already exists' },
  ]);

async function refusal(promise: Promise<unknown>) {
  return promise.then(
    () => undefined,
    (error: unknown) => error
  );
}

it('names the company that already has a new company’s domain when the person can see it', async () => {
  creates.company.mockRejectedValue(domainTaken());
  storage.getCompanyByDomain.mockResolvedValue(
    ok({ company: { id: 'globex', name: 'Globex' } })
  );
  const mutations = mount();

  const error = await refusal(
    mutations.company.mutateAsync({ name: 'Globex 2', domain: 'globex.com' })
  );

  expect(error).toBeInstanceOf(CompanyDomainTakenError);
  expect(error).toMatchObject({ holder: 'Globex' });
  expect(storage.getCompanyByDomain).toHaveBeenCalledWith({
    domain: 'globex.com',
  });
});

it('names no company when the one with the domain is hidden from the person', async () => {
  creates.company.mockRejectedValue(domainTaken());
  storage.getCompanyByDomain.mockResolvedValue(ok({ company: null }));
  const mutations = mount();

  const error = await refusal(
    mutations.company.mutateAsync({ name: 'Globex', domain: 'globex.com' })
  );

  expect(error).toBeInstanceOf(CompanyDomainTakenError);
  expect(error).toMatchObject({ holder: undefined });
});

it('looks up no holder for a refusal that is not about a taken domain', async () => {
  const forbidden = new ThrownResultError([
    { code: 'FORBIDDEN', message: 'crm disabled' },
  ]);
  creates.company.mockRejectedValueOnce(forbidden);
  creates.company.mockRejectedValueOnce(domainTaken());
  const mutations = mount();

  await expect(
    mutations.company.mutateAsync({ name: 'Globex', domain: 'globex.com' })
  ).rejects.toBe(forbidden);
  await expect(
    mutations.company.mutateAsync({ name: 'Globex' })
  ).rejects.toBeInstanceOf(ThrownResultError);
  expect(storage.getCompanyByDomain).not.toHaveBeenCalled();
});

it('keeps the server’s refusal when the domain’s company cannot be looked up', async () => {
  const taken = domainTaken();
  creates.company.mockRejectedValue(taken);
  storage.getCompanyByDomain.mockResolvedValue(
    err([{ code: 'NETWORK_ERROR', message: 'offline' }])
  );
  const mutations = mount();

  await expect(
    mutations.company.mutateAsync({ name: 'Globex', domain: 'globex.com' })
  ).rejects.toBe(taken);
});

it("refreshes the details of the renamed company's contacts only", async () => {
  edits.rename.mockResolvedValue(confirmed('company-1'));
  const own = crmKeys.contact('contact-1').queryKey;
  const other = crmKeys.contact('contact-2').queryKey;
  client.setQueryData(own, { id: 'contact-1', companyId: 'company-1' });
  client.setQueryData(other, { id: 'contact-2', companyId: 'company-2' });
  const mutations = mount();

  await mutations.rename.mutateAsync({ companyId: 'company-1', name: 'Acme' });

  expect(client.getQueryState(own)?.isInvalidated).toBe(true);
  expect(client.getQueryState(other)?.isInvalidated).toBe(false);
});

it('reads a contact detail again when it was loading during a rename', async () => {
  edits.rename.mockResolvedValue(confirmed('company-1'));
  const key = crmKeys.contact('contact-3').queryKey;
  const answers: Array<(value: unknown) => void> = [];
  const observer = new QueryObserver(client, {
    queryKey: key,
    queryFn: () => new Promise((resolve) => answers.push(resolve)),
    staleTime: 60_000,
  });
  const unsubscribe = observer.subscribe(() => undefined);
  const mutations = mount();

  const rename = mutations.rename.mutateAsync({
    companyId: 'company-1',
    name: 'Acme',
  });
  await vi.waitFor(() => expect(answers).toHaveLength(2));
  // The read started before the rename answers with the old name.
  answers[0]?.({ id: 'contact-3', company: { name: 'Old' } });
  answers[1]?.({ id: 'contact-3', company: { name: 'Acme' } });
  await rename;

  expect(client.getQueryData(key)).toEqual({
    id: 'contact-3',
    company: { name: 'Acme' },
  });
  unsubscribe();
});

const summary = (id: string, name: string) => ({
  id,
  name,
  domain: 'example.com',
  hidden: false,
});

it("renames the company in its contacts' details before the server answers", async () => {
  let answer!: (value: unknown) => void;
  edits.rename.mockReturnValue(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  const own = crmKeys.contact('contact-1').queryKey;
  const other = crmKeys.contact('contact-2').queryKey;
  client.setQueryData(own, {
    id: 'contact-1',
    companyId: 'company-1',
    company: summary('company-1', 'Old'),
  });
  client.setQueryData(other, {
    id: 'contact-2',
    companyId: 'company-2',
    company: summary('company-2', 'Other'),
  });
  const mutations = mount();

  const rename = mutations.rename.mutateAsync({
    companyId: 'company-1',
    name: 'New',
  });
  await vi.waitFor(() =>
    expect(client.getQueryData(own)).toMatchObject({
      company: { name: 'New' },
    })
  );
  expect(client.getQueryData(other)).toMatchObject({
    company: { name: 'Other' },
  });
  answer(confirmed('company-1'));
  await rename;
});

it('restores the name and reads no detail again when a rename fails', async () => {
  edits.rename.mockRejectedValue(new Error('Refused'));
  const own = crmKeys.contact('contact-1').queryKey;
  client.setQueryData(own, {
    id: 'contact-1',
    companyId: 'company-1',
    company: summary('company-1', 'Old'),
  });
  const mutations = mount();

  await expect(
    mutations.rename.mutateAsync({ companyId: 'company-1', name: 'New' })
  ).rejects.toBeDefined();

  expect(client.getQueryData(own)).toMatchObject({
    company: { name: 'Old' },
  });
  expect(client.getQueryState(own)?.isInvalidated).toBe(false);
});
