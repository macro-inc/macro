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

/** The company's mail as REST args: its domains as the CRM scope (`ecd`). */
export const companyEmailsArgs = (
  domains: string[],
  state: CrmEmailListState
) => crmEmailListArgs({ ecd: domains }, state);

/** `companyEmailsArgs` as the GraphQL Soup input. */
export const companyEmailsSoupInput = (
  domains: string[],
  state: CrmEmailListState
) => crmEmailListSoupInput({ domains }, state);

/**
 * Email threads the team has exchanged with a company, read over GraphQL
 * Soup. See `crmEmailListArgs` for the Team, Me and Signal views.
 */
export function useCompanyEmailsQuery(
  createQuery: typeof useSoupAstItemsQuery,
  domains: Accessor<string[]>,
  view: Accessor<EmailView>,
  signalView: Accessor<EmailSignalView>,
  primaryLinkId: Accessor<string | undefined>
) {
  return createQuery(
    () =>
      companyEmailsArgs(domains(), {
        view: view(),
        signalView: signalView(),
        primaryLinkId: primaryLinkId(),
      }),
    () => ({
      enabled: domains().length > 0 && (view() !== 'me' || !!primaryLinkId()),
    })
  );
}
