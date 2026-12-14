import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import {
  createTagFacetContext,
  tagFacetReady,
  testFacets,
} from '@app/features/soup/filters';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useUserId } from '@core/context/user';
import { useEmailLinksQuery } from '@queries/email/link';
import { useRecentReadReceipts } from '@queries/email/read-receipts';
import { useSoupItemsQuery } from '@queries/soup/items';
import { createMemo } from 'solid-js';
import { EMAIL_FACETS } from '../filters/email-facets';
import { buildEmailSoupInput } from './email-query';
import { createReadReceiptEmailSource } from './read-receipt-email-source';
import type {
  EmailDataSourceInput,
  UseEmailDataSourceOptions,
} from './use-email-query';

export function useReadReceiptEmailSource(
  state: EmailDataSourceInput,
  options: UseEmailDataSourceOptions
) {
  const notifications = useGlobalNotificationSource();
  const tagContext = createMemo(() => createTagFacetContext(options.tagSets()));
  const source = createReadReceiptEmailSource(state, options, {
    userId: useUserId(),
    links: useEmailLinksQuery(),
    collection: useRecentReadReceipts,
    hydrate: (input, enabled) =>
      useSoupItemsQuery(input, () => ({
        enabled: enabled(),
        keepPreviousData: false,
      })),
    decorate: (entity) => withEntityNotifications(entity, notifications),
    facetsReady: () => tagFacetReady(state.facets, options.tagSetsReady()),
    buildInput: (ids, inboxes) =>
      buildEmailSoupInput(
        {
          tab: 'all',
          inboxIds: inboxes,
          aliasFilter: state.aliasFilter,
          facets: state.facets,
          facetContext: tagContext(),
        },
        ids
      ),
    matches: (entity) =>
      testFacets(state.facets, EMAIL_FACETS, entity, tagContext()),
  });
  usePending(
    'email.read_receipts',
    () =>
      state.tab === 'read-receipts' &&
      (options.enabled?.() ?? true) &&
      source.isLoading()
  );
  return source;
}
