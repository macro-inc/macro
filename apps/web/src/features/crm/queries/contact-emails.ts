import type { useSoupAstItemsQuery } from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import {
  type CrmEmailListState,
  crmEmailListArgs,
  crmEmailListSoupInput,
  type EmailSignalView,
  type EmailView,
} from './email-filter';

export type { EmailSignalView, EmailView } from './email-filter';

/** A contact's mail as REST args: its addresses as the CRM scope (`eca`). */
export const contactEmailsArgs = (emails: string[], state: CrmEmailListState) =>
  crmEmailListArgs({ eca: emails }, state);

/** `contactEmailsArgs` as the GraphQL Soup input. */
export const contactEmailsSoupInput = (
  emails: string[],
  state: CrmEmailListState
) => crmEmailListSoupInput({ addresses: emails }, state);

/**
 * Email threads involving any address of a single CRM contact, read over
 * GraphQL Soup. See `crmEmailListArgs` for the Team, Me and Signal views.
 */
export function useContactEmailsQuery(
  createQuery: typeof useSoupAstItemsQuery,
  emails: Accessor<string[]>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>
) {
  return createQuery(
    () =>
      contactEmailsArgs(emails(), {
        view: view(),
        signalView: signalView(),
        primaryLinkId: primaryLinkId(),
      }),
    () => ({
      enabled: emails().length > 0 && (view() !== 'me' || !!primaryLinkId()),
    })
  );
}
