import type { useSoupItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import type { CompanyRecordScope } from '../core/record';
import {
  type CrmEmailListState,
  crmEmailListSoupInput,
  type EmailSignalView,
  type EmailView,
} from './email-filter';

export type { EmailSignalView, EmailView } from './email-filter';

/** The company's mail: its domains as the CRM scope, plus property-linked threads. */
export const companyEmailsSoupInput = (
  scope: CompanyRecordScope | undefined,
  state: CrmEmailListState
) => crmEmailListSoupInput(scope, state);

/**
 * Email threads exchanged with a company or linked to it through the Companies
 * or Contacts property, read over GraphQL Soup. See `crmEmailListSoupInput` for
 * the Team, Me and Signal views.
 */
export function useCompanyEmailsQuery(
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<CompanyRecordScope | undefined>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>,
  pageSize?: number,
  ownLinkIds?: Accessor<readonly string[] | undefined>
) {
  return createQuery(
    () =>
      companyEmailsSoupInput(scope(), {
        view: view(),
        signalView: signalView(),
        primaryLinkId: primaryLinkId(),
        ownLinkIds: ownLinkIds?.(),
        pageSize,
      }),
    () => ({
      enabled:
        !!scope() &&
        (view() !== 'me' ||
          !!primaryLinkId() ||
          (ownLinkIds?.()?.length ?? 0) > 0),
    })
  );
}
