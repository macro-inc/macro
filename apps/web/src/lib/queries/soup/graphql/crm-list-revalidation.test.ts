import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  CRM_LIST_PASS_INTERVAL_MS,
  revalidateCrmListsForSoupUpdates,
} from './crm-list-revalidation';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

const list = (filters: object) => ({ initial: { filters } });
const and = (left: object, right: object) => ({ and: { left, right } });
const active = { literal: { hidden: false } };
const archived = { literal: { hidden: true } };
const search = (text: string) => ({ literal: { search: text } });
const people = (filter: object = active) => list({ crmContactFilter: filter });
const companies = (filter: object = active) =>
  list({ crmCompanyFilter: filter });

// A record made a moment ago, and one made last month and changed now.
const created = {
  createdAt: '2026-12-14T00:00:00Z',
  updatedAt: '2026-12-14T00:00:00Z',
};
const older = {
  createdAt: '2026-11-14T00:00:00Z',
  updatedAt: '2026-12-14T00:00:00Z',
};
type Times = typeof created;

function person(
  fields: {
    name?: string;
    email?: string;
    role?: string;
    hidden?: boolean;
    times?: Times;
  },
  id = crypto.randomUUID()
): SoupPatch {
  return {
    __typename: 'SoupUpdated',
    item: {
      __typename: 'GraphqlSoupCrmContact',
      id,
      crmContactName: fields.name ?? null,
      contactEmail: fields.email ?? null,
      contactRole: fields.role ?? null,
      hidden: fields.hidden ?? false,
      ...(fields.times ?? created),
    },
  } as unknown as SoupPatch;
}

function company(
  fields: {
    name?: string;
    domains?: string[];
    hidden?: boolean;
    times?: Times;
  },
  id = crypto.randomUUID()
): SoupPatch {
  return {
    __typename: 'SoupUpdated',
    item: {
      __typename: 'GraphqlSoupCrmCompany',
      id,
      crmCompanyName: fields.name ?? null,
      domains: fields.domains ?? [],
      hidden: fields.hidden ?? false,
      ...(fields.times ?? created),
    },
  } as unknown as SoupPatch;
}

function registerList(
  input: unknown,
  options: {
    maintained?: boolean;
    shown?: readonly string[];
    refresh?: () => Promise<void>;
  } = {}
) {
  const refresh = vi.fn(options.refresh ?? (async () => {}));
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => input,
      cacheMaintained: () => options.maintained ?? false,
      holds: (key) => options.shown?.includes(key) ?? false,
    })
  );
  return refresh;
}

// Each test starts well after the last pass, so its first patch reads at once.
let now = Date.parse('2026-12-14T00:00:00Z');
const later = () => {
  now += 10 * CRM_LIST_PASS_INTERVAL_MS;
  vi.setSystemTime(now);
};
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
  later();
});
afterEach(() => {
  vi.useRealTimers();
});

