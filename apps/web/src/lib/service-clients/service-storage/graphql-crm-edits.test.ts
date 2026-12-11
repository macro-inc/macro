import { withOptimisticMutationDisposition } from '@graphql-cache/exchange/optimistic';
import type { MutationSettlement } from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import { registerGraphqlSoupRevalidations } from '@queries/soup/graphql/active-queries';
import { type Client, gql } from '@urql/core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import {
  commitGraphqlCrmMerge,
  crmEditRevalidations,
  deleteGraphqlCrmRecords,
  setGraphqlCrmCompanyLogo,
} from './graphql-crm-edits';

const soup = vi.hoisted(() => ({
  mutation: vi.fn(() => ({
    toPromise: async (): Promise<unknown> => ({
      data: undefined,
      error: undefined,
    }),
  })),
  host: undefined as
    | {
        onMutationSettled: (
          listener: (event: MutationSettlement) => void
        ) => () => void;
      }
    | undefined,
}));
vi.mock('./graphql-soup', () => ({
  getGraphqlCacheHost: () => soup.host,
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

  it('says when the queue holds the merge, then answers once it commits', async () => {
    let settled!: (event: MutationSettlement) => void;
    soup.host = {
      onMutationSettled: (listener) => {
        settled = listener;
        return () => {};
      },
    };
    onTestFinished(() => {
      soup.host = undefined;
    });
    vi.spyOn(crypto, 'randomUUID').mockReturnValueOnce(
      '00000000-0000-4000-8000-000000000001'
    );
    soup.mutation.mockReturnValueOnce({
      toPromise: async () =>
        withOptimisticMutationDisposition(
          { operation: { context: {} }, data: undefined } as never,
          { kind: 'queued', transactionId: '7' }
        ),
    });
    const onQueued = vi.fn();

    const outcome = Telemetry.span('test', (span) =>
      commitGraphqlCrmMerge(
        {
          recordType: 'COMPANY',
          survivorId: 'kept',
          sourceIds: ['old'],
          revision: 'r',
          requestKey: 'key',
          sharingRules: 'KEEP',
        },
        span,
        onQueued
      )
    );
    await vi.waitFor(() => expect(onQueued).toHaveBeenCalledOnce());

    settled({
      mutationUuid: '00000000-0000-4000-8000-000000000001',
      status: 'committed',
    } as MutationSettlement);
    await expect(outcome).resolves.toMatchObject({ effectsResolved: true });
  });
});

it.each(['logo-1', null])(
  'settles logo changes from the authorized company projection: %s',
  async (fileId) => {
    const payload = {
      companyId: 'company-1',
      result: {
        __typename: 'GraphqlMutationSuccess',
        effects: [
          {
            __typename: 'SoupUpdated',
            item: {
              id: 'company-1',
              __typename: 'GraphqlSoupCrmCompany',
              customLogoFileId: fileId,
              iconUrl: fileId ? 'https://static.example/file/logo-1' : null,
            },
          },
        ],
      },
    };
    soup.mutation.mockReturnValueOnce({
      toPromise: async () => ({ data: { setCrmCompanyLogo: payload } }),
    });
    await expect(
      setGraphqlCrmCompanyLogo({ companyId: 'company-1', fileId })
    ).resolves.toMatchObject({
      payload,
      effectsResolved: true,
    });
  }
);

describe('CRM record deletion', () => {
  it('counts its effects resolved only when every deleted record has a tombstone', async () => {
    const answer = (entityIds: string[]) => ({
      toPromise: async () => ({
        operation: { context: {} },
        error: undefined,
        data: {
          deleteCrmRecords: {
            removalId: 'removal',
            companyIds: ['company'],
            contactIds: ['person'],
            blockedDomains: [],
            result: {
              __typename: 'GraphqlMutationSuccess',
              effects: entityIds.map((entityId) => ({
                __typename: 'GraphqlCacheDeletion',
                graphqlTypeName: 'GraphqlSoupCrmCompany',
                entityId,
              })),
            },
          },
        },
      }),
    });
    soup.mutation
      .mockReturnValueOnce(answer(['company', 'person']))
      .mockReturnValueOnce(answer(['company']));
    const remove = () =>
      Telemetry.span('test', (span) =>
        deleteGraphqlCrmRecords(
          {
            records: [{ id: 'company', recordType: 'COMPANY' }],
            revision: 'r',
            requestKey: 'key',
            blockDomains: false,
          },
          span
        )
      );

    expect((await remove()).effectsResolved).toBe(true);
    expect((await remove()).effectsResolved).toBe(false);
  });
});
