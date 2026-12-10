import type {
  CrmCompanyPatch,
  CrmContactPatch,
} from '@queries/soup/graphql/crm-record-revalidation';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import { QueryClient, type QueryKey } from '@tanstack/solid-query';
import { expect, it } from 'vitest';
import { crmKeys } from './keys';
import { readRemoteCrmEdits } from './remote-edits';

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
    domains: ['example.com'],
    updatedAt: BEFORE,
    ...fields,
  } as CrmCompanyPatch;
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

  await readRemoteCrmEdits(client)({
    contacts: [contactPatch(AFTER)],
    companies: [],
  });

  expect(invalidated(client, detail)).toBe(true);
  expect(invalidated(client, lookup)).toBe(true);
  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
});

it('reads nothing for its own echo or a custom property change', async () => {
  const client = new QueryClient();
  const detail = crmKeys.contact(person.id).queryKey;
  client.setQueryData(detail, person);
  client.setQueryData(teamListKey('company-1'), teamList(person));

  await readRemoteCrmEdits(client)({
    contacts: [contactPatch('2026-12-10T10:00:00+00:00')],
    companies: [],
  });

  expect(invalidated(client, detail)).toBe(false);
  expect(invalidated(client, teamListKey('company-1'))).toBe(false);
});

it('reads the Team list a person joined, and leaves other companies alone', async () => {
  const client = new QueryClient();
  client.setQueryData(teamListKey('company-1'), teamList(person));
  client.setQueryData(teamListKey('company-2'), teamList());
  client.setQueryData(teamListKey('company-3'), teamList());

  await readRemoteCrmEdits(client)({
    contacts: [contactPatch(AFTER, 'company-2')],
    companies: [],
  });

  expect(invalidated(client, teamListKey('company-1'))).toBe(true);
  expect(invalidated(client, teamListKey('company-2'))).toBe(true);
  expect(invalidated(client, teamListKey('company-3'))).toBe(false);
});

it('reads a company again only when a field it shows changed', async () => {
  const client = new QueryClient();
  const detail = crmKeys.company(company.id).queryKey;
  client.setQueryData(detail, company);

  await readRemoteCrmEdits(client)({
    contacts: [],
    companies: [companyPatch()],
  });
  expect(invalidated(client, detail)).toBe(false);

  for (const change of [
    { crmCompanyName: 'Renamed company' },
    { customLogoFileId: 'file-1' },
    { domains: ['example.com', 'example.org'] },
    { emailSync: false },
  ]) {
    client.setQueryData(detail, company);
    await readRemoteCrmEdits(client)({
      contacts: [],
      companies: [companyPatch(change)],
    });
    expect(invalidated(client, detail), JSON.stringify(change)).toBe(true);
  }
});
