import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import { soupRestFallback } from '@queries/soup/graphql/rest-fallback';
import type {
  SoupItemsQueryOptions,
  useSoupAstItemsQuery,
} from '@queries/soup/items';
import { createRoot } from 'solid-js';
import { expect, it } from 'vitest';
import {
  QUICK_ACCESS_CRM_CONTACTS_ARGS,
  useQuickAccessCrmContactsQuery,
} from './contact-quick-access';

it('reads contact suggestions over GraphQL, visible contacts alone, by latest interaction', () => {
  expect(soupRestFallback(QUICK_ACCESS_CRM_CONTACTS_ARGS)).toBeUndefined();
  const { initial } = makeGraphqlSoupInput({
    ...QUICK_ACCESS_CRM_CONTACTS_ARGS,
    cursor: null,
  });
  expect(initial).toMatchObject({
    limit: 500,
    sortMethod: 'UPDATED_AT',
    filters: {
      crmContactFilter: { literal: { hidden: false } },
      crmCompanyFilter: {
        literal: { id: '00000000-0000-0000-0000-000000000000' },
      },
    },
  });
});

it('reads contact suggestions without notifications and hides hidden contacts', () => {
  let options: SoupItemsQueryOptions | undefined;
  const source = ((_args, read) => {
    options = read?.();
    return {
      isPending: false,
      data: {
        entities: [
          { id: 'shown', type: 'crm_contact', name: 'Shown', hidden: false },
          { id: 'hidden', type: 'crm_contact', name: 'Hidden', hidden: true },
          { id: 'company', type: 'crm_company', name: 'Company' },
        ],
      },
    };
  }) as typeof useSoupAstItemsQuery;
  createRoot((dispose) => {
    const { contacts } = useQuickAccessCrmContactsQuery(source, () => true);
    expect(contacts().map((contact) => contact.id)).toEqual(['shown']);
    dispose();
  });
  expect(options).toMatchObject({ enabled: true, ignoresNotifications: true });
});