describe('revalidateCrmListsForSoupUpdates', () => {
  it('reads a searched people list again for a new person its search finds', async () => {
    const byName = registerList(people(and(active, search('alder'))));
    const byEmail = registerList(people(search(' Alder@Example.com ')));
    const byRole = registerList(people(search('buyer')));

    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Ann Alder', email: 'alder@example.com', role: 'Buyer' }),
    ]);

    expect(byName).toHaveBeenCalledOnce();
    expect(byEmail).toHaveBeenCalledOnce();
    expect(byRole).toHaveBeenCalledOnce();
  });

  it('reads nothing for a person the search does not find', async () => {
    const searched = registerList(people(and(active, search('alder'))));

    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Bea Birch', email: 'birch@example.com', role: 'Buyer' }),
    ]);

    expect(searched).not.toHaveBeenCalled();
  });

  it('reads nothing for a person the list already shows, or a list the cache maintains', async () => {
    const id = crypto.randomUUID();
    const showing = registerList(people(search('alder')), {
      shown: [`GraphqlSoupCrmContact:${id}`],
    });
    const maintained = registerList(people(), { maintained: true });

    await revalidateCrmListsForSoupUpdates([person({ name: 'Ann Alder' }, id)]);

    expect(showing).not.toHaveBeenCalled();
    expect(maintained).not.toHaveBeenCalled();
  });

  it('reads an unsearched list the cache does not maintain (A to Z) for a person it does not show', async () => {
    const aToZ = registerList(people());

    await revalidateCrmListsForSoupUpdates([person({ name: 'Ann Alder' })]);

    expect(aToZ).toHaveBeenCalledOnce();
  });

  it('reads a searched list for a change to an older record its search finds, and an unsearched one only for a new record', async () => {
    const searchedPeople = registerList(people(and(active, search('alder'))));
    const aToZPeople = registerList(people());
    const aToZCompanies = registerList(companies());

    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Ann Alder', times: older }),
      company({ name: 'Juniper Co', times: older }),
    ]);
    expect(searchedPeople).toHaveBeenCalledOnce();
    expect(aToZPeople).not.toHaveBeenCalled();
    expect(aToZCompanies).not.toHaveBeenCalled();

    later();
    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Bea Birch' }),
      company({
        name: 'Cedar Co',
        // An import keeps the source's last activity, before the create.
        times: {
          createdAt: created.createdAt,
          updatedAt: '2026-01-02T00:00:00Z',
        },
      }),
    ]);
    expect(searchedPeople).toHaveBeenCalledOnce();
    expect(aToZPeople).toHaveBeenCalledOnce();
    expect(aToZCompanies).toHaveBeenCalledOnce();
  });

  it('reads an archived list only for an archived record, and an active list only for an active one', async () => {
    const archivedPeople = registerList(people(and(archived, search('alder'))));
    const activePeople = registerList(people(and(active, search('alder'))));
    const archivedCompanies = registerList(companies(archived));

    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Ann Alder' }),
      company({ name: 'Juniper Co' }),
    ]);
    expect(archivedPeople).not.toHaveBeenCalled();
    expect(activePeople).toHaveBeenCalledOnce();
    expect(archivedCompanies).not.toHaveBeenCalled();

    later();
    await revalidateCrmListsForSoupUpdates([
      person({ name: 'Ann Alder', hidden: true }),
    ]);
    expect(archivedPeople).toHaveBeenCalledOnce();
    expect(activePeople).toHaveBeenCalledOnce();
  });

  it('counts a search under or as finding the person, and a nil ID as excluding people', async () => {
    const either = registerList(
      people({ or: { left: search('alder'), right: search('zed') } })
    );
    const none = registerList(people({ literal: { id: NIL_UUID } }));

    await revalidateCrmListsForSoupUpdates([person({ name: 'Bea Birch' })]);

    expect(either).toHaveBeenCalledOnce();
    expect(none).not.toHaveBeenCalled();
  });

  it('reads a searched company list again for a company its search finds by name, domain or website address', async () => {
    const byName = registerList(companies(and(active, search('Juniper'))));
    const byDomain = registerList(companies(search('juniper.example')));
    const byWebsite = registerList(
      companies(search('https://www.Juniper.example/pricing?ref=ad'))
    );
    const byWww = registerList(companies(search('www.juniper.example')));
    const byLink = registerList(companies(search('juniper.example?ref=x')));
    const elsewhere = registerList(companies(search('cedar')));
    const otherWebsite = registerList(
      companies(search('https://www.cedar.example/'))
    );

    await revalidateCrmListsForSoupUpdates([
      company({ name: 'Juniper Co', domains: ['juniper.example'] }),
    ]);

    expect(byName).toHaveBeenCalledOnce();
    expect(byDomain).toHaveBeenCalledOnce();
    expect(byWebsite).toHaveBeenCalledOnce();
    expect(byWww).toHaveBeenCalledOnce();
    expect(byLink).toHaveBeenCalledOnce();
    expect(elsewhere).not.toHaveBeenCalled();
    expect(otherWebsite).not.toHaveBeenCalled();
  });

  it('searches a company name with a slash as typed', async () => {
    const asTyped = registerList(companies(search('Acme / Partners')));
    const otherSlash = registerList(companies(search('Acme / Other')));

    await revalidateCrmListsForSoupUpdates([
      company({ name: 'Acme / Partners Ltd' }),
    ]);

    expect(asTyped).toHaveBeenCalledOnce();
    expect(otherSlash).not.toHaveBeenCalled();
  });

  it('reads a company patch into company lists only, and a person patch into people lists only', async () => {
    const general = registerList(list({}));
    const peopleList = registerList(people());
    const companyList = registerList(companies());

    await revalidateCrmListsForSoupUpdates([company({ name: 'Juniper Co' })]);
    expect(general).not.toHaveBeenCalled();
    expect(peopleList).not.toHaveBeenCalled();
    expect(companyList).toHaveBeenCalledOnce();

    later();
    await revalidateCrmListsForSoupUpdates([person({ name: 'Ann Alder' })]);
    expect(general).not.toHaveBeenCalled();
    expect(peopleList).toHaveBeenCalledOnce();
    expect(companyList).toHaveBeenCalledOnce();
  });

  it('ignores patches about other records', async () => {
    const searched = registerList(people(search('alder')));

    await revalidateCrmListsForSoupUpdates([
      {
        __typename: 'SoupUpdated',
        item: { __typename: 'GraphqlSoupDocument', id: crypto.randomUUID() },
      } as unknown as SoupPatch,
      {
        __typename: 'GraphqlCacheDeletion',
        graphqlTypeName: 'GraphqlSoupCrmContact',
        entityId: crypto.randomUUID(),
      },
    ]);

    expect(searched).not.toHaveBeenCalled();
  });

  it('reads a list once for patches arriving together, and at most once an interval for a stream of them', async () => {
    const aToZ = registerList(people());

    await Promise.all([
      revalidateCrmListsForSoupUpdates([person({ name: 'Import 1' })]),
      revalidateCrmListsForSoupUpdates([person({ name: 'Import 2' })]),
    ]);
    expect(aToZ).toHaveBeenCalledOnce();

    const stream = [3, 4, 5].map((n) =>
      revalidateCrmListsForSoupUpdates([person({ name: `Import ${n}` })])
    );
    await vi.advanceTimersByTimeAsync(CRM_LIST_PASS_INTERVAL_MS - 1);
    expect(aToZ).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(1);
    await Promise.all(stream);
    expect(aToZ).toHaveBeenCalledTimes(2);
  });
});
