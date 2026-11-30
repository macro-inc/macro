import { registerGraphqlSoupRevalidations } from '@queries/soup/graphql/active-queries';
import { type Client, gql } from '@urql/core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { crmEditRevalidations } from './graphql-crm-edits';

vi.mock('./graphql-soup', () => ({
  getGraphqlCacheHost: () => undefined,
  getGraphqlSoupClient: () => undefined,
}));

const NIL = '00000000-0000-0000-0000-000000000000';
const document = gql`query Soup($cursor: String) { soup(cursor: $cursor) { nextCursor } }`;
const client = { query: vi.fn() } as unknown as Client;

function list(name: string, filters: unknown, cacheMaintained: boolean) {
  const descriptor = { document, variables: { cursor: name } };
  onTestFinished(
    registerGraphqlSoupRevalidations(
      () => [descriptor],
      () => client,
      () => cacheMaintained,
      () => filters
    )
  );
  return descriptor;
}

const contacts = {
  crmCompanyFilter: { literal: { id: NIL } },
  crmContactFilter: { literal: { hidden: false } },
};
const companies = { crmCompanyFilter: { literal: { hidden: false } } };
const documents = { crmCompanyFilter: { literal: { id: NIL } } };

describe('CRM edit revalidations', () => {
  it('reads maintained contact lists again after a company edit', () => {
    const maintainedContacts = list('maintained contacts', contacts, true);
    list('maintained companies', companies, true);
    const unmaintainedCompanies = list(
      'unmaintained companies',
      companies,
      false
    );
    list('documents', documents, false);

    // A company rename, domain edit or merge does not return the contacts
    // whose company name and ID it changed.
    expect(crmEditRevalidations(client)).toEqual([
      unmaintainedCompanies,
      maintainedContacts,
    ]);
  });

  it('leaves maintained lists to the returned rows after a contact merge', () => {
    list('maintained contacts', contacts, true);
    list('maintained companies', companies, true);
    const unmaintainedContacts = list('unmaintained contacts', contacts, false);
    list('unmaintained companies', companies, false);

    expect(crmEditRevalidations(client, true)).toEqual([unmaintainedContacts]);
  });
});
