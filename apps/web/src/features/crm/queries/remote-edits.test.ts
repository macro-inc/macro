import {
  type CrmCompanyPatch,
  type CrmContactPatch,
  type CrmRecordPatches,
  revalidateCrmRecordsForSoupUpdates,
} from '@queries/soup/graphql/crm-record-revalidation';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import {
  QueryClient,
  type QueryKey,
  QueryObserver,
} from '@tanstack/solid-query';
import { expect, it, onTestFinished, vi } from 'vitest';
import { companyContactsRows } from './company-contacts';
import { crmKeys } from './keys';
import { keepCrmReadsCurrent, readRemoteCrmEdits } from './remote-edits';

const BEFORE = '2026-12-10T10:00:00.000000Z';
const AFTER = '2026-12-10T10:05:00.123456+00:00';

const person: CrmContactResponse = {
  id: 'contact-1',
  companyId: 'company-1',
  email: 'person@example.com',
  name: 'Example person',
  role: 'Buyer',
  hidden: false,
  createdAt: BEFORE,
  updatedAt: BEFORE,
  firstInteraction: BEFORE,
  lastInteraction: BEFORE,
};

const company: CrmCompanyResponse = {
  id: 'company-1',
  teamId: 'team-1',
  name: 'Example company',
  iconUrl: null,
  customLogoFileId: null,
  emailSync: true,
  hidden: false,
  contacts: [],
  domains: [
    {
      id: 'domain-1',
      companyId: 'company-1',
      domain: 'example.com',
      createdAt: BEFORE,
    },
  ],
  createdAt: BEFORE,
  updatedAt: BEFORE,
};

function contactPatch(updatedAt: string, companyId = 'company-1') {
  return {
    __typename: 'GraphqlSoupCrmContact',
    id: person.id,
    contactCompanyId: companyId,
    updatedAt,
  } as CrmContactPatch;
}

function companyPatch(fields: Partial<CrmCompanyPatch> = {}) {
  return {
    __typename: 'GraphqlSoupCrmCompany',
    id: company.id,
    crmCompanyName: company.name,
    iconUrl: null,
    customLogoFileId: null,
    emailSync: true,
    hidden: false,
    domains: ['example.com'],
    updatedAt: BEFORE,
    ...fields,
  } as CrmCompanyPatch;
}

function patches(fields: Partial<CrmRecordPatches>): CrmRecordPatches {
  return {
    contacts: [],
    companies: [],
    removedContactIds: [],
    removedCompanyIds: [],
    ...fields,
  };
}

async function failRead(client: QueryClient, key: QueryKey, data?: unknown) {
  if (data !== undefined) client.setQueryData(key, data);
  await client
    .fetchQuery({
      queryKey: key,
      queryFn: () => Promise.reject(new Error('Not found')),
      retry: false,
    })
    .catch(() => undefined);
}

function teamListKey(companyId: string): QueryKey {
  return [...crmKeys.companyContacts(companyId).queryKey, false, ''];
}

function teamList(...contacts: CrmContactResponse[]) {
  return { pages: [{ contacts, search: '' }], pageParams: [null] };
}

function invalidated(client: QueryClient, key: QueryKey): boolean {
  return client.getQueryState(key)?.isInvalidated ?? false;
}

function dropped(client: QueryClient, key: QueryKey): boolean {
  return client.getQueryState(key) === undefined;
}

/** Shows `key` as an open view would, reading `data` again on each fetch. */
function open(client: QueryClient, key: QueryKey, data: unknown) {
  const read = vi.fn(async () => data);
  client.setQueryData(key, data);
  const observer = new QueryObserver(client, {
    queryKey: key,
    queryFn: read,
    staleTime: Number.POSITIVE_INFINITY,
  });
  onTestFinished(observer.subscribe(() => {}));
  return read;
}

it('reads a person again when another device changed their own fields', async () => {
  const client = new QueryClient();
  const detail = crmKeys.contact(person.id).queryKey;
  const lookup = crmKeys.contactByEmail(
    'team-1',
    'person@example.com'
  ).queryKey;
  client.setQueryData(detail, person);
  client.setQueryData(lookup, person);
  client.setQueryData(teamListKey('company-1'), teamList(person));

  await readRemoteCrmEdits(client)(
    patches({ contacts: [contactPatch(AFTER)] })
  );

  expect(invalidated(client, detail)).toBe(true);
  expect(invalidated(client, lookup)).toBe(true);
  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
});

