import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { expect, it, onTestFinished, vi } from 'vitest';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  registerCrmRecordReader,
  revalidateCrmPeopleListsForSoupUpdates,
  revalidateCrmRecordsForSoupUpdates,
} from './crm-record-revalidation';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

function updated(__typename: string, id: string) {
  return { __typename: 'SoupUpdated', item: { __typename, id } } as SoupPatch;
}

function deleted(graphqlTypeName: string, entityId: string) {
  return {
    __typename: 'GraphqlCacheDeletion',
    graphqlTypeName,
    entityId,
  } as SoupPatch;
}

it('hands each owner one run with the CRM records a batch carries', async () => {
  const owner = {};
  const read = vi.fn();
  const first = registerCrmRecordReader(owner, read);
  const second = registerCrmRecordReader(owner, vi.fn());

  await revalidateCrmRecordsForSoupUpdates([
    updated('GraphqlSoupCrmContact', 'contact-1'),
    updated('GraphqlSoupCrmCompany', 'company-1'),
    updated('GraphqlSoupDocument', 'document-1'),
    deleted('GraphqlSoupCrmContact', 'contact-2'),
    deleted('GraphqlSoupCrmCompany', 'company-2'),
    deleted('GraphqlSoupDocument', 'document-2'),
  ]);

  expect(read).toHaveBeenCalledTimes(1);
  expect(read).toHaveBeenCalledWith({
    contacts: [expect.objectContaining({ id: 'contact-1' })],
    companies: [expect.objectContaining({ id: 'company-1' })],
    removedContactIds: ['contact-2'],
    removedCompanyIds: ['company-2'],
  });

  first();
  first();
  await revalidateCrmRecordsForSoupUpdates([
    updated('GraphqlSoupCrmContact', 'contact-1'),
  ]);
  expect(read).toHaveBeenCalledTimes(2);

  second();
  await revalidateCrmRecordsForSoupUpdates([
    updated('GraphqlSoupCrmContact', 'contact-1'),
  ]);
  expect(read).toHaveBeenCalledTimes(2);
});

it('runs no reader for a batch without CRM records', async () => {
  const read = vi.fn();
  const release = registerCrmRecordReader({}, read);

  await revalidateCrmRecordsForSoupUpdates([
    updated('GraphqlSoupDocument', 'document-1'),
    deleted('GraphqlSoupDocument', 'document-2'),
  ]);

  expect(read).not.toHaveBeenCalled();
  release();
});

it('runs readers for a batch that only removes CRM records', async () => {
  const read = vi.fn();
  const release = registerCrmRecordReader({}, read);

  await revalidateCrmRecordsForSoupUpdates([
    deleted('GraphqlSoupCrmContact', 'contact-1'),
  ]);

  expect(read).toHaveBeenCalledWith({
    contacts: [],
    companies: [],
    removedContactIds: ['contact-1'],
    removedCompanyIds: [],
  });
  release();
});

function registerList(filters: object) {
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => ({ initial: { filters } }),
      cacheMaintained: () => true,
    })
  );
  return refresh;
}

function company(id: string, hidden: boolean) {
  return {
    __typename: 'SoupUpdated',
    item: { __typename: 'GraphqlSoupCrmCompany', id, hidden },
  } as SoupPatch;
}

it('reads open People lists again when a company is archived or taken away', async () => {
  const people = registerList({
    crmContactFilter: { literal: { hidden: false } },
  });
  const companies = registerList({
    crmCompanyFilter: { literal: { hidden: false } },
  });

  await revalidateCrmPeopleListsForSoupUpdates([
    company('company-1', false),
    updated('GraphqlSoupCrmContact', 'contact-1'),
  ]);
  expect(people).not.toHaveBeenCalled();

  await revalidateCrmPeopleListsForSoupUpdates([company('company-1', true)]);
  expect(people).toHaveBeenCalledTimes(1);

  await revalidateCrmPeopleListsForSoupUpdates([
    deleted('GraphqlSoupCrmCompany', 'company-2'),
  ]);
  expect(people).toHaveBeenCalledTimes(2);
  expect(companies).not.toHaveBeenCalled();
});
