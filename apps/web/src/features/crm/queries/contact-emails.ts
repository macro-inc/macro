import type { useSoupItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import {
  type CrmEmailListState,
  crmEmailListSoupInput,
  type EmailSignalView,
  type EmailView,
} from './email-filter';

export type { EmailSignalView, EmailView } from './email-filter';

/** A contact's mail: its addresses as the CRM scope. */
export const contactEmailsSoupInput = (
  emails: string[],
  state: CrmEmailListState
) => crmEmailListSoupInput({ addresses: emails }, state);

/**
 * Email threads involving any address of a single CRM contact, read over
 * GraphQL Soup. See `crmEmailListSoupInput` for the Team, Me and Signal
 * views.
 */
export function useContactEmailsQuery(
  createQuery: typeof useSoupItemsQuery,
  emails: Accessor<string[]>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>,
  pageSize?: number
) {
  return createQuery(
    () =>
      contactEmailsSoupInput(emails(), {
        view: view(),
        signalView: signalView(),
        primaryLinkId: primaryLinkId(),
        pageSize,
      }),
    () => ({
      enabled: emails().length > 0 && (view() !== 'me' || !!primaryLinkId()),
    })
  );
}
