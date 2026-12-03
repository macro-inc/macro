import type { useSoupItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import {
  type CrmEmailListState,
  crmEmailListSoupInput,
  type EmailSignalView,
  type EmailView,
} from './email-filter';

export type { EmailSignalView, EmailView } from './email-filter';

/** The company's mail: its domains as the CRM scope. */
export const companyEmailsSoupInput = (
  domains: string[],
  state: CrmEmailListState
) => crmEmailListSoupInput({ domains }, state);

/**
 * Email threads the team has exchanged with a company, read over GraphQL
 * Soup. See `crmEmailListSoupInput` for the Team, Me and Signal views.
 */
export function useCompanyEmailsQuery(
  createQuery: typeof useSoupItemsQuery,
  domains: Accessor<string[]>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>,
  pageSize?: number
) {
  return createQuery(
    () =>
      companyEmailsSoupInput(domains(), {
        view: view(),
        signalView: signalView(),
        primaryLinkId: primaryLinkId(),
        pageSize,
      }),
    () => ({
      enabled: domains().length > 0 && (view() !== 'me' || !!primaryLinkId()),
    })
  );
}
