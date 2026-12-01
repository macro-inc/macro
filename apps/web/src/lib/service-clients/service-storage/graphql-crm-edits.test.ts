import { Telemetry } from '@macro-inc/observability';
import { registerGraphqlSoupRevalidations } from '@queries/soup/graphql/active-queries';
import { type Client, gql } from '@urql/core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import {
  commitGraphqlCrmMerge,
  crmEditRevalidations,
} from './graphql-crm-edits';

const soup = vi.hoisted(() => ({
  mutation: vi.fn(() => ({
    toPromise: async () => ({ data: undefined, error: undefined }),
  })),
}));
vi.mock('./graphql-soup', () => ({
  getGraphqlCacheHost: () => undefined,
  getGraphqlSoupClient: () => soup,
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

describe('CRM merge commit', () => {
  it('answers before the mounted queries read again', async () => {
    await Telemetry.span('test', (span) =>
      commitGraphqlCrmMerge(
        {
          recordType: 'COMPANY',
          survivorId: 'kept',
          sourceIds: ['old'],
          revision: 'r',
          requestKey: 'key',
          sharingRules: 'KEEP',
        },
        span
      )
    ).catch(() => undefined);

    expect(soup.mutation).toHaveBeenCalledWith(
      expect.anything(),
      expect.anything(),
      expect.objectContaining({
        deferNetworkRevalidation: undefined,
        networkRevalidationAfterAnswer: true,
      })
    );
  });
});