it('reads an open Team list once for a batch that changes many of its people', async () => {
  const client = new QueryClient();
  const people = Array.from({ length: 10 }, (_, index) => ({
    ...person,
    id: `contact-${index}`,
  }));
  client.setQueryData(teamListKey('company-1'), teamList(...people));
  let reads = 0;
  const observer = new QueryObserver(client, {
    queryKey: teamListKey('company-1'),
    queryFn: async () => {
      reads += 1;
      return teamList(...people);
    },
    staleTime: Number.POSITIVE_INFINITY,
  });
  const unsubscribe = observer.subscribe(() => undefined);

  await readRemoteCrmEdits(client)(
    patches({
      contacts: people.map((row) => ({ ...contactPatch(AFTER), id: row.id })),
    })
  );

  expect(reads).toBe(1);
  unsubscribe();
});

it('reads nothing for its own echo or a custom property change', async () => {
  const client = new QueryClient();
  const detail = crmKeys.contact(person.id).queryKey;
  client.setQueryData(detail, person);
  client.setQueryData(teamListKey('company-1'), teamList(person));

  await readRemoteCrmEdits(client)(
    patches({ contacts: [contactPatch('2026-12-10T10:00:00+00:00')] })
  );

  expect(invalidated(client, detail)).toBe(false);
  expect(invalidated(client, teamListKey('company-1'))).toBe(false);
});

it('reads the Team list a person joined, and leaves other companies alone', async () => {
  const client = new QueryClient();
  client.setQueryData(teamListKey('company-1'), teamList(person));
  client.setQueryData(teamListKey('company-2'), teamList());
  client.setQueryData(teamListKey('company-3'), teamList());

  await readRemoteCrmEdits(client)(
    patches({ contacts: [contactPatch(AFTER, 'company-2')] })
  );

  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
  expect(invalidated(client, teamListKey('company-2'))).toBe(true);
  expect(invalidated(client, teamListKey('company-3'))).toBe(false);
});

it('reads a company again only when a field it shows changed', async () => {
  const client = new QueryClient();
  const detail = crmKeys.company(company.id).queryKey;
  client.setQueryData(detail, company);

  await readRemoteCrmEdits(client)(patches({ companies: [companyPatch()] }));
  expect(invalidated(client, detail)).toBe(false);

  for (const change of [
    { crmCompanyName: 'Renamed company' },
    { customLogoFileId: 'file-1' },
    { domains: ['example.com', 'example.org'] },
    { emailSync: false },
    { hidden: true },
  ]) {
    client.setQueryData(detail, company);
    await readRemoteCrmEdits(client)(
      patches({ companies: [companyPatch(change)] })
    );
    expect(invalidated(client, detail), JSON.stringify(change)).toBe(true);
  }
});

it('drops what holds a person or company the viewer can no longer see while nothing shows it', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  const lookup = crmKeys.contactByEmail(
    'team-1',
    'person@example.com'
  ).queryKey;
  const companyDetail = crmKeys.company(company.id).queryKey;
  client.setQueryData(personDetail, person);
  client.setQueryData(lookup, person);
  client.setQueryData(companyDetail, company);
  client.setQueryData(teamListKey('company-1'), teamList(person));
  client.setQueryData(teamListKey('company-2'), teamList());

  await readRemoteCrmEdits(client)(patches({ removedContactIds: [person.id] }));

  expect(dropped(client, personDetail)).toBe(true);
  expect(dropped(client, lookup)).toBe(true);
  expect(
    companyContactsRows(client.getQueryData(teamListKey('company-1')))
  ).toEqual([]);
  expect(invalidated(client, teamListKey('company-1'))).toBe(false);
  expect(dropped(client, companyDetail)).toBe(false);
  expect(invalidated(client, companyDetail)).toBe(false);
  expect(invalidated(client, teamListKey('company-2'))).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ removedCompanyIds: [company.id] })
  );

  expect(dropped(client, companyDetail)).toBe(true);
  expect(dropped(client, teamListKey('company-2'))).toBe(false);
  expect(invalidated(client, teamListKey('company-2'))).toBe(false);
});

it('takes a person the viewer can no longer see out of an open Team list without reading it', async () => {
  const client = new QueryClient();
  const colleague = { ...person, id: 'contact-2', email: 'other@example.com' };
  const readList = open(
    client,
    teamListKey('company-1'),
    teamList(person, colleague)
  );

  await readRemoteCrmEdits(client)(patches({ removedContactIds: [person.id] }));

  expect(readList).not.toHaveBeenCalled();
  expect(invalidated(client, teamListKey('company-1'))).toBe(false);
  expect(
    companyContactsRows(client.getQueryData(teamListKey('company-1')))
  ).toEqual([colleague]);
});

