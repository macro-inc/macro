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
