import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type {
  SoupItemsQueryOptions,
  useSoupItemsQuery,
} from '@queries/soup/items';
import { createRoot } from 'solid-js';
import { expect, it } from 'vitest';
import {
  QUICK_ACCESS_CRM_COMPANIES_INPUT,
  useQuickAccessCrmCompaniesQuery,
} from './company-suggestions';
import {
  QUICK_ACCESS_CRM_CONTACTS_INPUT,
  useQuickAccessCrmContactsQuery,
} from './contact-quick-access';

it('reads contact suggestions over GraphQL, visible contacts alone, by latest interaction', () => {
  expect(QUICK_ACCESS_CRM_CONTACTS_INPUT).toMatchObject({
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
  }) as typeof useSoupItemsQuery;
  createRoot((dispose) => {
    const { contacts } = useQuickAccessCrmContactsQuery(source, () => true);
    expect(contacts().map((contact) => contact.id)).toEqual(['shown']);
    dispose();
  });
  expect(options).toMatchObject({ enabled: true, ignoresNotifications: true });
});

it('sends the first page and input key company suggestions sent before', () => {
  expect(firstPageRecord(QUICK_ACCESS_CRM_COMPANIES_INPUT)).toEqual(
    recordedFirstPage('crm.company-suggestions')
  );
});

it('reads company suggestions without notifications, which it never shows', () => {
  let options: SoupItemsQueryOptions | undefined;
  const source = ((_input, read) => {
    options = read?.();
    return { isPending: true };
  }) as typeof useSoupItemsQuery;
  createRoot((dispose) => {
    useQuickAccessCrmCompaniesQuery(source, () => true);
    dispose();
  });
  expect(options).toMatchObject({ enabled: true, ignoresNotifications: true });
});