it('reads an open record the viewer can no longer see again in place and drops its copies nothing shows', async () => {
  const client = new QueryClient();
  const companyDetail = crmKeys.company(company.id).queryKey;
  const readCompany = open(client, companyDetail, company);
  client.setQueryData(teamListKey(company.id), teamList(person));

  await readRemoteCrmEdits(client)(
    patches({ removedCompanyIds: [company.id] })
  );

  expect(readCompany).toHaveBeenCalledOnce();
  expect(dropped(client, companyDetail)).toBe(false);
  expect(dropped(client, teamListKey(company.id))).toBe(true);
});

it('reads a refused person or company again once a restore shows it', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  const companyDetail = crmKeys.company(company.id).queryKey;
  await failRead(client, personDetail, person);
  await failRead(client, companyDetail);

  await readRemoteCrmEdits(client)(
    patches({
      contacts: [contactPatch(BEFORE)],
      companies: [companyPatch()],
    })
  );

  expect(invalidated(client, personDetail)).toBe(true);
  expect(invalidated(client, companyDetail)).toBe(true);
});

it('reads the people of a company archived or restored on another device', async () => {
  const client = new QueryClient();
  const elsewhere = { ...person, id: 'contact-2', companyId: 'company-2' };
  const personDetail = crmKeys.contact(person.id).queryKey;
  const otherDetail = crmKeys.contact(elsewhere.id).queryKey;
  client.setQueryData(crmKeys.company(company.id).queryKey, company);
  client.setQueryData(personDetail, person);
  client.setQueryData(otherDetail, elsewhere);
  client.setQueryData(teamListKey('company-1'), teamList(person));
  client.setQueryData(teamListKey('company-2'), teamList(elsewhere));

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ emailSync: false })] })
  );

  expect(invalidated(client, personDetail)).toBe(false);
  expect(invalidated(client, teamListKey('company-1'))).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );

  expect(invalidated(client, personDetail)).toBe(true);
  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
  expect(invalidated(client, otherDetail)).toBe(false);
  expect(invalidated(client, teamListKey('company-2'))).toBe(false);
});

it('reads the Team list a restore refills, though it shows no one yet', async () => {
  const client = new QueryClient();
  client.setQueryData(crmKeys.company(company.id).queryKey, {
    ...company,
    hidden: true,
  });
  client.setQueryData(teamListKey('company-1'), teamList());

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: false })] })
  );

  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
});

it('reads the open people of a company the viewer can no longer see', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  const otherDetail = crmKeys.contact('contact-2').queryKey;
  const readPerson = open(client, personDetail, person);
  client.setQueryData(otherDetail, {
    ...person,
    id: 'contact-2',
    companyId: 'company-2',
  });

  await readRemoteCrmEdits(client)(
    patches({ removedCompanyIds: [company.id] })
  );

  expect(readPerson).toHaveBeenCalledOnce();
  expect(dropped(client, otherDetail)).toBe(false);
  expect(invalidated(client, otherDetail)).toBe(false);
});

it('reads the people of a company a member sees again after a restore', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  await failRead(client, personDetail, person);
  await failRead(client, teamListKey('company-1'), teamList(person));

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: false })] })
  );

  expect(invalidated(client, personDetail)).toBe(true);
  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
});

it('leaves a person archived on their own and the Archived tab alone on a company edit', async () => {
  const client = new QueryClient();
  const archived = {
    ...person,
    hidden: true,
    company: { id: company.id, hidden: false, name: company.name },
  };
  const personDetail = crmKeys.contact(person.id).queryKey;
  const archivedTab = [
    ...crmKeys.companyContacts(company.id).queryKey,
    true,
    '',
  ];
  client.setQueryData(crmKeys.company(company.id).queryKey, company);
  client.setQueryData(personDetail, archived);
  client.setQueryData(archivedTab, teamList(archived));

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ emailSync: false })] })
  );

  expect(invalidated(client, personDetail)).toBe(false);
  expect(invalidated(client, archivedTab)).toBe(false);
});

it('reads a person opened while their company was archived once it is restored', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  await failRead(client, personDetail);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );
  expect(invalidated(client, personDetail)).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: false })] })
  );
  expect(invalidated(client, personDetail)).toBe(true);
});

it('reads an open person again when their company is renamed', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  client.setQueryData(personDetail, {
    ...person,
    company: { id: company.id, hidden: false, name: company.name },
  });

  await readRemoteCrmEdits(client)(patches({ companies: [companyPatch()] }));
  expect(invalidated(client, personDetail)).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ crmCompanyName: 'Renamed' })] })
  );
  expect(invalidated(client, personDetail)).toBe(true);
});

