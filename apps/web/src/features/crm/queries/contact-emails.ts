import type { useSoupItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import type { ContactRecordScope } from '../core/record';
import {
  type CrmEmailListState,
  crmEmailListSoupInput,
  type EmailSignalView,
  type EmailView,
} from './email-filter';

export type { EmailSignalView, EmailView } from './email-filter';

/** A contact's mail: its addresses as the CRM scope, plus property-linked threads. */
export const contactEmailsSoupInput = (
  scope: ContactRecordScope | undefined,
  state: CrmEmailListState
) => crmEmailListSoupInput(scope, state);

/**
 * Email threads involving any address of a CRM contact or linked to them
 * through the Contacts property, read over GraphQL Soup. See
 * `crmEmailListSoupInput` for the Team, Me and Signal views.
 */
export function useContactEmailsQuery(
  createQuery: typeof useSoupItemsQuery,
  scope: Accessor<ContactRecordScope | undefined>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>,
  pageSize?: number,
  ownLinkIds?: Accessor<readonly string[] | undefined>
) {
  return createQuery(
    () =>
      contactEmailsSoupInput(scope(), {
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
