import { gql } from '@urql/core';
import { expect, it } from 'vitest';
import { registerGroupedSoupContinuation } from '../grouped/graphql-operation-registry';
import {
  crmExternalWriteTypes,
  resolveSoupExternalWriteTypes,
  soupExternalWriteTypes,
} from './external-write-scope';

it('does not fence explicitly excluded companies or non-opted-in contacts', () => {
  expect(
    crmExternalWriteTypes({
      crmCompanyFilter: {
        and: {
          left: { literal: { hidden: false } },
          right: { literal: { id: '00000000-0000-0000-0000-000000000000' } },
        },
      },
    })
  ).toEqual([]);
});

it('recovers initial fallback scope without depending on page-local context', () => {
  expect(
    resolveSoupExternalWriteTypes({
      query: gql`query Replay($page: SoupInput!) { user { soup(input: $page) { nextCursor } } }`,
      variables: {
        page: {
          initial: {
            filters: {
              crmCompanyFilter: {
                literal: { id: '00000000-0000-0000-0000-000000000000' },
              },
            },
          },
        },
      },
    })
  ).toEqual(['GraphqlSoupForeignEntity']);
});

it('protects external writes when an opaque fallback cursor has no retained scope', () => {
  expect(
    resolveSoupExternalWriteTypes({
      query: gql`query Replay($input: SoupInput!) { user { soup(input: $input) { nextCursor } } }`,
      variables: { input: { continuation: { cursor: 'unregistered-page' } } },
    })
  ).toEqual([
    'GraphqlSoupCrmCompany',
    'GraphqlSoupCrmContact',
    'GraphqlSoupForeignEntity',
  ]);
});

it('recovers a registered grouped fallback scope and leaves non-Soup queries alone', () => {
  const groupBy = {
    field: 'PROPERTY' as const,
    propertyDefinitionId: 'status-definition',
  };
  const initial = {
    initial: {
      groupBy,
      filters: {
        crmCompanyFilter: {
          literal: { id: '00000000-0000-0000-0000-000000000000' },
        },
        crmContactFilter: { literal: { hidden: false } },
      },
    },
  };
  const continuation = {
    continuation: { groupBy, groupKey: 'open', cursor: 'known-group' },
  };
  registerGroupedSoupContinuation(initial, continuation);
  expect(
    resolveSoupExternalWriteTypes({
      query: gql`query Replay($input: GroupedSoupInput!) { user { groupSoup(input: $input) { bins { key } } } }`,
      variables: { input: continuation },
    })
  ).toEqual(['GraphqlSoupCrmContact', 'GraphqlSoupForeignEntity']);
  expect(
    resolveSoupExternalWriteTypes({
      query: gql`query Other { user { id } }`,
      variables: {},
    })
  ).toBeUndefined();
});

it('retains a CRM dependency when either OR branch can return records', () => {
  expect(
    crmExternalWriteTypes({
      crmCompanyFilter: {
        or: {
          left: { literal: { hidden: false } },
          right: { literal: { id: '00000000-0000-0000-0000-000000000000' } },
        },
      },
      crmContactFilter: {
        literal: { id: '00000000-0000-0000-0000-000000000000' },
      },
    })
  ).toEqual(['GraphqlSoupCrmCompany']);
});

it('fences companies a nil ID beside a real one under AND can return', () => {
  expect(
    crmExternalWriteTypes({
      crmCompanyFilter: {
        and: {
          left: { literal: { id: '00000000-0000-0000-0000-000000000000' } },
          right: { literal: { id: '11111111-1111-4111-8111-111111111111' } },
        },
      },
    })
  ).toEqual(['GraphqlSoupCrmCompany']);
});

it('includes foreign entities without changing CRM-only dependency checks', () => {
  const filters = {
    crmCompanyFilter: {
      literal: { id: '00000000-0000-0000-0000-000000000000' },
    },
  };
  expect(crmExternalWriteTypes(filters)).toEqual([]);
  expect(soupExternalWriteTypes(filters)).toEqual(['GraphqlSoupForeignEntity']);
  expect(soupExternalWriteTypes(filters)).toBe(soupExternalWriteTypes(filters));
});

it('does not fence pages that explicitly exclude foreign entities', () => {
  const filters = {
    foreignEntityFilter: {
      and: {
        left: { literal: { id: '00000000-0000-0000-0000-000000000000' } },
        right: { literal: { ownerId: 'viewer' } },
      },
    },
  };
  expect(soupExternalWriteTypes(filters)).toEqual(['GraphqlSoupCrmCompany']);
});

it('keeps the foreign dependency when an OR branch can return a record', () => {
  expect(
    soupExternalWriteTypes({
      foreignEntityFilter: {
        or: {
          left: { literal: { id: '00000000-0000-0000-0000-000000000000' } },
          right: { literal: { id: '11111111-1111-4111-8111-111111111111' } },
        },
      },
    })
  ).toEqual(['GraphqlSoupCrmCompany', 'GraphqlSoupForeignEntity']);
});