it('reads an open person whose company changed archive state, from the company they show', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  const shows = (hidden: boolean) =>
    client.setQueryData(personDetail, {
      ...person,
      company: { id: company.id, hidden, name: company.name },
    });

  shows(true);
  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );
  expect(invalidated(client, personDetail)).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: false })] })
  );
  expect(invalidated(client, personDetail)).toBe(true);

  shows(false);
  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );
  expect(invalidated(client, personDetail)).toBe(true);
});

it('reads an open person again when the domain their unnamed company shows changes', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  client.setQueryData(personDetail, {
    ...person,
    company: {
      id: company.id,
      hidden: false,
      name: null,
      domain: 'example.com',
    },
  });

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ crmCompanyName: null })] })
  );
  expect(invalidated(client, personDetail)).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({
      companies: [
        companyPatch({ crmCompanyName: null, domains: ['example.org'] }),
      ],
    })
  );
  expect(invalidated(client, personDetail)).toBe(true);
});

it('ignores a company summary left from the company a person was at before', async () => {
  const client = new QueryClient();
  const personDetail = crmKeys.contact(person.id).queryKey;
  client.setQueryData(personDetail, {
    ...person,
    company: { id: 'company-0', hidden: true, name: 'Former company' },
  });

  await readRemoteCrmEdits(client)(patches({ companies: [companyPatch()] }));
  expect(invalidated(client, personDetail)).toBe(false);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );
  expect(invalidated(client, personDetail)).toBe(true);
});

it('reads address lookups that found no one again once a company they could not see is restored', async () => {
  const client = new QueryClient();
  const atDomain = crmKeys.contactByEmail(
    'team-1',
    'person@example.com'
  ).queryKey;
  const elsewhere = crmKeys.contactByEmail(
    'team-1',
    'person@example.org'
  ).queryKey;
  const found = crmKeys.contactByEmail('team-1', 'other@example.com').queryKey;
  client.setQueryData(atDomain, null);
  client.setQueryData(elsewhere, null);
  client.setQueryData(found, {
    ...person,
    id: 'contact-2',
    companyId: 'company-2',
  });

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: true })] })
  );
  expect(invalidated(client, atDomain)).toBe(false);

  // A company's patch names none of its people, whose addresses need not be
  // at its domains.
  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ hidden: false })] })
  );
  expect(invalidated(client, atDomain)).toBe(true);
  expect(invalidated(client, elsewhere)).toBe(true);
  expect(invalidated(client, found)).toBe(false);
});

it('leaves address lookups alone for an edit to a company the viewer holds as visible', async () => {
  const client = new QueryClient();
  const lookup = crmKeys.contactByEmail(
    'team-1',
    'person@example.com'
  ).queryKey;
  client.setQueryData(lookup, null);
  client.setQueryData(crmKeys.company(company.id).queryKey, company);

  await readRemoteCrmEdits(client)(
    patches({ companies: [companyPatch({ crmCompanyName: 'Renamed' })] })
  );
  expect(invalidated(client, lookup)).toBe(false);
});

it('reads address lookups that found no one again once a person is restored, at any of their addresses', async () => {
  const client = new QueryClient();
  const primary = crmKeys.contactByEmail(
    'team-1',
    'person@example.com'
  ).queryKey;
  const secondary = crmKeys.contactByEmail(
    'team-1',
    'person@example.org'
  ).queryKey;
  const found = crmKeys.contactByEmail('team-1', 'other@example.com').queryKey;
  client.setQueryData(primary, null);
  client.setQueryData(secondary, null);
  client.setQueryData(found, { ...person, id: 'contact-2' });

  await readRemoteCrmEdits(client)(
    patches({
      contacts: [
        { ...contactPatch(AFTER), contactEmail: 'person@example.com' },
      ],
    })
  );
  expect(invalidated(client, primary)).toBe(true);
  expect(invalidated(client, secondary)).toBe(true);
  expect(invalidated(client, found)).toBe(false);
});

it('drops the copy of a record the viewer lost once every view of it closed, so opening it reads the server first', async () => {
  const client = new QueryClient();
  const detail = crmKeys.contact(person.id).queryKey;
  const archive: SoupUpdatesSubscription['soupUpdates'] = [
    {
      __typename: 'GraphqlCacheDeletion',
      graphqlTypeName: 'GraphqlSoupCrmContact',
      entityId: person.id,
    },
  ];
  client.setQueryData(detail, person);

  await revalidateCrmRecordsForSoupUpdates(archive);
  expect(dropped(client, detail)).toBe(false);

  keepCrmReadsCurrent(client);
  keepCrmReadsCurrent(client);
  await revalidateCrmRecordsForSoupUpdates(archive);
  expect(dropped(client, detail)).toBe(true);
});
